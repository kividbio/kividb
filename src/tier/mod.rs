//! Tiered storage: where the records of values on disk are kept.
//!
//! [`SegmentStore`] is what the engine asks of the disk module, as the
//! design has it (`docs/design/TIERED_STORAGE.md`, "The disk module").
//! Neither side knows more of the other: the module sees records and their
//! ids, never keys' meaning, commands or locks, and the engine never sees a
//! file. [`Store`] is the one in use, of either kind.
//!
//! The calls here are those that keep, read and release records. Those for
//! captures and restarts are in [`capture`].
//!
//! [`memory::MemoryStore`] keeps its records in memory, for the engine's
//! tests.

pub mod capture;
pub mod completion;
#[cfg(all(test, not(kividb_loom)))]
mod contract;
#[cfg(unix)]
pub mod disk;
pub mod extent;
pub mod format;
#[cfg(unix)]
pub mod identity;
pub mod memory;
pub mod reads;
#[cfg(unix)]
pub mod room;
#[cfg(unix)]
pub mod segment;
#[cfg(unix)]
pub mod stop;
pub mod store;
mod sync;

pub use completion::{Completer, Completion, completion};
pub use store::Store;

use std::io;
use std::sync::OnceLock;
use std::time::Instant;

static STORE: OnceLock<Store> = OnceLock::new();

/// The process's store, if values may go to disk.
pub fn store() -> Option<&'static Store> {
    STORE.get()
}

/// The process's store, `make` made if there is none yet.
pub fn open(make: impl FnOnce() -> Store) -> &'static Store {
    STORE.get_or_init(make)
}

static PLACE: parking_lot::Mutex<Option<store::Place>> = parking_lot::Mutex::new(None);

/// Where the process's store is to be: for [`start`], which comes after.
pub fn keep_at(place: store::Place) {
    *PLACE.lock() = Some(place);
}

/// Where that is, until the store is opened.
pub fn place() -> Option<std::path::PathBuf> {
    PLACE.lock().as_ref().map(|place| place.dir().to_path_buf())
}

/// Opens the process's store where it was said to be ([`keep_at`]), from the snapshot
/// the dump to be loaded names. `None` if it was not said: there is no store.
pub fn start(snapshot: Option<capture::SnapshotId>) -> io::Result<Option<&'static Store>> {
    let Some(place) = PLACE.lock().take() else {
        return Ok(None);
    };
    let opened = <Store as capture::Restart>::recover(place, snapshot)?;
    // The first so many reads fail, or are refused: for tests of a start.
    #[cfg(debug_assertions)]
    for (name, set) in [
        (
            "KIVIDB_TEST_TIER_FAIL",
            store::faults::Faults::fail as fn(&_, _),
        ),
        ("KIVIDB_TEST_TIER_REFUSE", store::faults::Faults::refuse),
    ] {
        let given = std::env::var(name).ok().and_then(|n| n.parse().ok());
        if let Some(n) = given {
            set(&opened.faults, n);
        }
    }
    if STORE.set(opened).is_err() {
        return Err(io::Error::other("the store is open already"));
    }
    Ok(store())
}

/// A record's name while the server runs. It stays the same when compaction
/// moves the record, and is given to another record once this one is
/// released.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExtentId(pub u32);

/// A record, as it is given to [`SegmentStore::append`].
#[derive(Clone, Copy, Debug)]
pub struct Record<'a> {
    /// [`SegmentStore::record_hash`] of the key it is written for.
    pub key_hash: u64,
    /// That key's database, by the identity `SWAPDB` moves with its keys.
    pub db: u16,
    /// The value's type and encoding. The module keeps it and does not read
    /// it.
    pub kind: u8,
    pub payload: &'a [u8],
}

/// What an entry says of its record. A read that finds anything else is an
/// error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expect {
    pub key_hash: u64,
    pub db: u16,
    /// The payload's length.
    pub len: u32,
}

/// A record's payload, in memory the store lends: a buffer of its pool goes
/// back when this is dropped.
pub struct Buf(Box<dyn AsRef<[u8]> + Send>);

impl Buf {
    pub fn new(bytes: impl AsRef<[u8]> + Send + 'static) -> Self {
        Buf(Box::new(bytes))
    }
}

impl std::ops::Deref for Buf {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        (*self.0).as_ref()
    }
}

impl std::fmt::Debug for Buf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Buf({} bytes)", self.len())
    }
}

