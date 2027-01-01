//! Captures of the disk store, the snapshots they become, and a start from one.
//!
//! The rules are in `docs/design/tiered-storage-disk-architecture.md` (8.2, 10.3
//! and 10.4). A capture has a directory of its own with a link to each segment
//! that it names, so what it reads is there for as long as it is. A checkpoint's
//! becomes a snapshot's, which a start opens the segments from.

use super::{
    Buf, Completion, DiskStore, Expect, ExtentId, Found, LinkedDir, MayGrow, Options, Pinned,
    Records, Turn, spawn,
};
use crate::tier::SegmentStore;
use crate::tier::capture::{CaptureKind, Captures, Location, Published, Restart, SnapshotId};
use crate::tier::format::{Manifest, RECORD_OVERHEAD, invalid};
use crate::tier::identity::{CaptureDir, TierDir};
use crate::tier::room::Charge;
use crate::tier::segment::{Segment, SegmentFile};
use crate::tier::sync::{Arc, RwLock};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Instant;

/// Where a tier is, and how it is to be opened.
pub struct DiskPlace {
    pub path: PathBuf,
    pub options: Options,
    /// As in [`DiskStore::new`]. Binding asks it too, and the start fails when it
    /// says no.
    pub may_grow: MayGrow,
}

/// A capture that has the turn.
pub struct Resolving {
    /// Before the capture, so that it goes first: what was released is free by
    /// the time the links go.
    turn: Turn<256, 256, 65_536>,
    capture: Capture,
}

/// One whose records are all found.
pub struct Resolved(Capture);

struct Capture {
    kind: CaptureKind,
    records: Arc<Records>,
    dir: std::sync::Arc<TierDir>,
    links: RwLock<Links>,
    /// The highest id resolved.
    last_id: AtomicU32,
}

#[derive(Default)]
struct Links {
    /// Made with the first link, or to be published: whoever takes the turn does
    /// not wait for the disk, and a capture that names no record needs none.
    dir: Option<CaptureDir>,
    /// Those linked, as the capture has them, by their numbers.
    segments: HashMap<u64, Arc<Segment>>,
    /// Of files whose link gave an error: it can be there all the same.
    maybe_linked: Vec<Arc<Charge>>,
    manifest: Option<Arc<Charge>>,
}

impl Links {
    fn make_dir(&mut self, dir: &TierDir) -> io::Result<&CaptureDir> {
        if self.dir.is_none() {
            self.dir = Some(dir.create_capture()?);
        }
        Ok(self.dir.as_ref().expect("it was just made"))
    }

    /// The directory with what is in it, by its number now.
    fn linked_dir(&self, number: u64, published: bool) -> LinkedDir {
        let segments = self.segments.values().map(|segment| segment.charge());
        LinkedDir {
            number,
            published,
            segments: segments.chain(&self.maybe_linked).cloned().collect(),
            manifest: self.manifest.clone(),
        }
    }
}

impl Capture {
    /// Links the segment, once. Gives the end of what the capture may name in it.
    /// The caller holds the segment, which has its name for as long.
    fn link(&self, segment: &Segment) -> io::Result<u32> {
        let number = segment.header().number;
        if let Some(linked) = self.links.read().segments.get(&number) {
            return Ok(linked.synced_end());
        }
        let mut links = self.links.write();
        if let Some(linked) = links.segments.get(&number) {
            return Ok(linked.synced_end());
        }
        let dir = links.make_dir(&self.dir)?;
        if let Err(e) = self.dir.link_segment(dir, number) {
            links.maybe_linked.push(segment.charge().clone());
            return Err(e);
        }
        let linked = Arc::new(segment.captured());
        let end = linked.synced_end();
        links.segments.insert(number, linked);
        Ok(end)
    }
}

impl Drop for Capture {
    /// Also of one that was published: its directory has another name by then,
    /// and the one that is removed here is not there.
    fn drop(&mut self) {
        let links = std::mem::take(&mut *self.links.write());
        let Some(number) = links.dir.as_ref().map(CaptureDir::number) else {
            return;
        };
        let dir = links.linked_dir(number, false);
        // Closes the files, which then go with their last links.
        drop(links);
        self.records.doom([dir]);
    }
}

impl DiskStore {
    fn take_turn(&self, kind: CaptureKind, wait: bool) -> Option<Resolving> {
        Some(Resolving {
            turn: Turn::take(&self.records, wait)?,
            capture: Capture {
                kind,
                records: self.records.clone(),
                dir: self.dir.clone(),
                links: RwLock::new(Links::default()),
                last_id: AtomicU32::new(0),
            },
        })
    }
}

impl Captures for DiskStore {
    type Resolving = Resolving;
    type Resolved = Resolved;

    fn capture(&self, kind: CaptureKind) -> io::Result<Resolving> {
        Ok(self.take_turn(kind, true).expect("it waits for the turn"))
    }

    fn try_capture(&self, kind: CaptureKind) -> io::Result<Option<Resolving>> {
        Ok(self.take_turn(kind, false))
    }

    fn resolve(&self, capture: &Resolving, extent: ExtentId) -> io::Result<Location> {
        let Some((segment, offset)) = self.records.hold_captured(extent) else {
            debug_assert!(false, "a capture resolves an id that names no record");
            return Err(invalid("a capture resolves an id that names no record"));
        };
        if offset >= capture.capture.link(&segment)? {
            return Err(invalid("a capture names a record that is not synced"));
        }
        let last_id = &capture.capture.last_id;
        if last_id.load(Relaxed) < extent.0 {
            last_id.fetch_max(extent.0, Relaxed);
        }
        Ok(Location {
            segment: segment.header().number,
            offset,
        })
    }

    fn resolved(&self, capture: Resolving) -> Resolved {
        let Resolving { turn, capture } = capture;
        drop(turn);
        Resolved(capture)
    }

    fn read_captured(
        &self,
        capture: &Resolved,
        at: Location,
        expect: Expect,
        deadline: Instant,
    ) -> Completion<Buf> {
        let linked = capture.0.links.read().segments.get(&at.segment).cloned();
        let Some(segment) = linked else {
            return Completion::ready(Err(invalid("a location of another capture")));
        };
        let at = Some((segment, at.offset));
        self.read(Pinned { at, expect }, deadline)
    }

    fn publish(&self, capture: Resolved) -> io::Result<SnapshotId> {
        let Resolved(capture) = capture;
        if capture.kind != CaptureKind::Checkpoint {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut links = capture.links.write();
        links.make_dir(&self.dir)?;
        let segments = links
            .segments
            .iter()
            .map(|(&n, linked)| (n, linked.synced_end()));
        let mut segments: Vec<_> = segments.collect();
        segments.sort_unstable();
        let len = u32::try_from(Manifest::len(segments.len())).map_err(io::Error::other)?;
        let manifest = Charge::always(&self.records.room, len);
        manifest.set_len(len);
        links.manifest = Some(Arc::new(manifest));
        let dir = links.dir.as_ref().expect("it was made above");

        let _one = self.records.publishing.lock();
        let last_id = capture.last_id.load(Relaxed);
        let number = self.dir.publish_capture(dir, last_id, segments, |number| {
            // From here on a start may find it, whatever comes next.
            self.records
                .published
                .lock()
                .push(links.linked_dir(number, true));
        })?;
        Ok(SnapshotId {
            tier: self.dir.tier_id(),
            number,
        })
    }

    fn installed(&self, snapshot: SnapshotId) {
        let SnapshotId { tier, number } = snapshot;
        let gone = {
            let mut published = self.records.published.lock();
            let at = published.iter().position(|dir| dir.number == number);
            let Some(at) = at.filter(|_| tier == self.dir.tier_id()) else {
                debug_assert!(false, "no such snapshot");
                return;
            };
            let kept = published.split_off(at);
            std::mem::replace(&mut *published, kept)
        };
        self.records.doom(gone);
    }

    fn tier_id(&self) -> [u8; 16] {
        self.dir.tier_id()
    }

    fn published(&self) -> Vec<Published> {
        // While some are being removed they are in neither list.
        let _one = self.records.removing.lock();
        let of = |snapshot: &LinkedDir| Published {
            number: snapshot.number,
            // Without a manifest it does not say what it held.
            values: !snapshot.segments.is_empty() || snapshot.manifest.is_none(),
        };
        let doomed = self.records.doomed.lock();
        let to_go = doomed.iter().filter(|dir| dir.published).map(of);
        let mut all: Vec<Published> = to_go.collect();
        drop(doomed);
        all.extend(self.records.published.lock().iter().map(of));
        all.sort_unstable_by_key(|snapshot| snapshot.number);
        all
    }
}

/// The files that a start finds, by their inodes: each has its room once, at its
/// own length, in however many directories it is.
struct Files<'a> {
    records: &'a Records,
    charges: HashMap<u64, Arc<Charge>>,
}

