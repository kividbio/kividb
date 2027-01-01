//! The store the process uses: on disk, or the stand-in in memory. What tests
//! ask of the disk (that it is slow, fails or refuses) is done here, above both.

use super::capture::{CaptureKind, Captures, Location, Published, Restart, SnapshotId};
#[cfg(unix)]
use super::disk::{self, DiskStore};
#[cfg(unix)]
use super::identity::TierDir;
use super::memory::{self, MemoryStore};
use super::{Buf, Completion, Expect, ExtentId, Record, SegmentStore, TierStats};
use std::io;
use std::time::Instant;

pub struct Store {
    kept: Kept,
    /// It was opened at a [`Place`].
    has_place: bool,
    #[cfg(any(test, debug_assertions))]
    pub faults: faults::Faults,
}

enum Kept {
    Memory(MemoryStore),
    #[cfg(unix)]
    Disk(DiskStore),
}

/// A record held, in the store that has it.
#[derive(Clone)]
pub enum Pinned {
    Memory(memory::Pinned),
    #[cfg(unix)]
    Disk(disk::Pinned),
}

impl From<MemoryStore> for Store {
    fn from(store: MemoryStore) -> Self {
        Store::of(Kept::Memory(store))
    }
}

#[cfg(unix)]
impl From<DiskStore> for Store {
    fn from(store: DiskStore) -> Self {
        Store::of(Kept::Disk(store))
    }
}

/// The same call to whichever store there is.
macro_rules! either {
    ($self:ident, $store:ident => $call:expr) => {
        match &$self.kept {
            Kept::Memory($store) => $call,
            #[cfg(unix)]
            Kept::Disk($store) => $call,
        }
    };
}

impl Store {
    fn of(kept: Kept) -> Self {
        Store {
            kept,
            has_place: false,
            #[cfg(any(test, debug_assertions))]
            faults: faults::Faults::default(),
        }
    }

    fn read_kept(&self, pinned: Pinned, deadline: Instant) -> Completion<Buf> {
        match (&self.kept, pinned) {
            (Kept::Memory(store), Pinned::Memory(pinned)) => store.read(pinned, deadline),
            #[cfg(unix)]
            (Kept::Disk(store), Pinned::Disk(pinned)) => store.read(pinned, deadline),
            #[cfg(unix)]
            _ => unreachable!("a record of another store"),
        }
    }
}

impl SegmentStore for Store {
    type Pinned = Pinned;

    fn append(&self, record: Record<'_>) -> io::Result<ExtentId> {
        either!(self, store => store.append(record))
    }

    fn durable(&self, extents: &[ExtentId]) -> Completion<()> {
        let synced = either!(self, store => store.durable(extents));
        #[cfg(any(test, debug_assertions))]
        let synced = self.faults.after_sync(synced);
        synced
    }

    fn record_hash(&self, key: &[u8]) -> u64 {
        either!(self, store => store.record_hash(key))
    }

    fn pin(&self, extent: ExtentId, expect: Expect) -> Pinned {
        match &self.kept {
            Kept::Memory(store) => Pinned::Memory(store.pin(extent, expect)),
            #[cfg(unix)]
            Kept::Disk(store) => Pinned::Disk(store.pin(extent, expect)),
        }
    }

    fn read(&self, pinned: Pinned, deadline: Instant) -> Completion<Buf> {
        let read = || self.read_kept(pinned, deadline);
        #[cfg(any(test, debug_assertions))]
        return self.faults.on(read);
        #[cfg(not(any(test, debug_assertions)))]
        read()
    }

    fn release(&self, extent: ExtentId, len: u32) {
        either!(self, store => store.release(extent, len))
    }

    fn stats(&self) -> TierStats {
        either!(self, store => store.stats())
    }
}

/// A capture that has the turn, of the store that gave it.
pub enum Resolving {
    Memory(memory::Resolving),
    #[cfg(unix)]
    Disk(disk::Resolving),
}

/// One that knows where its records are.
pub enum Resolved {
    Memory(memory::Resolved),
    #[cfg(unix)]
    Disk(disk::Resolved),
}