/// What a store holds, for `INFO`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TierStats {
    /// Records an entry may name, and the bytes of their payloads.
    pub records: u64,
    pub live_bytes: u64,
    /// The bytes of the store's files, each file once.
    pub disk_bytes: u64,
    /// The memory of the table that finds a record by its id.
    pub table_bytes: u64,
    /// Reads admitted and not yet done.
    pub reads_in_flight: u64,
    /// Reads refused at once, since the store was opened, because as many
    /// waited already as may. Not those whose deadline passed.
    pub reads_refused: u64,
    /// A sync failed, and no retry has succeeded since:
    /// [`SegmentStore::append`] refuses.
    pub demotion_stopped: bool,
    /// Snapshots published and not gone yet. More than one after a start says
    /// that it is not settled which of them the next would find: a checkpoint
    /// settles it.
    pub snapshots: u64,
    /// The bytes of the files of records that those hold, each file once, and also
    /// when the store itself has it. 0 says that no snapshot names a record: what a
    /// start that was given none of them may let go of.
    pub snapshot_bytes: u64,
}

/// The disk module, as the engine sees it.
///
/// For each record the calls come in this order: [`append`], [`durable`],
/// the entry is made to name it, the entry goes, [`release`]. A read is
/// [`pin`] with the key's shard locked, then [`read`] or [`read_now`] with
/// it unlocked.
///
/// [`append`]: SegmentStore::append
/// [`durable`]: SegmentStore::durable
/// [`release`]: SegmentStore::release
/// [`pin`]: SegmentStore::pin
/// [`read`]: SegmentStore::read
/// [`read_now`]: SegmentStore::read_now
pub trait SegmentStore: Send + Sync {
    /// A record held where it is, with what it is expected to be. Dropping
    /// it lets go. A clone holds the record too: for who has to read it again
    /// when a read was refused, after the record was released.
    type Pinned: Clone + Send;

    /// Takes a record, and names it. Returns once its bytes are copied: the
    /// payload is free to change after that.
    ///
    /// An error means that nothing was kept, and the value stays in memory:
    /// `StorageFull` when the disk has reached its bound, `OutOfMemory` when
    /// no id can be given, `WouldBlock` after a sync failed, `InvalidInput` when
    /// the payload is longer than the store keeps in one record, which is never
    /// more than `u32::MAX` bytes.
    ///
    /// After a failed sync, one record is taken each time a delay has passed.
    /// Once such a record is synced, all are taken again.
    fn append(&self, record: Record<'_>) -> io::Result<ExtentId>;

    /// Done when these records are synced: only then may an entry name them.
    /// Each was appended, and is not released before this answers. Others
    /// waiting at the time share the sync.
    ///
    /// An error says that some of them are not, and never will be: none of
    /// them may be named, and each is released. It is the answer for a record
    /// whose sync failed whenever it is asked for, and says nothing of any
    /// other record.
    fn durable(&self, extents: &[ExtentId]) -> Completion<()>;

    /// The hash that names a key in its record. It is the same after a
    /// restart, for the same store.
    fn record_hash(&self, key: &[u8]) -> u64;

    /// Holds a record where it is now. Called with the shard of its entry
    /// locked, so it never waits for the disk, and `extent` is one that is
    /// not released. Once it returns, the read needs neither the entry nor
    /// the id: both may go, and the id may name another record.
    fn pin(&self, extent: ExtentId, expect: Expect) -> Self::Pinned;

    /// Reads a record, and checks it against what was expected. Never waits:
    /// a read past what the store admits at once has until `deadline` to be
    /// admitted.
    ///
    /// Gives the payload that was appended, or an error: `InvalidData` when
    /// the record is damaged or another one, `WouldBlock` when it was not
    /// admitted in time, or at once when too many wait already.
    fn read(&self, pinned: Self::Pinned, deadline: Instant) -> Completion<Buf>;

    /// [`read`](SegmentStore::read), waiting for it: for the callers with no
    /// connection to park.
    fn read_now(&self, pinned: Self::Pinned, deadline: Instant) -> io::Result<Buf> {
        self.read(pinned, deadline).wait()
    }

    /// No entry names the record any more, or none ever did. Called once for
    /// each record. It never waits for the disk and cannot fail: a deletion
    /// calls it with its shard locked.
    ///
    /// `len` is the payload's length, as in [`Expect`]: the store counts the
    /// bytes that go without reading the record or keeping its length.
    fn release(&self, extent: ExtentId, len: u32);

    fn stats(&self) -> TierStats;
}