impl Files<'_> {
    fn charge(&mut self, inode: u64, len: u64) -> io::Result<Arc<Charge>> {
        let len = u32::try_from(len).map_err(|_| invalid("a file is longer than any segment"))?;
        let charge = self.charges.entry(inode).or_insert_with(|| {
            let charge = Charge::always(&self.records.room, len);
            charge.set_len(len);
            Arc::new(charge)
        });
        Ok(charge.clone())
    }

    /// Of a snapshot, or of a capture that was not published.
    fn linked_dir(&mut self, dir: &TierDir, number: u64, published: bool) -> io::Result<LinkedDir> {
        let (mut segments, mut manifest) = (Vec::new(), None);
        for file in dir.files_of(number, published)? {
            let charge = self.charge(file.inode, file.len)?;
            match file.segment {
                Some(_) => segments.push(charge),
                None => manifest = Some(charge),
            }
        }
        Ok(LinkedDir {
            number,
            published,
            segments,
            manifest,
        })
    }
}

impl Restart for DiskStore {
    type Place = DiskPlace;

    fn recover(place: DiskPlace, snapshot: Option<SnapshotId>) -> io::Result<Self> {
        let DiskPlace {
            path,
            options,
            may_grow,
        } = place;
        let (dir, mut contents) = TierDir::recover(&path)?;
        if let Some(SnapshotId { tier, number }) = snapshot
            && (tier != dir.tier_id() || !contents.snapshots.contains(&number))
        {
            let e = format!("the tier's directory does not have the dump's snapshot {number}");
            return Err(io::Error::new(io::ErrorKind::NotFound, e));
        }
        // The snapshot names as many segments as its directory links at the most.
        let linked = snapshot.map(|snapshot| dir.files_of(snapshot.number, true));
        let linked = linked.transpose()?.unwrap_or_default();
        let segments = linked.iter().filter(|file| file.segment.is_some());
        let lengths: Vec<u64> = segments.map(|file| file.len).collect();
        options.reserve_files(&lengths)?;
        let named = snapshot.map(|snapshot| dir.open_snapshot(snapshot.number));
        let (named, last_id) = named.transpose()?.unwrap_or_default();

        let dir = std::sync::Arc::new(dir);
        let (records, events) = Self::records(&dir, options, may_grow)?;
        records.room.set_loading(true);
        let mut files = Files {
            records: &records,
            charges: HashMap::new(),
        };
        let mut found = Found {
            last_id,
            ..Found::default()
        };
        let mut longest = 0;
        for segment in named {
            let charge = files.charge(segment.inode, segment.len.into())?;
            let number = segment.header.number;
            let room = segment.end - segment.header.region;
            longest = longest.max(room.saturating_sub(RECORD_OVERHEAD));
            let file = SegmentFile::found(segment.header, segment.file, charge);
            let segment = records.segments.add_recovered(file, segment.end)?;
            found.segments.insert(number, segment);
        }
        contents.snapshots.sort_unstable();
        for number in contents.snapshots {
            let snapshot = files.linked_dir(&dir, number, true)?;
            records.published.lock().push(snapshot);
        }
        for number in contents.captures {
            found.captures.push(files.linked_dir(&dir, number, false)?);
        }
        for file in contents.segments {
            let number = file.segment.expect("it is a segment's");
            if !found.segments.contains_key(&number) {
                let charge = files.charge(file.inode, file.len)?;
                found.leftovers.push((number, charge));
            }
        }
        *records.found.write() = Some(found);
        let mut limits = options.reads;
        // What is there has to be read, whatever the limits are now.
        limits.bytes = limits
            .bytes
            .max(u64::from(longest) + u64::from(RECORD_OVERHEAD));
        Self::run(dir, records, events, limits, longest, spawn)
    }

    fn bind(&self, extent: ExtentId, at: Location, len: u32) -> io::Result<()> {
        let found = self.records.found.read();
        let Some(found) = &*found else {
            debug_assert!(false, "bind() after bound()");
            return Err(invalid("an id is bound after the start"));
        };
        // Before the table is made as large as it says.
        if extent.0 > found.last_id {
            return Err(invalid("the snapshot names no id as high as that"));
        }
        let segment = found.segments.get(&at.segment);
        let segment = segment.ok_or_else(|| invalid("the snapshot has no such segment"))?;
        segment.bind_record(at.offset, len)?;
        let records = &self.records;
        let place = segment.place(at.offset);
        let bound = records.table.bind(extent, place, &records.may_grow);
        if bound.is_err() {
            segment.remove_record(len);
        }
        bound
    }

    fn bound(&self) {
        let Some(found) = self.records.found.write().take() else {
            debug_assert!(false, "bound() twice");
            return;
        };
        self.records.table.bound();
        for (number, charge) in found.leftovers {
            self.records.segments.leave(number, charge);
        }
        // Those that nothing was bound in go too.
        drop(found.segments);
        // The thread that this wakes returns the chunks that are free.
        self.records.doom(found.captures);
    }

    fn loading(&self) {
        self.records.room.set_loading(true);
    }