/// The same call to the store that gave a capture, with that capture.
macro_rules! with_capture {
    ($self:ident, $capture:expr, $of:ident, ($store:ident, $one:ident) => $call:expr) => {
        match (&$self.kept, $capture) {
            (Kept::Memory($store), $of::Memory($one)) => $call,
            #[cfg(unix)]
            (Kept::Disk($store), $of::Disk($one)) => $call,
            #[cfg(unix)]
            _ => unreachable!("a capture of another store"),
        }
    };
}

impl Store {
    /// Whether it has [`Captures`].
    pub fn takes_captures(&self) -> bool {
        true
    }

    /// Whether what it publishes outlasts the process, so that a dump may name it:
    /// a start opened it at a [`Place`], where the next one looks for it.
    pub fn keeps_snapshots(&self) -> bool {
        self.has_place
    }
}

impl Captures for Store {
    type Resolving = Resolving;
    type Resolved = Resolved;

    fn capture(&self, kind: CaptureKind) -> io::Result<Resolving> {
        match &self.kept {
            Kept::Memory(store) => store.capture(kind).map(Resolving::Memory),
            #[cfg(unix)]
            Kept::Disk(store) => store.capture(kind).map(Resolving::Disk),
        }
    }

    fn try_capture(&self, kind: CaptureKind) -> io::Result<Option<Resolving>> {
        Ok(match &self.kept {
            Kept::Memory(store) => store.try_capture(kind)?.map(Resolving::Memory),
            #[cfg(unix)]
            Kept::Disk(store) => store.try_capture(kind)?.map(Resolving::Disk),
        })
    }

    fn resolve(&self, capture: &Resolving, extent: ExtentId) -> io::Result<Location> {
        with_capture!(self, capture, Resolving, (store, one) => store.resolve(one, extent))
    }

    fn resolved(&self, capture: Resolving) -> Resolved {
        match (&self.kept, capture) {
            (Kept::Memory(store), Resolving::Memory(one)) => Resolved::Memory(store.resolved(one)),
            #[cfg(unix)]
            (Kept::Disk(store), Resolving::Disk(one)) => Resolved::Disk(store.resolved(one)),
            #[cfg(unix)]
            _ => unreachable!("a capture of another store"),
        }
    }

    fn read_captured(
        &self,
        capture: &Resolved,
        at: Location,
        expect: Expect,
        deadline: Instant,
    ) -> Completion<Buf> {
        let read = || {
            with_capture!(self, capture, Resolved, (store, one) => {
                store.read_captured(one, at, expect, deadline)
            })
        };
        #[cfg(any(test, debug_assertions))]
        return self.faults.on(read);
        #[cfg(not(any(test, debug_assertions)))]
        read()
    }

    fn publish(&self, capture: Resolved) -> io::Result<SnapshotId> {
        with_capture!(self, capture, Resolved, (store, one) => store.publish(one))
    }

    fn installed(&self, snapshot: SnapshotId) {
        either!(self, store => store.installed(snapshot))
    }

    fn tier_id(&self) -> [u8; 16] {
        either!(self, store => store.tier_id())
    }

    fn published(&self) -> Vec<Published> {
        either!(self, store => store.published())
    }
}

/// Where a store of either kind is.
pub enum Place {
    /// The directory of a stand-in ([`MemoryStore::at`]).
    Memory(std::path::PathBuf),
    /// The directory of a store on disk, which is made if there is none.
    #[cfg(unix)]
    Disk(disk::DiskPlace),
}

impl Place {
    pub fn dir(&self) -> &std::path::Path {
        match self {
            Place::Memory(dir) => dir,
            #[cfg(unix)]
            Place::Disk(place) => &place.path,
        }
    }
}

impl Restart for Store {
    type Place = Place;

    fn recover(place: Place, snapshot: Option<SnapshotId>) -> io::Result<Self> {
        let store = match place {
            Place::Memory(dir) => {
                Store::from(MemoryStore::recover(MemoryStore::at(&dir)?, snapshot)?)
            }
            #[cfg(unix)]
            Place::Disk(place) => {
                // A dump that names a snapshot is never loaded with a new tier.
                if snapshot.is_none() {
                    make_tier(&place.path)?;
                }
                Store::from(DiskStore::recover(place, snapshot)?)
            }
        };
        Ok(Store {
            has_place: true,
            ..store
        })
    }