    fn started(&self) {
        self.records.room.set_loading(false);
    }
}

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;
    use crate::tier::identity::tests::{at_each_step, with_failing};
    use crate::tier::reads::ReadLimits;
    use crate::tier::segment::Spare;
    use crate::tier::{Record, TierStats};
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::io::ErrorKind::{InvalidData, NotFound, StorageFull};
    use std::os::unix::fs::{FileExt, MetadataExt};
    use std::path::Path;
    use std::process::Command;
    use std::time::Duration;

    /// 15 blocks of 64 bytes to a segment after its header.
    const SMALL: Options = Options {
        segment_len: 1024,
        batch_len: 256,
        align: 64,
        most_disk_bytes: 1 << 20,
        spare_files: 0,
        reads: ReadLimits {
            threads: 4,
            admitted: 4,
            bytes: 32 << 10,
            waiting: 1000,
        },
    };
    /// A payload that has a segment to itself.
    const ALONE: u32 = 900;

    const PUBLISH_STEPS: [&str; 7] = [
        "manifest create",
        "manifest write",
        "manifest sync",
        "capture sync dir",
        "snapshot rename",
        "snapshot sync dir",
        "capture unlink",
    ];

    fn create(path: &Path) -> DiskStore {
        DiskStore::new(TierDir::create(path).unwrap(), SMALL, |_| true).unwrap()
    }

    fn start_with(
        path: &Path,
        options: Options,
        snapshot: Option<SnapshotId>,
    ) -> io::Result<DiskStore> {
        let place = DiskPlace {
            path: path.to_owned(),
            options,
            may_grow: Box::new(|_| true),
        };
        DiskStore::recover(place, snapshot)
    }

    fn start(path: &Path, snapshot: Option<SnapshotId>) -> io::Result<DiskStore> {
        start_with(path, SMALL, snapshot)
    }

    fn refused(started: io::Result<DiskStore>) -> io::Error {
        started.err().expect("refused")
    }

    fn payload(key: u64, len: u32) -> Vec<u8> {
        let mut rng = StdRng::seed_from_u64(key);
        (0..len).map(|_| rng.r#gen()).collect()
    }

    fn expect(key: u64, len: u32) -> Expect {
        Expect {
            key_hash: key,
            db: 1,
            len,
        }
    }

    /// A record that is synced.
    fn append(store: &DiskStore, key: u64, len: u32) -> ExtentId {
        try_append(store, key, len).unwrap()
    }

    fn try_append(store: &DiskStore, key: u64, len: u32) -> io::Result<ExtentId> {
        let id = store.append(Record {
            key_hash: key,
            db: 1,
            kind: 1,
            payload: &payload(key, len),
        })?;
        store.durable(&[id]).wait().unwrap();
        Ok(id)
    }

    fn check(store: &DiskStore, id: ExtentId, key: u64, len: u32) {
        let read = store.read_now(store.pin(id, expect(key, len)), Instant::now());
        assert_eq!(*read.unwrap(), payload(key, len), "key {key}");
    }

    fn resolve(
        store: &DiskStore,
        kind: CaptureKind,
        ids: &[ExtentId],
    ) -> (Resolved, Vec<Location>) {
        let capture = store.capture(kind).unwrap();
        let at = ids.iter().map(|id| store.resolve(&capture, *id).unwrap());
        let at = at.collect();
        (store.resolved(capture), at)
    }

    fn publish(store: &DiskStore, ids: &[ExtentId]) -> (SnapshotId, Vec<Location>) {
        let (capture, at) = resolve(store, CaptureKind::Checkpoint, ids);
        (store.publish(capture).unwrap(), at)
    }

    /// What a dump says of a key on disk.
    type Named = (ExtentId, Location, u64, u32);

    fn bind_all(store: &DiskStore, named: &[Named]) {
        for &(id, at, _, len) in named {
            store.bind(id, at, len).unwrap();
        }
        store.bound();
        store.started();
        for &(id, _, key, len) in named {
            check(store, id, key, len);
        }
        assert_eq!(store.stats().records, named.len() as u64);
    }

    /// The names in a directory, sorted, but for the identity file's.
    fn names(path: &Path) -> Vec<String> {
        let names = fs::read_dir(path).unwrap();
        let mut names: Vec<String> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "identity")
            .collect();
        names.sort();
        names
    }

    fn dirs(path: &Path) -> Vec<String> {
        let mut names = names(path);
        names.retain(|name| !name.starts_with("seg-"));
        names
    }

    /// The bytes of all files but the identity's, each once.
    fn file_bytes(path: &Path) -> u64 {
        let mut files = BTreeMap::new();
        for entry in names(path) {
            let entry = path.join(entry);
            let inside = match entry.is_dir() {
                true => names(&entry).iter().map(|name| entry.join(name)).collect(),
                false => vec![entry],
            };
            for file in inside {
                // One may have gone since it was listed.
                if let Ok(found) = fs::metadata(file) {
                    files.insert(found.ino(), found.len());
                }
            }
        }
        files.values().sum()
    }

    /// Waits for what the thread `kividb-tier` does.
    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Waits until the store counts what is there: a file goes on counting until it is
    /// closed, which the thread that removes it does after its name went.
    fn counts_its_files(store: &DiskStore, path: &Path, what: &str) {
        until(what, || store.stats().disk_bytes == file_bytes(path));
    }

    /// A copy of a tier's directory, which shares no file with it. With `linked`, a
    /// file that is linked in several places is one in the copy too, and otherwise
    /// each link has its own.
    fn image(path: &Path, linked: bool) -> tempfile::TempDir {
        let image = tempfile::tempdir().unwrap();
        let mut copied = BTreeMap::new();
        let mut dirs = vec![(path.to_owned(), image.path().to_owned())];
        while let Some((from, to)) = dirs.pop() {
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let to = to.join(entry.file_name());
                let found = match entry.metadata() {
                    Ok(found) => found,
                    // The store's own thread may have removed it since.
                    Err(e) if e.kind() == NotFound => continue,
                    Err(e) => panic!("{e}"),
                };
                if found.is_dir() {
                    fs::create_dir(&to).unwrap();
                    dirs.push((entry.path(), to));
                } else if let Some(first) = copied.get(&found.ino()).filter(|_| linked) {
                    fs::hard_link(first, &to).unwrap();
                } else {
                    match fs::copy(entry.path(), &to) {
                        Ok(_) => drop(copied.insert(found.ino(), to)),
                        Err(e) if e.kind() == NotFound => {}
                        Err(e) => panic!("{e}"),
                    }
                }
            }
        }
        image
    }

    /// The process ends at every step of a checkpoint and of the removal of the
    /// one before. A start finds each snapshot that it could be asked for, whole.
    #[test]
    fn a_start_after_a_crash_at_any_step_finds_its_snapshot() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let [a, b] = [1, 2].map(|key| append(&store, key, ALONE));
        let (first, at) = publish(&store, &[a, b]);
        store.installed(first);
        let of_first = [(a, at[0], 1, ALONE), (b, at[1], 2, ALONE)];
        store.release(a, ALONE);
        let c = append(&store, 3, 100);

        let images = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (take, of) = (images.clone(), path.path().to_owned());
        let hook = move |step| {
            // The other threads may be at work: what they remove is no one's.
            take.borrow_mut().push((step, image(&of, true)));
        };
        let (second, at) = at_each_step(hook, || {
            let (second, at) = publish(&store, &[b, c]);
            store.installed(second);
            (second, at)
        });
        let of_second = [(b, at[0], 2, ALONE), (c, at[1], 3, 100)];

        let images = images.borrow();
        let steps: BTreeSet<_> = images.iter().map(|(step, _)| *step).collect();
        for step in PUBLISH_STEPS {
            assert!(steps.contains(step), "{step} is not among {steps:?}");
        }
        assert!(steps.contains("capture link") && steps.contains("capture remove"));
        let (mut firsts, mut seconds) = (0, 0);
        for (step, image) in images.iter() {
            let found = dirs(image.path());
            let named = [(first, &of_first[..]), (second, &of_second[..])];
            let mut started = 0;
            for (snapshot, named) in named {
                if !found.contains(&format!("snap-{}", snapshot.number)) {
                    let e = refused(start(image.path(), Some(snapshot)));
                    assert_eq!(e.kind(), NotFound, "{step}");
                    continue;
                }
                started += 1;
                // Twice: a start ends too, before its first checkpoint.
                for _ in 0..2 {
                    let store = start(image.path(), Some(snapshot)).unwrap();
                    bind_all(&store, named);
                    assert!(
                        dirs(image.path())
                            .iter()
                            .all(|dir| dir.starts_with("snap-"))
                    );
                    counts_its_files(&store, image.path(), step);
                }
                if snapshot == first {
                    firsts += 1;
                } else {
                    seconds += 1;
                }
            }
            assert!(started > 0, "{step}");
        }
        assert!(firsts > 5 && seconds > 2, "{firsts}, {seconds}");
    }

    /// A rename that was not synced may be undone by a loss of power, and so may
    /// links that were not.
    #[test]
    fn what_a_loss_of_power_can_undo_leaves_the_snapshot_before() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let a = append(&store, 1, ALONE);
        let (first, at) = publish(&store, &[a]);
        store.installed(first);
        let b = append(&store, 2, ALONE);
        let named = [(a, at[0], 1, ALONE)];
        let (capture, _) = resolve(&store, CaptureKind::Checkpoint, &[a, b]);
        let failed = with_failing(["snapshot sync dir"; 2], || store.publish(capture));
        assert_eq!(failed.unwrap_err().to_string(), "snapshot sync dir");
        drop(store);
        let newest = dirs(path.path()).pop().unwrap();
        assert_eq!(dirs(path.path()).len(), 2);

        let undone = image(path.path(), true);
        let (name, temp) = (
            undone.path().join(&newest),
            undone.path().join("capture-9.tmp"),
        );
        fs::rename(name, &temp).unwrap();
        for lost in names(&temp) {
            fs::remove_file(temp.join(lost)).unwrap();
            let store = start(undone.path(), Some(first)).unwrap();
            assert!(temp.exists(), "nothing goes before the ids are bound");
            drop(store);
        }
        bind_all(&start(undone.path(), Some(first)).unwrap(), &named);
        assert!(!temp.exists());
        // Or it is there.
        let store = start(path.path(), Some(first)).unwrap();
        bind_all(&store, &named);
        assert_eq!(store.stats().snapshots, 2);
        let (third, _) = publish(&store, &[a]);
        store.installed(third);
        assert_eq!(dirs(path.path()), [format!("snap-{}", third.number)]);
    }

    /// Whatever fails, the snapshot before stays, and the next one is as good as
    /// any.
    #[test]
    fn a_publication_that_fails_leaves_the_one_before() {
        for step in &PUBLISH_STEPS[..6] {
            for twice in [false, true] {
                let path = tempfile::tempdir().unwrap();
                let store = create(path.path());
                let a = append(&store, 1, ALONE);
                let (first, at) = publish(&store, &[a]);
                store.installed(first);
                let before = names(path.path());
                let (capture, _) = resolve(&store, CaptureKind::Checkpoint, &[a]);
                let second = if twice { "capture unlink" } else { step };
                let failed = with_failing([step, second], || store.publish(capture));
                assert_eq!(failed.unwrap_err().to_string(), *step);
                let unknown = *step == "snapshot sync dir";
                assert_eq!(store.stats().snapshots, 1 + u64::from(unknown), "{step}");
                if !unknown {
                    // By the thread that removes, if it could not be at once.
                    until(step, || dirs(path.path()).len() == 1);
                    until(step, || names(path.path()).len() >= before.len());
                }
                check(&store, a, 1, ALONE);
                let (third, of_third) = publish(&store, &[a]);
                assert!(third.number > first.number + 1);
                store.installed(third);
                assert_eq!(store.stats().snapshots, 1);
                assert_eq!(dirs(path.path()), [format!("snap-{}", third.number)]);
                counts_its_files(&store, path.path(), "its files");
                drop(store);
                assert_eq!(refused(start(path.path(), Some(first))).kind(), NotFound);
                assert_eq!(at, of_third);
                let store = start(path.path(), Some(third)).unwrap();
                bind_all(&store, &[(a, of_third[0], 1, ALONE)]);
            }
        }
    }

    /// The rename is done, or may be, and gives an error: the directory keeps its
    /// room, and goes with the next snapshot.
    #[test]
    fn a_rename_that_fails_and_is_done_is_an_unknown_outcome() {
        for (steps, snapshots) in [
            (["after snapshot rename"; 2], 2),
            (["after snapshot rename", "snapshot look"], 2),
            (["snapshot rename"; 2], 1),
        ] {
            let path = tempfile::tempdir().unwrap();
            let store = create(path.path());
            let [a, b] = [1, 2].map(|key| append(&store, key, ALONE));
            let (first, at) = publish(&store, &[a]);
            store.installed(first);
            let (capture, of_both) = resolve(&store, CaptureKind::Checkpoint, &[a, b]);
            let failed = with_failing(steps, || store.publish(capture));
            assert_eq!(failed.unwrap_err().to_string(), "snapshot rename");
            assert_eq!(store.stats().snapshots, snapshots, "{steps:?}");
            assert_eq!(dirs(path.path()).len() as u64, snapshots, "{steps:?}");
            // Only what failed has it by then.
            store.release(b, ALONE);
            append(&store, 3, ALONE);
            let name = path.path().join(format!("seg-{}.dat", of_both[1].segment));
            until("its own name goes", || {
                !name.exists() && store.stats().disk_bytes == file_bytes(path.path())
            });
            let image = image(path.path(), true);
            let store_of_first = start(image.path(), Some(first)).unwrap();
            bind_all(&store_of_first, &[(a, at[0], 1, ALONE)]);
            let (third, _) = publish(&store, &[a]);
            store.installed(third);
            assert_eq!(dirs(path.path()), [format!("snap-{}", third.number)]);
            counts_its_files(&store, path.path(), "its files");
        }
    }

    #[test]
    fn a_manifest_longer_than_any_is_not_read() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let (snapshot, _) = publish(&store, &[]);
        drop(store);
        let manifest = format!("snap-{}/manifest", snapshot.number);
        let file = fs::File::options()
            .write(true)
            .open(path.path().join(manifest));
        // It takes no space: only its length is wrong.
        file.unwrap().set_len(3 << 30).unwrap();
        let e = refused(start(path.path(), Some(snapshot)));
        assert_eq!(e.kind(), InvalidData);
        assert!(
            e.to_string().contains("longer than one of this tier"),
            "{e}"
        );
    }

    /// More files than the system gives any process.
    #[test]
    fn a_tier_that_could_open_too_many_files_is_refused() {
        let path = tempfile::tempdir().unwrap();
        let options = Options {
            most_disk_bytes: 1 << 60,
            ..SMALL
        };
        // In a process of its own: what it reserves stays reserved.
        const CHILD: &str = "KIVIDB_TIER_FILES_TEST_CHILD";
        if let Some(path) = std::env::var_os(CHILD) {
            let dir = TierDir::create(path.as_ref()).unwrap();
            let e = DiskStore::new(dir, options, |_| true).err().unwrap();
            assert!(e.to_string().contains("ulimit -n"), "{e}");
            assert!(names(path.as_ref()).is_empty());
            return;
        }
        let name = "tier::disk::snapshots::tests::a_tier_that_could_open_too_many_files_is_refused";
        let child = Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact"])
            .env(CHILD, path.path())
            .stdout(std::process::Stdio::null())
            .status();
        assert!(child.unwrap().success());
    }

    #[test]
    fn short_segments_and_new_ones_are_open_together() {
        let most = |found: &[u64]| SMALL.open_files(found) - 32;
        assert_eq!(most(&[]), 1024);
        // Each has the room of a new one.
        assert_eq!(most(&[1024; 100]), 1024);
        assert_eq!(most(&[1 << 20; 100]), 1024);
        // 100 of a sixteenth leave room for 1,017.
        assert_eq!(most(&[64; 100]), 100 + 1017);
        assert_eq!(most(&[&[64; 100][..], &[1024; 50]].concat()), 100 + 1017);
        // More than there is room for.
        assert_eq!(most(&[1000; 3000]), 3000);
    }

    #[test]
    fn a_capture_that_cannot_link_fails_and_leaves_nothing() {
        for step in ["capture create", "capture open", "capture link"] {
            let path = tempfile::tempdir().unwrap();
            let store = create(path.path());
            let [a, b] = [1, 2].map(|key| append(&store, key, ALONE));
            let capture = store.capture(CaptureKind::FullSync).unwrap();
            if step == "capture link" {
                store.resolve(&capture, a).unwrap();
            }
            let failed = with_failing([step; 2], || store.resolve(&capture, b));
            assert_eq!(failed.unwrap_err().to_string(), step);
            store.release(b, ALONE);
            drop(capture);
            assert!(dirs(path.path()).is_empty(), "{step}");
            // The turn is free, and so is the id.
            let (capture, at) = resolve(&store, CaptureKind::FullSync, &[a]);
            let read = store.read_captured(&capture, at[0], expect(1, ALONE), Instant::now());
            assert_eq!(*read.wait().unwrap(), payload(1, ALONE));
            assert_eq!(append(&store, 3, 5), b);
        }
    }

    /// A link that is there though making it gave an error takes room until it is gone,
    /// whatever becomes of the segment.
    #[test]
    fn a_link_that_may_be_there_keeps_the_room_of_its_file() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let a = append(&store, 1, ALONE);
        let capture = store.capture(CaptureKind::FullSync).unwrap();
        let failed = with_failing(["after capture link"; 2], || store.resolve(&capture, a));
        assert_eq!(failed.unwrap_err().to_string(), "capture link");
        // The directory cannot go while it holds this.
        let dir = path.path().join(dirs(path.path()).pop().unwrap());
        let unknown = dir.join("unknown");
        fs::write(&unknown, "").unwrap();
        drop(capture);
        store.release(a, ALONE);
        append(&store, 2, ALONE);
        let link = names(&dir)
            .into_iter()
            .find(|name| name.starts_with("seg-"));
        let link = link.expect("it was made");
        until("its own name goes", || !path.path().join(&link).exists());
        assert!(dir.join(&link).exists());
        counts_its_files(&store, path.path(), "the link counts");
        fs::remove_file(unknown).unwrap();
        until("the directory goes", || !dir.exists());
        counts_its_files(&store, path.path(), "its room is given back");
    }

    /// A start would find it until then.
    #[test]
    fn a_snapshot_that_is_to_go_is_listed_while_it_is_there() {
        use std::os::unix::fs::PermissionsExt;
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let a = append(&store, 1, ALONE);
        let (first, _) = publish(&store, &[a]);
        let (second, _) = publish(&store, &[]);
        let may_change = |mode| {
            let mode = fs::Permissions::from_mode(mode);
            fs::set_permissions(path.path(), mode).unwrap();
        };
        let listed = || {
            let there = store.published().into_iter();
            there
                .map(|one| (one.number, one.values))
                .collect::<Vec<_>>()
        };
        may_change(0o500);
        store.installed(second);
        let both = [(first.number, true), (second.number, false)];
        let (now, later) = (listed(), {
            std::thread::sleep(Duration::from_millis(50));
            listed()
        });
        may_change(0o700);
        assert_eq!((now.as_slice(), later.as_slice()), (&both[..], &both[..]));
        until("it goes", || listed() == both[1..]);
        assert_eq!(dirs(path.path()), [format!("snap-{}", second.number)]);
    }

    /// A snapshot that could not be removed is tried again, and has lost its name
    /// at the first try that came so far.
    #[test]
    fn a_snapshot_that_cannot_be_removed_is_tried_again() {
        for step in ["snapshot retire", "capture unlink", "capture remove"] {
            let path = tempfile::tempdir().unwrap();
            let store = create(path.path());
            let a = append(&store, 1, ALONE);
            publish(&store, &[a]);
            let (second, _) = publish(&store, &[]);
            with_failing([step; 2], || store.installed(second));
            assert_eq!(store.stats().snapshots, 1);
            until(step, || dirs(path.path()).len() == 1);
            store.release(a, ALONE);
            until(step, || store.stats().disk_bytes == file_bytes(path.path()));
        }
    }

    /// Each file that the snapshot needs, gone or changed.
    #[test]
    fn a_start_is_refused_when_a_file_of_its_snapshot_is_not_the_one() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let [a, b] = [1, 2].map(|key| append(&store, key, ALONE));
        let (snapshot, _) = publish(&store, &[a, b]);
        drop(store);
        let snap = format!("snap-{}", snapshot.number);
        let segments = names(&path.path().join(&snap));
        let segments: Vec<_> = segments.iter().filter(|name| *name != "manifest").collect();
        assert_eq!(segments.len(), 2);

        type Change<'a> = (&'a str, Box<dyn Fn(&Path) + 'a>);
        let flip = |at: usize| {
            move |file: &Path| {
                let mut bytes = fs::read(file).unwrap();
                bytes[at] ^= 1;
                // Not through the link.
                fs::remove_file(file).unwrap();
                fs::write(file, bytes).unwrap();
            }
        };
        let cut = |file: &Path| {
            let bytes = fs::read(file).unwrap();
            fs::remove_file(file).unwrap();
            fs::write(file, &bytes[..bytes.len() - 64]).unwrap();
        };
        let mut changes: Vec<Change> = vec![
            (segments[0], Box::new(|file| fs::remove_file(file).unwrap())),
            (segments[1], Box::new(cut)),
            (segments[1], Box::new(|file| fs::write(file, "").unwrap())),
            (segments[0], Box::new(flip(20))),
            (segments[0], Box::new(flip(63))),
            (
                segments[0],
                Box::new(|file| {
                    fs::remove_file(file).unwrap();
                    fs::copy(file.with_file_name(segments[1]), file).unwrap();
                }),
            ),
            (
                segments[0],
                Box::new(|file| {
                    fs::remove_file(file).unwrap();
                    std::os::unix::fs::symlink(file.with_file_name(segments[1]), file).unwrap();
                }),
            ),
            ("manifest", Box::new(|file| fs::remove_file(file).unwrap())),
            ("manifest", Box::new(cut)),
        ];
        let len = Manifest::len(2);
        changes.extend((0..len).map(|at| -> Change { ("manifest", Box::new(flip(at))) }));
        for (name, change) in changes {
            let image = image(path.path(), true);
            change(&image.path().join(&snap).join(name));
            let before = names(image.path());
            let e = refused(start(image.path(), Some(snapshot)));
            assert_eq!(e.kind(), InvalidData, "{e}");
            assert!(e.to_string().contains(name), "{e}");
            assert_eq!(
                names(image.path()),
                before,
                "nothing goes by a start that fails"
            );
        }
        // The tier's own links do not matter, also where they are other files.
        let other = image(path.path(), true);
        fs::remove_file(other.path().join(segments[0])).unwrap();
        fs::remove_file(other.path().join(segments[1])).unwrap();
        fs::write(other.path().join(segments[1]), "another's").unwrap();
        for image in [other, image(path.path(), false)] {
            let store = start(image.path(), Some(snapshot)).unwrap();
            let at = segments.iter().map(|name| Location {
                segment: name[4..name.len() - 4].parse().unwrap(),
                offset: 64,
            });
            let named = [(a, 1), (b, 2)].into_iter().zip(at);
            let named: Vec<Named> = named.map(|((id, key), at)| (id, at, key, ALONE)).collect();
            bind_all(&store, &named);
            counts_its_files(&store, image.path(), "its files");
            let (_, again) = publish(&store, &[a, b]);
            assert_eq!(again, [named[0].1, named[1].1]);
        }
    }

    #[test]
    fn a_start_refuses_what_is_not_a_snapshots_and_keeps_it() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let (first, _) = publish(&store, &[]);
        let (second, _) = publish(&store, &[]);
        drop(store);
        for snapshot in [first, second] {
            let unknown = path.path().join(format!("snap-{}", snapshot.number));
            for name in ["notes.txt", "seg-1.dat.tmp", "seg-01.dat", "identity"] {
                let unknown = unknown.join(name);
                fs::write(&unknown, "kept").unwrap();
                let e = refused(start(path.path(), Some(first)));
                assert_eq!(e.kind(), InvalidData, "{e}");
                assert!(e.to_string().contains(name), "{e}");
                assert_eq!(fs::read(&unknown).unwrap(), b"kept");
                fs::remove_file(unknown).unwrap();
            }
        }
        start(path.path(), Some(first)).unwrap();
    }

    /// A segment that is empty by then has no name in the tier's own directory:
    /// it has one again after a start, or the next capture could not link it.
    #[test]
    fn a_segment_only_a_snapshot_has_is_the_tiers_again() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let a = append(&store, 1, ALONE);
        let (first, at) = publish(&store, &[a]);
        store.release(a, ALONE);
        append(&store, 2, ALONE);
        let name = path.path().join(format!("seg-{}.dat", at[0].segment));
        until("it is unlinked", || !name.exists());
        counts_its_files(&store, path.path(), "it counts");
        drop(store);
        let store = start(path.path(), Some(first)).unwrap();
        bind_all(&store, &[(a, at[0], 1, ALONE)]);
        let (second, again) = publish(&store, &[a]);
        assert_eq!(again, at);
        store.installed(second);
        drop(store);
        let store = start(path.path(), Some(second)).unwrap();
        bind_all(&store, &[(a, at[0], 1, ALONE)]);
        store.release(a, ALONE);
        let (third, _) = publish(&store, &[]);
        store.installed(third);
        until("nothing has it", || {
            store.stats().disk_bytes == file_bytes(path.path())
        });
        assert!(!name.exists());
    }

    /// In however many directories it is, and whoever lets go of it last.
    #[test]
    fn a_file_counts_once_until_nobody_links_it() {
        let path = tempfile::tempdir().unwrap();
        let options = Options {
            most_disk_bytes: 3 * 1024 + 1023,
            ..SMALL
        };
        let dir = TierDir::create(path.path()).unwrap();
        let store = DiskStore::new(dir, options, |_| true).unwrap();
        let ids = [1, 2, 3].map(|key| append(&store, key, ALONE));
        let (snapshot, _) = publish(&store, &ids);
        let (backup, at) = resolve(&store, CaptureKind::Backup, &ids[1..]);
        let full = |store: &DiskStore| {
            let record = Record {
                key_hash: 9,
                db: 1,
                kind: 1,
                payload: &[0; ALONE as usize],
            };
            let kind = store.append(record).err().map(|e| e.kind());
            assert_eq!(kind, Some(StorageFull));
        };
        full(&store);
        ids.iter().for_each(|&id| store.release(id, ALONE));
        full(&store);
        counts_its_files(&store, path.path(), "its files");
        let (later, _) = publish(&store, &[]);
        store.installed(later);
        // The first segment was the snapshot's alone.
        append(&store, 4, ALONE);
        full(&store);
        let read = store.read_captured(&backup, at[1], expect(3, ALONE), Instant::now());
        assert_eq!(*read.wait().unwrap(), payload(3, ALONE));
        drop(backup);
        append(&store, 5, ALONE);
        append(&store, 6, ALONE);
        full(&store);
        assert!(snapshot.number < later.number);
        counts_its_files(&store, path.path(), "its files");
    }

    #[test]
    fn a_capture_without_records_has_no_directory() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        append(&store, 1, 10);
        let (capture, _) = resolve(&store, CaptureKind::FullSync, &[]);
        assert!(dirs(path.path()).is_empty());
        drop(capture);
        // A checkpoint's says that it names none.
        let (snapshot, _) = publish(&store, &[]);
        drop(store);
        bind_all(&start(path.path(), Some(snapshot)).unwrap(), &[]);
        assert_eq!(names(path.path()), [format!("snap-{}", snapshot.number)]);
    }

    /// Of a full sync and a backup that a crash cut short. What is not bound goes
    /// with them, and no name of a start is used again.
    #[test]
    fn a_start_removes_what_no_start_needs() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let [a, b] = [1, 2].map(|key| append(&store, key, ALONE));
        let (snapshot, at) = publish(&store, &[a]);
        let (_sync, _) = resolve(&store, CaptureKind::FullSync, &[a, b]);
        let resolving = store.capture(CaptureKind::Backup).unwrap();
        store.resolve(&resolving, b).unwrap();
        let image = image(path.path(), true);
        assert_eq!(dirs(image.path()).len(), 3);
        let store = start(image.path(), Some(snapshot)).unwrap();
        assert_eq!(dirs(image.path()).len(), 3, "not yet");
        bind_all(&store, &[(a, at[0], 1, ALONE)]);
        let seg = format!("seg-{}.dat", at[0].segment);
        assert_eq!(
            names(image.path()),
            [seg, format!("snap-{}", snapshot.number)]
        );
        let c = append(&store, 3, 10);
        let (_, at) = publish(&store, &[c]);
        assert!(at[0].segment >= 1024, "from the limit");
    }

    /// It does not fail the start, and is tried again.
    #[test]
    fn what_cannot_be_removed_at_a_start_goes_later() {
        for step in ["segment unlink", "capture unlink", "capture remove"] {
            let path = tempfile::tempdir().unwrap();
            let store = create(path.path());
            let [a, b] = [1, 2].map(|key| append(&store, key, ALONE));
            let (snapshot, at) = publish(&store, &[a]);
            let _backup = resolve(&store, CaptureKind::Backup, &[b]);
            let image = image(path.path(), true);
            let store = start(image.path(), Some(snapshot)).unwrap();
            with_failing([step; 2], || bind_all(&store, &[(a, at[0], 1, ALONE)]));
            until(step, || {
                names(image.path()).len() == 2
                    && store.stats().disk_bytes == file_bytes(image.path())
            });
        }
    }

    #[test]
    #[should_panic(expected = "an append before bound()")]
    #[cfg(debug_assertions)]
    fn an_append_before_the_ids_are_bound_panics() {
        let path = tempfile::tempdir().unwrap();
        drop(create(path.path()));
        append(&start(path.path(), None).unwrap(), 1, 1);
    }

    #[test]
    fn what_a_dump_cannot_name_is_not_bound() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let ids = [1, 2, 3].map(|key| append(&store, key, 200));
        let (snapshot, at) = publish(&store, &ids);
        drop(store);
        let fresh = || start(path.path(), Some(snapshot)).unwrap();
        let refused = |bound: io::Result<()>| assert_eq!(bound.unwrap_err().kind(), InvalidData);
        let store = fresh();
        refused(store.bind(ExtentId(0), at[0], 200));
        for offset in [0, 63, 1000, u32::MAX] {
            refused(store.bind(ids[0], Location { offset, ..at[0] }, 200));
        }
        let segment = at[0].segment + 1;
        refused(store.bind(ids[0], Location { segment, ..at[0] }, 200));
        refused(store.bind(ids[0], at[2], 300));
        drop(store);
        let store = fresh();
        store.bind(ids[0], at[0], 200).unwrap();
        refused(store.bind(ids[0], at[1], 200));
        assert_eq!(store.stats().records, 1, "what is refused does not count");
        // One record for several ids: more than there is.
        drop(store);
        let store = fresh();
        let all = (1..).map(|id| store.bind(ExtentId(id), at[0], 200));
        refused(all.take(20).collect());
        // By the id it had, and read by it.
        drop(store);
        let store = fresh();
        for id in [ids[2].0 + 1, 70_000, u32::MAX] {
            refused(store.bind(ExtentId(id), at[0], 200));
        }
        bind_all(&store, &[(ids[0], at[1], 2, 200), (ids[2], at[0], 1, 200)]);
    }

    #[test]
    fn segments_of_another_length_are_read_after_a_start() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let a = append(&store, 1, ALONE);
        let (snapshot, at) = publish(&store, &[a]);
        drop(store);
        let options = Options {
            segment_len: 512,
            reads: ReadLimits {
                bytes: 512,
                ..SMALL.reads
            },
            ..SMALL
        };
        let store = start_with(path.path(), options, Some(snapshot)).unwrap();
        bind_all(&store, &[(a, at[0], 1, ALONE)]);
        assert!(store.max_payload() < ALONE);
        check(&store, append(&store, 2, 300), 2, 300);
    }

    /// Demotion is stopped: captures, publications and starts go on, and the retry
    /// is made while a capture has the turn.
    #[test]
    fn captures_go_on_while_demotion_is_stopped() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let stop = store.records.sync_stop.clone();
        let hour = Duration::from_secs(3600);
        let record = |key, payload| Record {
            key_hash: key,
            db: 1,
            kind: 1,
            payload,
        };
        let [a, b] = [1, 2].map(|key| append(&store, key, 100));
        // In the same segment, after what is synced: written, and its sync fails.
        let bytes = payload(3, 100);
        let lost = store.append(record(3, &bytes)).unwrap();
        let (segment, at) = store.records.hold(lost).unwrap();
        let batch = store.records.open.lock().batch.take().map(|mut b| {
            b.close();
            b
        });
        batch.unwrap().write().unwrap();
        assert!(segment.awaits_sync(at));
        with_failing(["segment data sync"; 2], || {
            segment.sync(|| stop.sync_failed())
        })
        .unwrap_err();
        drop(segment);
        assert!(store.stats().demotion_stopped);
        stop.set_left(hour);
        assert_eq!(
            store.append(record(4, &bytes)).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );

        let (first, of_first) = publish(&store, &[a, b]);
        store.installed(first);
        assert!(store.stats().demotion_stopped, "a publication is no retry");
        {
            let image = image(path.path(), true);
            let store = start(image.path(), Some(first)).unwrap();
            bind_all(
                &store,
                &[(a, of_first[0], 1, 100), (b, of_first[1], 2, 100)],
            );
            assert!(!store.stats().demotion_stopped);
            append(&store, 9, 100);
        }

        // The cut is before the retry.
        let capture = store.capture(CaptureKind::Checkpoint).unwrap();
        store.release(lost, 100);
        store.release(b, 100);
        stop.set_left(Duration::ZERO);
        let retry = store.append(record(4, &payload(4, 100))).unwrap();
        assert!(retry != lost && retry != b, "ids of the capture");
        store.durable(&[retry]).wait().unwrap();
        until("the stop ends", || !store.stats().demotion_stopped);
        let at = [a, b].map(|id| store.resolve(&capture, id).unwrap());
        assert!(store.resolve(&capture, lost).is_err(), "it is not synced");
        let second = store.publish(store.resolved(capture)).unwrap();
        store.installed(second);
        let (third, of_third) = publish(&store, &[a, retry]);
        assert_ne!(of_third[0].segment, of_third[1].segment);
        check(&store, retry, 4, 100);
        drop(store);
        let other = image(path.path(), true);
        bind_all(
            &start(other.path(), Some(second)).unwrap(),
            &[(a, at[0], 1, 100), (b, at[1], 2, 100)],
        );
        bind_all(
            &start(path.path(), Some(third)).unwrap(),
            &[(a, of_third[0], 1, 100), (retry, of_third[1], 4, 100)],
        );
    }

    const WITH_SPARES: Options = Options {
        spare_files: 2,
        ..SMALL
    };

    /// A store whose next segment is made by the test: nobody else takes a spare.
    fn with_a_spare(path: &Path) -> (DiskStore, Spare, [Named; 2], SnapshotId) {
        let dir = TierDir::create(path).unwrap();
        let store = DiskStore::new(dir, WITH_SPARES, |_| true).unwrap();
        let [a, b, c] = [1, 2, 3].map(|key| append(&store, key, ALONE));
        let (first, at) = publish(&store, &[a, c]);
        store.installed(first);
        let named = [(a, at[0], 1, ALONE), (c, at[1], 3, ALONE)];
        let making = store.records.making.lock();
        store.release(b, ALONE);
        let mut spare = None;
        until("it is kept", || {
            store.records.remove_empty();
            spare = store.records.segments.take_spare();
            spare.is_some()
        });
        drop(making);
        (store, spare.unwrap(), named, first)
    }

    #[test]
    fn files_of_empty_segments_are_used_again() {
        let path = tempfile::tempdir().unwrap();
        let dir = TierDir::create(path.path()).unwrap();
        let store = DiskStore::new(dir, WITH_SPARES, |_| true).unwrap();
        let mut inodes = BTreeSet::new();
        let mut segments = BTreeSet::new();
        let mut last = None;
        for key in 0..60 {
            let id = append(&store, key, ALONE);
            check(&store, id, key, ALONE);
            let (segment, _) = store.records.hold(id).unwrap();
            assert!(segments.insert(segment.header().number), "numbers are new");
            let name = format!("seg-{}.dat", segment.header().number);
            inodes.insert(fs::metadata(path.path().join(name)).unwrap().ino());
            drop(segment);
            if let Some(id) = last.replace(id) {
                store.release(id, ALONE);
                // By the thread that removes.
                until("it is kept or used", || names(path.path()).len() <= 5);
            }
        }
        assert!(inodes.len() < 30, "{} files for 60 segments", inodes.len());
        counts_its_files(&store, path.path(), "its files");
        store.release(last.unwrap(), ALONE);
        store.records.use_segment(None);
        // The two, and the one made ahead of time.
        until("the others go", || names(path.path()).len() <= 3);
        counts_its_files(&store, path.path(), "each by its length");
        drop(store);
        // None of them is a start's.
        let store = start_with(path.path(), WITH_SPARES, None).unwrap();
        bind_all(&store, &[]);
        assert!(names(path.path()).is_empty());
    }

    /// A start opens its segments to be read, and they can be of another length.
    #[test]
    fn a_file_that_a_start_found_is_not_used_again() {
        let path = tempfile::tempdir().unwrap();
        let store = create(path.path());
        let a = append(&store, 1, ALONE);
        let (first, at) = publish(&store, &[a]);
        drop(store);
        let store = start_with(path.path(), WITH_SPARES, Some(first)).unwrap();
        bind_all(&store, &[(a, at[0], 1, ALONE)]);
        let (second, _) = publish(&store, &[]);
        store.installed(second);
        store.release(a, ALONE);
        let name = path.path().join(format!("seg-{}.dat", at[0].segment));
        until("it goes", || !name.exists());
        for key in 2..8 {
            append(&store, key, ALONE);
        }
    }

    /// At the bound a file that is kept is what the next segment is made in.
    #[test]
    fn spares_take_no_room_from_what_needs_it() {
        let path = tempfile::tempdir().unwrap();
        let options = Options {
            most_disk_bytes: 3 * 1024,
            ..WITH_SPARES
        };
        let dir = TierDir::create(path.path()).unwrap();
        let store = DiskStore::new(dir, options, |_| true).unwrap();
        for round in 0..20 {
            let ids = [0, 1, 2].map(|key| append(&store, round * 3 + key, ALONE));
            let full = try_append(&store, 99, ALONE).unwrap_err();
            assert_eq!(full.kind(), StorageFull);
            for (id, key) in ids.into_iter().zip(round * 3..) {
                check(&store, id, key, ALONE);
                store.release(id, ALONE);
            }
        }
        assert!(store.stats().disk_bytes <= 3 * 1024);
    }

    /// A write that the disk did not keep, though it said so, leaves what the segment
    /// before had there: a record of the same key, database and length.
    #[test]
    fn a_record_left_from_before_is_not_one_of_the_next_segment() {
        let path = tempfile::tempdir().unwrap();
        let (store, spare, ..) = with_a_spare(path.path());
        let old = {
            let mut bytes = vec![0; 1024];
            spare.file.read_exact_at(&mut bytes, 0).unwrap();
            bytes
        };
        let segment = store.records.make_segment_in(spare).unwrap();
        let name = format!("seg-{}.dat", segment.header().number);
        store.records.use_segment(Some(segment));
        // As the one that was there: key 2.
        let id = append(&store, 2, ALONE);
        check(&store, id, 2, ALONE);
        let file = fs::File::options().write(true).open(path.path().join(name));
        file.unwrap().write_all_at(&old[64..], 64).unwrap();
        let read = store.read_now(store.pin(id, expect(2, ALONE)), Instant::now());
        assert_eq!(read.unwrap_err().kind(), InvalidData);
    }

    /// The process ends at each step of it, and after it with a record in the new
    /// segment that no snapshot names.
    #[test]
    fn a_start_after_a_crash_while_a_file_is_used_again() {
        let path = tempfile::tempdir().unwrap();
        let (store, spare, named, first) = with_a_spare(path.path());
        let images = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (take, of) = (images.clone(), path.path().to_owned());
        let hook = move |step| take.borrow_mut().push((step, image(&of, true)));
        let segment = at_each_step(hook, || store.records.make_segment_in(spare)).unwrap();
        store.records.use_segment(Some(segment));
        append(&store, 4, ALONE);
        images.borrow_mut().push(("used", image(path.path(), true)));
        let steps: Vec<_> = images.borrow().iter().map(|(step, _)| *step).collect();
        let all = [
            "reuse take",
            "reuse write",
            "reuse sync",
            "reuse rename",
            "reuse sync dir",
            "used",
        ];
        assert_eq!(steps, all);
        for (step, image) in images.borrow().iter() {
            let before = names(image.path());
            assert!(before.len() >= 4, "{step}: {before:?}");
            let store = start_with(image.path(), WITH_SPARES, Some(first)).unwrap();
            bind_all(&store, &named);
            until(step, || names(image.path()).len() == 3);
            counts_its_files(&store, image.path(), step);
            let id = append(&store, 5, ALONE);
            let (segment, _) = store.records.hold(id).unwrap();
            assert!(segment.header().number >= 1024, "{step}");
        }
    }

    /// A step fails: no segment, and no file that nobody counts.
    #[test]
    fn a_file_that_cannot_be_used_again_goes() {
        for step in [
            "reuse take",
            "reuse write",
            "reuse sync",
            "reuse rename",
            "reuse sync dir",
        ] {
            for second in [step, "segment unlink"] {
                let path = tempfile::tempdir().unwrap();
                let (store, spare, named, _) = with_a_spare(path.path());
                let made = with_failing([step, second], || store.records.make_segment_in(spare));
                assert_eq!(made.err().unwrap().to_string(), step);
                until(step, || !store.records.segments.has_leftovers());
                counts_its_files(&store, path.path(), step);
                for (id, _, key, len) in named {
                    check(&store, id, key, len);
                }
                check(&store, append(&store, 6, ALONE), 6, ALONE);
            }
        }
    }

    /// Random calls against the plain rules, with ends of the process among them.
    #[test]
    fn it_does_as_its_model() {
        for seed in 0..10 {
            let options = Options {
                spare_files: seed as usize % 3,
                ..SMALL
            };
            model(seed, options);
        }
    }

    fn model(seed: u64, options: Options) {
        struct Saved {
            id: SnapshotId,
            named: Vec<Named>,
        }
        let mut rng = StdRng::seed_from_u64(seed);
        let path = tempfile::tempdir().unwrap();
        let dir = TierDir::create(path.path()).unwrap();
        let mut store = DiskStore::new(dir, options, |_| true).unwrap();
        let mut live: BTreeMap<u32, (u64, u32)> = BTreeMap::new();
        let mut saved: Vec<Saved> = Vec::new();
        let mut streams: Vec<(Resolved, Vec<Named>)> = Vec::new();
        let mut last = 0;
        for key in 0..400 {
            match rng.gen_range(0..100) {
                0..45 => {
                    let len = rng.gen_range(0..500);
                    let id = append(&store, key, len);
                    assert!(live.insert(id.0, (key, len)).is_none(), "{id:?} is in use");
                }
                45..75 if !live.is_empty() => {
                    let at = rng.gen_range(0..live.len());
                    let (&id, &(_, len)) = live.iter().nth(at).unwrap();
                    live.remove(&id);
                    store.release(ExtentId(id), len);
                }
                75..90 => {
                    let kind = match rng.gen_range(0..3) {
                        0 => CaptureKind::Backup,
                        _ => CaptureKind::Checkpoint,
                    };
                    let capture = store.capture(kind).unwrap();
                    let frozen = live.clone();
                    let mut named = Vec::new();
                    for (&id, &(key, len)) in &frozen {
                        if live.contains_key(&id) && rng.gen_bool(0.3) {
                            live.remove(&id);
                            store.release(ExtentId(id), len);
                        }
                        if rng.gen_bool(0.2) {
                            let new = append(&store, 1000 + key, 30);
                            assert!(!frozen.contains_key(&new.0), "an id of the capture");
                            live.insert(new.0, (1000 + key, 30));
                        }
                        let at = store.resolve(&capture, ExtentId(id)).unwrap();
                        named.push((ExtentId(id), at, key, len));
                    }
                    if rng.gen_bool(0.1) {
                        continue;
                    }
                    let capture = store.resolved(capture);
                    if kind == CaptureKind::Backup {
                        streams.push((capture, named));
                        continue;
                    }
                    let id = store.publish(capture).unwrap();
                    assert!(id.number > last);
                    last = id.number;
                    saved.push(Saved { id, named });
                    if rng.gen_bool(0.7) {
                        store.installed(id);
                        saved.drain(..saved.len() - 1);
                    }
                }
                90..94 if !streams.is_empty() => {
                    let (capture, named) = streams.swap_remove(0);
                    for (_, at, key, len) in named {
                        let expect = expect(key, len);
                        let read = store.read_captured(&capture, at, expect, Instant::now());
                        assert_eq!(*read.wait().unwrap(), payload(key, len));
                    }
                }
                94..97 if !saved.is_empty() => {
                    streams.clear();
                    drop(store);
                    let from = &saved[rng.gen_range(0..saved.len())];
                    store = start_with(path.path(), options, Some(from.id)).unwrap();
                    bind_all(&store, &from.named);
                    let bound = from.named.iter();
                    live = bound.map(|&(id, _, key, len)| (id.0, (key, len))).collect();
                }
                _ => {}
            }
            let TierStats {
                records,
                live_bytes,
                snapshots,
                ..
            } = store.stats();
            let bytes = live.values().map(|&(_, len)| u64::from(len)).sum::<u64>();
            assert_eq!((records, live_bytes), (live.len() as u64, bytes), "{seed}");
            assert_eq!(snapshots, saved.len() as u64, "{seed}");
        }
        for (&id, &(key, len)) in &live {
            check(&store, ExtentId(id), key, len);
            store.release(ExtentId(id), len);
        }
        drop(streams);
        let (last, _) = publish(&store, &[]);
        store.installed(last);
        until("the files go", || {
            let segments = names(path.path()).len() - 1;
            segments <= 2 + options.spare_files
                && store.stats().disk_bytes == file_bytes(path.path())
        });
    }

    /// Keys written, deleted and read while captures are taken side by side.
    ///
    /// Each thread keeps [`KEYS`] at the most, whatever the speed of the captures
    /// beside it: what they, two captures, the last snapshot and the one before hold
    /// has room in the tier, with a segment to each record. What is released while a
    /// capture has the turn comes on top, without a bound but the tier's: an append
    /// that finds no room then has it once the turn is over.
    #[test]
    fn captures_beside_threads_that_write_have_what_was_there() {
        const KEYS: usize = 50;
        const { assert!(5 * 3 * KEYS as u64 * 1024 < SMALL.most_disk_bytes) };
        let path = tempfile::tempdir().unwrap();
        let dir = TierDir::create(path.path()).unwrap();
        let store = &DiskStore::new(dir, WITH_SPARES, |_| true).unwrap();
        // What the engine has under its write gate: each key's record.
        let keys = &parking_lot::RwLock::new(BTreeMap::<u64, (ExtentId, u32)>::new());
        let stop = &std::sync::atomic::AtomicBool::new(false);
        let last = std::thread::scope(|scope| {
            for thread in 0..3 {
                scope.spawn(move || {
                    let mut rng = StdRng::seed_from_u64(thread);
                    let mut next = thread;
                    let mut mine = Vec::new();
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        next += 3;
                        let len = rng.gen_range(0..300);
                        let end = Instant::now() + Duration::from_secs(60);
                        let id = loop {
                            match try_append(store, next, len) {
                                Ok(id) => break id,
                                Err(e) => assert_eq!(e.kind(), StorageFull),
                            }
                            assert!(Instant::now() < end, "no room: {:?}", store.stats());
                            std::thread::sleep(Duration::from_millis(1));
                        };
                        keys.write().insert(next, (id, len));
                        mine.push(next);
                        while mine.len() == KEYS || mine.len() > 1 && rng.gen_bool(0.4) {
                            let old = mine.swap_remove(rng.gen_range(0..mine.len()));
                            let (id, len) = keys.write().remove(&old).unwrap();
                            store.release(id, len);
                        }
                    }
                });
            }
            let captures: Vec<_> = [CaptureKind::Checkpoint, CaptureKind::FullSync]
                .map(|kind| {
                    scope.spawn(move || {
                        let mut last = None;
                        for _ in 0..40 {
                            let capture = store.capture(kind).unwrap();
                            let frozen = keys.write().clone();
                            let named: Vec<Named> = frozen
                                .into_iter()
                                .map(|(key, (id, len))| {
                                    (id, store.resolve(&capture, id).unwrap(), key, len)
                                })
                                .collect();
                            let capture = store.resolved(capture);
                            for &(_, at, key, len) in &named {
                                let expect = expect(key, len);
                                let until = Instant::now() + Duration::from_secs(20);
                                let read = store.read_captured(&capture, at, expect, until);
                                assert_eq!(*read.wait().unwrap(), payload(key, len));
                            }
                            if kind == CaptureKind::Checkpoint {
                                let snapshot = store.publish(capture).unwrap();
                                store.installed(snapshot);
                                last = Some((snapshot, named));
                            }
                        }
                        last
                    })
                })
                .into_iter()
                .collect();
            let last = captures
                .into_iter()
                .filter_map(|t| t.join().unwrap())
                .next();
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            last.unwrap()
        });
        let (snapshot, named) = last;
        assert_eq!(store.stats().records, keys.read().len() as u64);
        let image = image(path.path(), true);
        bind_all(&start(image.path(), Some(snapshot)).unwrap(), &named);
    }
}