    fn bind(&self, extent: ExtentId, at: Location, len: u32) -> io::Result<()> {
        either!(self, store => store.bind(extent, at, len))
    }

    fn bound(&self) {
        either!(self, store => store.bound())
    }

    fn loading(&self) {
        either!(self, store => store.loading())
    }

    fn started(&self) {
        either!(self, store => store.started())
    }
}

/// Makes a tier in `path` if there is none. What a tier left there without its
/// identity is refused.
#[cfg(unix)]
fn make_tier(path: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    if TierDir::is_in(path)? {
        return Ok(());
    }
    // The directory outlasts a loss of power before anything in it has to. Whoever
    // made it may not have come as far as this, a start before this one too.
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty());
    std::fs::File::open(parent.unwrap_or(".".as_ref()))?.sync_all()?;
    TierDir::create(path).map(|_| ())
}

#[cfg(any(test, debug_assertions))]
pub mod faults {
    use super::{Buf, Completion};
    use std::io;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    /// What tests have the reads do, and what they ask of them.
    #[derive(Default)]
    pub struct Faults {
        slow_ms: AtomicU64,
        sync_ms: AtomicU64,
        reads: AtomicU64,
        failing: AtomicU64,
        refusing: AtomicU64,
        under_way: Arc<AtomicU64>,
        most_under_way: AtomicU64,
    }

    /// Whether this read is one of the `next` to come, which are one fewer then.
    fn one_of(next: &AtomicU64) -> bool {
        let mut left = next.load(Relaxed);
        while left > 0 {
            match next.compare_exchange_weak(left, left - 1, Relaxed, Relaxed) {
                Ok(_) => return true,
                Err(now) => left = now,
            }
        }
        false
    }

    impl Faults {
        /// Have every read from now on take `ms` at least.
        pub fn read_in(&self, ms: u64) {
            self.slow_ms.store(ms, Relaxed);
        }

        /// Have every sync from now on take `ms` more.
        pub fn sync_in(&self, ms: u64) {
            self.sync_ms.store(ms, Relaxed);
        }

        pub(super) fn after_sync(&self, synced: Completion<()>) -> Completion<()> {
            let ms = self.sync_ms.load(Relaxed);
            if ms == 0 {
                return synced;
            }
            let (completer, completion) = crate::tier::completion();
            crate::cpus::spawn(move || {
                let answer = synced.wait();
                std::thread::sleep(std::time::Duration::from_millis(ms));
                completer.complete(answer);
            });
            completion
        }

        /// Have the next `n` reads fail.
        pub fn fail(&self, n: u64) {
            self.failing.store(n, Relaxed);
        }

        /// Have the next `n` reads refused, as when too many wait.
        pub fn refuse(&self, n: u64) {
            self.refusing.store(n, Relaxed);
        }

        /// The most slow reads that were under way at once.
        pub fn most_under_way(&self) -> u64 {
            self.most_under_way.load(Relaxed)
        }

        /// Reads asked for since the start.
        pub fn reads(&self) -> u64 {
            self.reads.load(Relaxed)
        }

        pub(super) fn on(&self, read: impl FnOnce() -> Completion<Buf>) -> Completion<Buf> {
            self.reads.fetch_add(1, Relaxed);
            let answer = if one_of(&self.refusing) {
                Completion::ready(Err(io::ErrorKind::WouldBlock.into()))
            } else if one_of(&self.failing) {
                Completion::ready(Err(io::Error::other("the read was to fail")))
            } else {
                read()
            };
            let ms = self.slow_ms.load(Relaxed);
            if ms == 0 {
                return answer;
            }
            let (completer, completion) = crate::tier::completion();
            let under_way = self.under_way.clone();
            let now = under_way.fetch_add(1, Relaxed) + 1;
            self.most_under_way.fetch_max(now, Relaxed);
            crate::cpus::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                let answer = answer.wait();
                under_way.fetch_sub(1, Relaxed);
                completer.complete(answer);
            });
            completion
        }
    }
}
