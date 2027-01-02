//! The disk store: appends records to segments, syncs them, finds them by
//! their ids and reads them back.
//!
//! The rules are in `docs/design/tiered-storage-disk-architecture.md` (2, 3,
//! 5 and 7). Captures, and a start from a snapshot, are in [`snapshots`].

mod snapshots;

pub use snapshots::{DiskPlace, Resolved, Resolving};

use super::extent::{ExtentTable, Place, Released};
use super::format::{
    Manifest, SEGMENT_HEADER_LEN, SegmentHeader, decode_record, invalid, payload_range, record_len,
};
use super::identity::{NotMade, TierDir};
use super::reads::{ReadLimits, Reads};
use super::room::{Charge, Room};
use super::segment::{Batch, Segment, Segments, Spare, Synced};
use super::stop::{Retry, SyncStop};
use super::sync::mpsc::{Receiver, Sender, channel};
use super::sync::{
    Arc, AtomicBool, Condvar, Level, Mutex, Order, RwLock, Thread, park, park_timeout, wait_until,
};
use super::{
    Buf, Completer, Completion, Expect, ExtentId, Record, SegmentStore, TierStats, completion,
};
use crate::cpus::BuilderExt;
use crate::loglevel::WARN;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The bytes of a segment. The longest record is one that fills it.
    pub segment_len: u32,
    /// The bytes written at a time. A longer record is written alone.
    pub batch_len: u32,
    /// Batches start and end at multiples of this, a power of two.
    pub align: u32,
    /// What the segments' files may take together. Each counts at the most it
    /// may grow to, from before it is made.
    pub most_disk_bytes: u64,
    /// The files of empty segments kept for the next ones. They are written over, and
    /// a sync then writes nothing of the file but what was put in it. Each counts
    /// towards `most_disk_bytes`, as long as it is.
    pub spare_files: usize,
    pub reads: ReadLimits,
}

/// To be tuned once there are measurements on NVMe. `TierStats::reads_refused`
/// says when it was too low.
const MOST_WAITING: usize = 16 << 10;

impl Options {
    /// Every segment in use has its file open, so that no read waits for one to be
    /// opened. An error when the system does not let the process have as many.
    fn reserve_files(&self, found: &[u64]) -> io::Result<()> {
        let files = self.open_files(found);
        crate::client_registry::reserve_tier_files(files).map_err(|e| {
            io::Error::other(format!(
                "the storage tier can have {files} files open, by its bound on disk: {e}"
            ))
        })
    }

    /// The files a tier of this size has open at the most: one for each segment, and
    /// some for its directory, the captures' and a segment being made. Those of a
    /// load that goes past the bound are not among them.
    ///
    /// `found` has the lengths of the segments that a start opens. They count on
    /// disk at those, so that new ones fit beside the short ones. One that is as long
    /// as a new one or longer has the room of one at least, and counts as such.
    fn open_files(&self, found: &[u64]) -> usize {
        const OTHERS: usize = 32;
        let segment = u64::from(self.segment_len.max(1));
        let short = found.iter().filter(|&&len| len < segment);
        let (files, bytes) = short.fold((0, 0), |(files, bytes), len| (files + 1, bytes + len));
        let new = self.most_disk_bytes.saturating_sub(bytes) / segment;
        let new = usize::try_from(new).unwrap_or(usize::MAX);
        let most = new.saturating_add(files).max(found.len());
        most.saturating_add(OTHERS)
    }

    /// The sizes are provisional.
    pub fn new(most_disk_bytes: u64) -> Self {
        Options {
            segment_len: 64 << 20,
            batch_len: 256 << 10,
            align: 4096,
            most_disk_bytes,
            spare_files: 2,
            reads: ReadLimits {
                threads: 64,
                admitted: 64,
                bytes: 64 << 20,
                waiting: MOST_WAITING,
            },
        }
    }
}

pub struct DiskStore {
    records: Arc<Records>,
    dir: std::sync::Arc<TierDir>,
    /// The longest payload there is, or may be: a segment from before the start
    /// can be longer than those that are made now.
    longest_payload: u32,
    reads: Arc<Reads<Pinned>>,
    /// Those that read, and the one that fails reads at their deadlines.
    readers: Vec<JoinHandle<()>>,
    /// Syncs what [`SegmentStore::durable`] is asked for, and answers.
    syncer: Option<JoinHandle<()>>,
    /// Unlinks and closes the files of segments that are empty, and returns
    /// the chunks of the table that are free, for the releases that leave them:
    /// those hold a shard's lock. Also makes the next segment ahead of time.
    remover: Option<JoinHandle<()>>,
}

impl DiskStore {
    /// `may_grow` is asked, with no lock held, whether the table of ids may
    /// allocate that many bytes more. Two appends can be told yes for the same
    /// free memory: the answer reserves none.
    ///
    /// `InvalidInput` when no record would fit a segment, or the longest that
    /// does could not be read.
    pub fn new(
        dir: TierDir,
        options: Options,
        may_grow: impl Fn(usize) -> bool + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::start(dir, options, may_grow, spawn)
    }

    /// When a thread cannot be started, those that were are stopped and joined
    /// before this returns: `store` is dropped.
    fn start(
        dir: TierDir,
        options: Options,
        may_grow: impl Fn(usize) -> bool + Send + Sync + 'static,
        spawn: impl Fn(&str, Run) -> io::Result<JoinHandle<()>>,
    ) -> io::Result<Self> {
        let dir = std::sync::Arc::new(dir);
        options.reserve_files(&[])?;
        let (records, events) = Self::records(&dir, options, Box::new(may_grow))?;
        Self::run(dir, records, events, options.reads, 0, spawn)
    }

    fn records(
        dir: &std::sync::Arc<TierDir>,
        options: Options,
        may_grow: MayGrow,
    ) -> io::Result<(Records, Receiver<Event>)> {
        let region = options.align.max(SEGMENT_HEADER_LEN as u32);
        let make = dir.clone();
        let make = Box::new(move || make.create_segment(region, options.align));
        let unlink = dir.clone();
        let unlink = Box::new(move |number| unlink.unlink_segment(number));
        let (mut records, events) = Records::new(options, may_grow, make, unlink)?;
        let reuse = dir.clone();
        records.reuse =
            Box::new(move |old, file| reuse.reuse_segment(old, file, region, options.align));
        let remove = dir.clone();
        records.remove_dir = Box::new(move |number| remove.remove_capture(number));
        let free = dir.clone();
        records.free_bytes = Box::new(move || free.free_bytes());
        Ok((records, events))
    }

    /// Starts the threads. `longest_found` is the longest payload there can be in
    /// what a start found.
    fn run(
        dir: std::sync::Arc<TierDir>,
        records: Records,
        events: Receiver<Event>,
        limits: ReadLimits,
        longest_found: u32,
        spawn: impl Fn(&str, Run) -> io::Result<JoinHandle<()>>,
    ) -> io::Result<Self> {
        let longest_payload = records.max_payload.max(longest_found);
        let longest = record_len(longest_payload).ok_or(io::ErrorKind::InvalidInput)?;
        let reads = Reads::new(limits, longest)?;
        let mut store = DiskStore {
            records: Arc::new(records),
            dir,
            longest_payload,
            reads: Arc::new(reads),
            readers: Vec::new(),
            syncer: None,
            remover: None,
        };
        let records = store.records.clone();
        let run = move || records.sync_until_stopped(&events);
        store.syncer = Some(spawn("kividb-tier-sync", Box::new(run))?);
        let records = store.records.clone();
        let run = move || records.remove_until_stopped(Duration::from_millis(10));
        let remover = spawn("kividb-tier", Box::new(run))?;
        // Loom's models have threads of another type, and no `DiskStore`.
        #[cfg(not(all(test, kividb_loom)))]
        let _ = store.records.remover.set(remover.thread().clone());
        store.remover = Some(remover);
        for _ in 0..limits.threads {
            let reads = store.reads.clone();
            let run = move || reads.read_until_stopped(read);
            store
                .readers
                .push(spawn("kividb-tier-read", Box::new(run))?);
        }
        let reads = store.reads.clone();
        let run = move || reads.expire_until_stopped();
        store
            .readers
            .push(spawn("kividb-tier-wait", Box::new(run))?);
        Ok(store)
    }

    /// The longest payload that [`SegmentStore::append`] takes.
    pub fn max_payload(&self) -> u32 {
        self.records.max_payload
    }
}

type Run = Box<dyn FnOnce() + Send>;

fn spawn(name: &str, run: Run) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn_released(run)
}

impl SegmentStore for DiskStore {
    type Pinned = Pinned;

    /// It may write a batch and make a segment, so the caller holds no lock.
    fn append(&self, record: Record<'_>) -> io::Result<ExtentId> {
        self.records.append(&record)
    }

    fn durable(&self, extents: &[ExtentId]) -> Completion<()> {
        self.records.durable(extents)
    }

    fn record_hash(&self, key: &[u8]) -> u64 {
        xxhash_rust::xxh3::xxh3_64_with_seed(key, self.dir.seed())
    }

    fn pin(&self, extent: ExtentId, expect: Expect) -> Pinned {
        self.records.pin(extent, expect)
    }

    fn read(&self, pinned: Pinned, deadline: Instant) -> Completion<Buf> {
        match pinned.record_len() {
            Some(bytes) if pinned.expect.len <= self.longest_payload => {
                self.reads.read(pinned, bytes, deadline)
            }
            _ => Completion::ready(Err(invalid("no record is as long as that"))),
        }
    }

    fn release(&self, extent: ExtentId, len: u32) {
        self.records.release(extent, len);
    }

    fn stats(&self) -> TierStats {
        let (reads_in_flight, reads_refused) = self.reads.counts();
        TierStats {
            reads_in_flight,
            reads_refused,
            ..self.records.stats()
        }
    }
}

impl Drop for DiskStore {
    /// No call is under way, so what is still awaited can be synced, and is
    /// answered before this returns. It waits for the reads and the syncs that
    /// have begun, for as long as the disk takes over them.
    fn drop(&mut self) {
        self.reads.stop();
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
        self.records.tell(Event::Stop);
        if let Some(syncer) = self.syncer.take() {
            let _ = syncer.join();
        }
        self.records.stopped.store(true, Relaxed);
        self.records.wake_remover();
        if let Some(remover) = self.remover.take() {
            let _ = remover.join();
        }
    }
}

/// What the thread that syncs is told.
enum Event {
    Awaited(Awaited),
    /// An append has written a batch, or failed to.
    Written,
    Stop,
}

/// Records whose sync somebody waits for.
struct Awaited {
    records: LastRecords,
    waiter: Waiter,
}

enum Waiter {
    Caller(Completer<()>),
    Retry(Retry),
}

/// Of the records asked for, the last one in each segment. A segment is synced
/// from its start, so that one is synced only when those before it are. The
/// segments are held: nothing here goes by an id again.
#[derive(Default)]
struct LastRecords(Vec<(Arc<Segment>, u32)>);

impl LastRecords {
    fn add(&mut self, segment: Arc<Segment>, offset: u32) {
        let known = self.0.iter_mut();
        match known.into_iter().find(|(s, _)| Arc::ptr_eq(s, &segment)) {
            Some((_, last)) => *last = offset.max(*last),
            None => self.0.push((segment, offset)),
        }
    }

    /// Whether all are synced, once that is known. One that never will be
    /// settles it.
    fn answer(&self) -> Option<io::Result<()>> {
        let mut all = true;
        for (segment, offset) in &self.0 {
            match segment.synced(*offset) {
                Synced::Yes => {}
                Synced::Pending => all = false,
                Synced::Never => return Some(segment.check()),
            }
        }
        all.then_some(Ok(()))
    }

    fn any_in(&self, batch: &Batch) -> bool {
        let range = batch.range();
        let mut records = self.0.iter();
        records.any(|(segment, at)| Arc::ptr_eq(segment, batch.segment()) && range.contains(at))
    }
}

/// A record held where it is: its segment, which stays as long as this, and
/// with it the file and the batches not written.
#[derive(Clone)]
pub struct Pinned {
    /// `None` when the id had no record, against the rules.
    at: Option<(Arc<Segment>, u32)>,
    expect: Expect,
}

impl Pinned {
    /// What a read of it allocates for the record, header included.
    fn record_len(&self) -> Option<u32> {
        record_len(self.expect.len)
    }
}

/// A record read whole, lent as its payload.
struct Payload(Vec<u8>);

impl AsRef<[u8]> for Payload {
    fn as_ref(&self) -> &[u8] {
        &self.0[payload_range(self.0.len())]
    }
}

type MayGrow = Box<dyn Fn(usize) -> bool + Send + Sync>;
type MakeSegment = Box<dyn Fn() -> Result<(SegmentHeader, File), NotMade> + Send + Sync>;
/// Makes a segment in the file of the one with this number.
type ReuseSegment = Box<dyn Fn(u64, &File) -> Result<SegmentHeader, NotMade> + Send + Sync>;
type UnlinkSegment = Box<dyn Fn(u64) -> io::Result<()> + Send + Sync>;
/// By the number of the capture or the snapshot whose directory goes.
type RemoveDir = Box<dyn Fn(u64) -> io::Result<()> + Send + Sync>;
type FreeBytes = Box<dyn Fn() -> io::Result<u64> + Send + Sync>;

/// The directory of a snapshot, or of a capture that has ended, with the room of
/// the files in it.
struct LinkedDir {
    number: u64,
    /// A start may take it for a snapshot: it was published, or nearly.
    published: bool,
    segments: Vec<Arc<Charge>>,
    manifest: Option<Arc<Charge>>,
}

/// What a start found, until its ids are bound.
#[derive(Default)]
struct Found {
    /// Those the snapshot names, by their numbers. They are kept here: no slot
    /// may point to one yet.
    segments: HashMap<u64, Arc<Segment>>,
    /// The highest id the snapshot names.
    last_id: u32,
    /// The files that no start needs, for [`Segments::leave`].
    leftovers: Vec<(u64, Arc<Charge>)>,
    captures: Vec<LinkedDir>,
}

/// The store without its directory and its threads. Smaller in tests, as
/// [`ExtentTable`] is.
struct Records<const GROUP: usize = 256, const GROUPS: usize = 256, const CHUNKS: usize = 65_536> {
    table: ExtentTable<GROUP, GROUPS, CHUNKS>,
    segments: Segments,
    /// Held while a record is copied, and not during I/O.
    open: Mutex<Open>,
    /// Held while an append makes a segment, but not while one is made ahead of
    /// time: [`Next::UnderWay`] keeps others from making one then. Taken before
    /// `removing`.
    making: Mutex<Next>,
    /// Notified when [`Next::UnderWay`] ends.
    made: Condvar,
    /// Held while files are removed, so that whoever finds the disk full waits
    /// for one that is about to go.
    removing: Mutex<()>,
    segment_len: u32,
    batch_len: u32,
    max_payload: u32,
    room: Arc<Room>,
    sync_stop: Arc<SyncStop>,
    may_grow: MayGrow,
    make: MakeSegment,
    reuse: ReuseSegment,
    unlink: UnlinkSegment,
    remove_dir: RemoveDir,
    free_bytes: FreeBytes,
    /// A capture has the turn, or sweeps what was released meanwhile.
    turn: Mutex<bool>,
    /// Notified when the turn is free.
    turn_over: Condvar,
    /// Held while a snapshot is published, so that each has a higher number than
    /// those before.
    publishing: Mutex<()>,
    /// The snapshots a start might find, by their numbers from the lowest.
    published: Mutex<Vec<LinkedDir>>,
    /// Directories to be removed.
    doomed: Mutex<Vec<LinkedDir>>,
    /// `None` but during a start, until [`bound`](super::capture::Restart::bound).
    found: RwLock<Option<Found>>,
    /// To the thread that syncs, or nobody once that is gone.
    events: Sender<Event>,
    remover: OnceLock<Thread>,
    stopped: AtomicBool,
}

/// What a segment is made in.
enum NextFile {
    Room(Charge),
    Spare(Spare),
}

/// The segment that comes into use after the one that is.
#[derive(Default)]
enum Next {
    /// The append that needs it makes it: none was in use yet, or a panic ended
    /// the thread that makes them ahead of time.
    #[default]
    None,
    /// To be made ahead of time, once there is room for another file.
    Wanted,
    /// An append that needs it waits on `made`.
    UnderWay,
    /// Counts as a file.
    Made(Arc<Segment>),
    /// Not tried again ahead of time before `at`. An append does not wait for
    /// that.
    Failed { at: Instant, delay: Duration },
}

impl Next {
    /// Leaves [`Next::Wanted`], for the one after it.
    fn take(&mut self) -> Option<Arc<Segment>> {
        match std::mem::replace(self, Next::Wanted) {
            Next::Made(segment) => Some(segment),
            other => {
                *self = other;
                None
            }
        }
    }
}

/// Ends [`Next::UnderWay`] when dropped, also by a panic, and wakes who waits
/// for that.
struct UnderWay<'a> {
    making: &'a Mutex<Next>,
    made: &'a Condvar,
    then: Next,
}

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        *self.making.lock() = std::mem::take(&mut self.then);
        self.made.notify_all();
    }
}

#[derive(Default)]
struct Open {
    /// Gives the next batches.
    segment: Option<Arc<Segment>>,
    /// Takes the next records.
    batch: Option<Batch>,
}

impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize> Records<GROUP, GROUPS, CHUNKS> {
    fn new(
        options: Options,
        may_grow: MayGrow,
        make: MakeSegment,
        unlink: UnlinkSegment,
    ) -> io::Result<(Self, Receiver<Event>)> {
        let header = SegmentHeader {
            region: options.align.max(SEGMENT_HEADER_LEN as u32),
            align: options.align,
            number: 0,
            tier_id: [0; 16],
        };
        let max_payload = header
            .max_payload(options.segment_len)
            .ok_or(io::ErrorKind::InvalidInput)?;
        // Never more files than have an index, or one would be made for none.
        let most_files = u64::from(Place::MAX_SEGMENT) + 1;
        let most_bytes = most_files * u64::from(options.segment_len);
        let (sender, events) = channel();
        let records = Records {
            table: ExtentTable::new(),
            segments: Segments::with_spares(options.spare_files),
            open: Mutex::default(),
            making: Mutex::default(),
            made: Condvar::new(),
            removing: Mutex::default(),
            segment_len: options.segment_len,
            batch_len: options.batch_len,
            max_payload,
            room: Arc::new(Room::new(options.most_disk_bytes.min(most_bytes))),
            sync_stop: Arc::default(),
            may_grow,
            make,
            reuse: Box::new(|_, _| Err(io::Error::from(io::ErrorKind::Unsupported).into())),
            unlink,
            remove_dir: Box::new(|_| Ok(())),
            free_bytes: Box::new(|| Ok(u64::MAX)),
            turn: Mutex::new(false),
            turn_over: Condvar::new(),
            publishing: Mutex::default(),
            published: Mutex::default(),
            doomed: Mutex::default(),
            found: RwLock::new(None),
            events: sender,
            remover: OnceLock::new(),
            stopped: AtomicBool::new(false),
        };
        Ok((records, events))
    }

    fn append(&self, record: &Record<'_>) -> io::Result<ExtentId> {
        debug_assert!(self.found.read().is_none(), "an append before bound()");
        let appended = self.try_append(record);
        // An id that it gave back unused may have left chunks to return.
        if self.table.take_may_shrink() {
            self.wake_remover();
        }
        appended
    }

    /// What it takes, in this order, so that an error leaves nothing behind:
    /// room in a segment, an id, the bytes in the batch with the count of the
    /// record, and the location in the id's slot. A batch that others have
    /// used up meanwhile makes it begin again.
    ///
    /// Whoever finds the batch full writes it, so no more batches wait to be
    /// written than there are appends under way. When that write fails the
    /// append goes on in another segment: the records it is about were given
    /// their ids, and are never synced.
    ///
    /// After a failed sync, one append is the retry, in a new segment. It seals
    /// the one in use even when there is no room for another: no append would
    /// use that before a retry has succeeded.
    fn try_append(&self, record: &Record<'_>) -> io::Result<ExtentId> {
        let len = u32::try_from(record.payload.len())
            .ok()
            .filter(|&len| len <= self.max_payload)
            .and_then(record_len)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let mut retry = None;
        loop {
            if retry.is_none() {
                retry = SyncStop::admit(&self.sync_stop)?;
                if retry.is_some() {
                    self.use_segment(None);
                }
            }
            self.make_room(len, &mut retry)?;
            let id = self.table.take(&self.may_grow)?;
            let place = {
                let _order = Order::enter(Level::Open);
                let mut open = self.open.lock();
                let Some(batch) = &mut open.batch else {
                    continue;
                };
                let offset = batch.put(id.id(), record)?;
                offset.map(|offset| batch.segment().place(offset))
            };
            if let Some(place) = place {
                let id = id.place(place);
                if let Some(retry) = retry {
                    self.sync_retry(id, retry);
                }
                return Ok(id);
            }
        }
    }

    /// Has the record synced without anyone asking: who appended it may release
    /// it instead.
    fn sync_retry(&self, extent: ExtentId, retry: Retry) {
        let Some((segment, offset)) = self.hold(extent) else {
            return;
        };
        let mut records = LastRecords::default();
        records.add(segment, offset);
        let waiter = Waiter::Retry(retry);
        self.tell(Event::Awaited(Awaited { records, waiter }));
    }

    /// Leaves a batch open that has room for `len` bytes. Ends `retry` when
    /// `maxdisk` is why there is none, and no file was tried.
    fn make_room(&self, len: u32, retry: &mut Option<Retry>) -> io::Result<()> {
        if self.open_batch(len)? {
            return Ok(());
        }
        let mut next = self.making.lock();
        let mut again = false;
        while !self.open_batch(len)? {
            if matches!(*next, Next::UnderWay) {
                next = wait_until(&self.made, next, None);
                continue;
            }
            if let Some(segment) = next.take() {
                self.use_segment(Some(segment));
                continue;
            }
            let Some(place) = self.take_place_or_remove() else {
                if !again && let Some(retry) = retry.take() {
                    retry.no_room();
                }
                return Err(io::ErrorKind::StorageFull.into());
            };
            // The segment in use stays so until there is another: it may have
            // room for shorter records.
            match self.make_segment(place) {
                Ok(segment) => {
                    *next = Next::Wanted;
                    self.use_segment(Some(segment));
                }
                // The device is full, maybe of files that are empty.
                Err(e) if e.kind() == io::ErrorKind::StorageFull && !again => {
                    again = true;
                    self.remove_unused();
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Makes the next segment, if one is wanted and there is room for it.
    /// Unlike an append, it removes nothing to make room. Gives the time left
    /// until the next try.
    ///
    /// The delay grows, since each try uses up a number. There is no try while a
    /// file is left that could not be removed, or they could fill the disk. That
    /// file takes the room of a segment: at the bound an append can be refused
    /// for it.
    fn make_ahead(&self) -> Option<Duration> {
        const SHORTEST: Duration = Duration::from_millis(100);
        const LONGEST: Duration = Duration::from_secs(60);
        let (place, delay) = {
            let mut next = self.making.lock();
            let delay = match *next {
                Next::Wanted => SHORTEST,
                Next::Failed { at, delay } => {
                    let left = at.saturating_duration_since(Instant::now());
                    if !left.is_zero() {
                        return Some(left);
                    }
                    (delay * 2).min(LONGEST)
                }
                _ => return None,
            };
            if self.stopped.load(Relaxed) || self.segments.has_leftovers() {
                return None;
            }
            let place = self.take_place()?;
            *next = Next::UnderWay;
            (place, delay)
        };
        let mut under_way = UnderWay {
            making: &self.making,
            made: &self.made,
            then: Next::None,
        };
        match self.make_segment(place) {
            Ok(segment) => {
                under_way.then = Next::Made(segment);
                None
            }
            Err(e) => {
                crate::log_throttled!(60, WARN, "tier: no segment made ahead of time: {e}");
                let at = Instant::now() + delay;
                under_way.then = Next::Failed { at, delay };
                Some(delay)
            }
        }
    }

    /// The room goes to the segment, or to the file that is left of it. With
    /// neither it is given back.
    fn make_segment(&self, place: NextFile) -> io::Result<Arc<Segment>> {
        let charge = match place {
            NextFile::Room(charge) => charge,
            NextFile::Spare(spare) => return self.make_segment_in(spare),
        };
        match (self.make)() {
            Ok((header, file)) => self.segments.add(header, file, charge),
            Err(NotMade { cause, leftover }) => {
                if let Some(header) = leftover {
                    self.segments.add_leftover(header, charge);
                    self.wake_remover();
                }
                Err(cause)
            }
        }
    }

    fn make_segment_in(&self, spare: Spare) -> io::Result<Arc<Segment>> {
        match (self.reuse)(spare.number, &spare.file) {
            Ok(header) => self.segments.add_reused(header, spare),
            Err(NotMade { cause, leftover }) => {
                let Spare {
                    number,
                    file,
                    charge,
                } = spare;
                drop(file);
                if let Some(header) = leftover {
                    // It has the one name or the other.
                    let charge = Arc::new(charge);
                    self.segments.leave(number, charge.clone());
                    self.segments.leave(header.number, charge);
                    self.wake_remover();
                }
                Err(cause)
            }
        }
    }

    /// What the next segment is made in, if there is anything: one that was used
    /// before, and takes no more room.
    fn take_place(&self) -> Option<NextFile> {
        let spare = self.segments.take_spare().map(NextFile::Spare);
        spare.or_else(|| self.take_room().map(NextFile::Room))
    }

    /// Whether there is a batch with room, opened now if the segment has it.
    fn open_batch(&self, len: u32) -> io::Result<bool> {
        let mut full = None;
        let opened = {
            let _order = Order::enter(Level::Open);
            let mut open = self.open.lock();
            if open.batch.as_ref().is_some_and(|batch| batch.has_room(len)) {
                return Ok(true);
            }
            if let Some(mut batch) = open.batch.take() {
                batch.close();
                full = Some(batch);
            }
            let next = match &open.segment {
                Some(segment) => Batch::new(segment, len, self.batch_len.max(len)),
                None => Ok(None),
            };
            next.map(|batch| {
                open.batch = batch;
                open.batch.is_some()
            })
        };
        self.write_full(full);
        opened
    }

    /// Seals the segment in use, and goes on in `next`.
    fn use_segment(&self, next: Option<Arc<Segment>>) {
        let last = {
            let _order = Order::enter(Level::Open);
            let mut open = self.open.lock();
            if let Some(segment) = &open.segment {
                segment.seal();
            }
            open.segment = next;
            open.batch.take().map(|mut batch| {
                batch.close();
                batch
            })
        };
        self.write_full(last);
        // Its records may all be gone already.
        self.wake_remover();
    }

    /// Writes a batch that no append adds to any more, and says so to who may
    /// wait for its records.
    fn write_full(&self, batch: Option<Batch>) {
        if let Some(batch) = batch {
            write(batch);
            self.tell(Event::Written);
        }
    }

    /// The room of another segment's file, if there is any.
    fn take_room(&self) -> Option<Charge> {
        let room = Charge::take(&self.room, self.segment_len);
        room.or_else(|| self.take_room_of_a_load())
    }

    /// During a start or the load of a full sync the files may take more than
    /// their bound, as long as the filesystem has room for what they may grow to
    /// and for the reserve after that: a segment and a manifest.
    fn take_room_of_a_load(&self) -> Option<Charge> {
        if !self.room.is_loading() {
            return None;
        }
        let segment = u64::from(self.segment_len);
        // By their number, with the one this is for: those of a start before may be
        // shorter.
        let files = self.room.files().saturating_add(1);
        let reserve = segment.saturating_add(Manifest::longest(files));
        let needed = segment + self.room.to_grow() + reserve;
        let free = (self.free_bytes)().unwrap_or_else(|e| {
            crate::log_throttled!(
                60,
                WARN,
                "tier: its filesystem's free space is not known: {e}"
            );
            0
        });
        if free >= needed {
            crate::log_throttled!(
                60,
                WARN,
                "tier: the dataset being loaded takes more than the tier's bound on disk"
            );
            return Some(Charge::always(&self.room, self.segment_len));
        }
        crate::log_throttled!(
            60,
            WARN,
            "tier: no room on disk for the dataset being loaded: {needed} bytes are needed, and \
             the filesystem has {free}"
        );
        None
    }

    /// The same, after what is empty went if need be.
    fn take_place_or_remove(&self) -> Option<NextFile> {
        self.take_place().or_else(|| {
            self.remove_unused();
            self.take_place()
        })
    }

    /// Removes what is empty, also the segment in use.
    fn remove_unused(&self) {
        let in_use = {
            let _order = Order::enter(Level::Open);
            self.open.lock().segment.clone()
        };
        if in_use.is_some_and(|segment| !segment.has_records()) {
            self.use_segment(None);
        }
        self.remove_empty();
    }

    /// The record's segment, held, and its offset there. `None` when the id
    /// names no record.
    fn hold(&self, extent: ExtentId) -> Option<(Arc<Segment>, u32)> {
        let held = self.table.locate(extent, |place| self.hold_at(place));
        held.flatten()
    }

    /// The same for the capture that has the turn, whose ids may be released.
    fn hold_captured(&self, extent: ExtentId) -> Option<(Arc<Segment>, u32)> {
        let held = self.table.locate_captured(extent, |p| self.hold_at(p));
        held.flatten()
    }

    fn hold_at(&self, place: Place) -> Option<(Arc<Segment>, u32)> {
        Some((self.segments.get(place)?, place.offset()))
    }

    fn pin(&self, extent: ExtentId, expect: Expect) -> Pinned {
        let at = self.hold(extent);
        debug_assert!(at.is_some(), "an entry names a record that was released");
        Pinned { at, expect }
    }

    /// Frees what was released while a capture had the turn.
    fn sweep(&self) {
        let mut emptied = false;
        self.table.sweep(|place| {
            if let Some(segment) = self.segments.get(place) {
                emptied |= segment.remove_marked();
            }
        });
        if self.table.take_may_shrink() || emptied {
            self.wake_remover();
        }
    }

    /// Removes these directories, now or as soon as it can be done.
    fn doom(&self, dirs: impl IntoIterator<Item = LinkedDir>) {
        self.doomed.lock().extend(dirs);
        self.remove_empty();
        // There may be room for the next segment.
        self.wake_remover();
    }

    /// Never waits: what is not known yet, the thread that syncs answers.
    fn durable(&self, extents: &[ExtentId]) -> Completion<()> {
        let mut records = LastRecords::default();
        for &extent in extents {
            let Some((segment, offset)) = self.hold(extent) else {
                debug_assert!(false, "a sync awaited for a record released");
                return Completion::ready(Err(invalid("a sync awaited for a record released")));
            };
            records.add(segment, offset);
        }
        if let Some(answer) = records.answer() {
            return Completion::ready(answer);
        }
        let (completer, completion) = completion();
        let waiter = Waiter::Caller(completer);
        self.tell(Event::Awaited(Awaited { records, waiter }));
        completion
    }

    /// With that thread gone the event is dropped, and with it a completer,
    /// which gives an error, or a retry, which fails.
    fn tell(&self, event: Event) {
        let _ = self.events.send(event);
    }

    /// Whatever came during one sync shares the next. Everything it can wait
    /// for sends an event.
    fn sync_until_stopped(&self, events: &Receiver<Event>) {
        let mut awaited = Vec::new();
        while let Ok(first) = events.recv() {
            let mut stopped = false;
            let mut next = Some(first);
            while let Some(event) = next {
                match event {
                    Event::Awaited(more) => awaited.push(more),
                    Event::Written => {}
                    Event::Stop => stopped = true,
                }
                next = events.try_recv().ok();
            }
            self.sync_awaited(&mut awaited);
            if stopped {
                return;
            }
        }
    }

    /// Syncs what it can of what is awaited, and answers who waited for that.
    /// The others, which it leaves, wait for a batch that an append writes.
    fn sync_awaited(&self, awaited: &mut Vec<Awaited>) {
        let open = {
            let _order = Order::enter(Level::Open);
            let mut open = self.open.lock();
            let batch = open.batch.take_if(|batch| {
                let mut awaited = awaited.iter();
                awaited.any(|awaited| awaited.records.any_in(batch))
            });
            batch.map(|mut batch| {
                batch.close();
                batch
            })
        };
        if let Some(batch) = open {
            write(batch);
        }
        for (segment, offset) in awaited.iter().flat_map(|awaited| &awaited.records.0) {
            if segment.awaits_sync(*offset)
                && let Err(e) = segment.sync(|| self.sync_stop.sync_failed())
            {
                let number = segment.header().number;
                crate::log_throttled!(60, WARN, "tier: a sync of segment {number} failed: {e}");
            }
        }
        for Awaited { records, waiter } in std::mem::take(awaited) {
            let Some(answer) = records.answer() else {
                awaited.push(Awaited { records, waiter });
                continue;
            };
            // Before whoever waits releases the records: then nobody holds the
            // segments any more.
            drop(records);
            match waiter {
                Waiter::Caller(completer) => completer.complete(answer),
                Waiter::Retry(retry) if answer.is_ok() => retry.synced(),
                Waiter::Retry(retry) => drop(retry),
            }
        }
    }

    #[cfg(test)]
    fn read_now(&self, pinned: Pinned) -> io::Result<Buf> {
        read(&pinned)
    }

    fn release(&self, extent: ExtentId, len: u32) {
        let released = self.table.release_or_mark(extent, |place| {
            if let Some(segment) = self.segments.get(place) {
                segment.mark_record(len);
            }
        });
        let may_shrink = self.table.take_may_shrink();
        let place = match released {
            Some(Released::Free(place)) => Some(place),
            // The sweep does the rest.
            Some(Released::Marked) if !may_shrink => return,
            Some(Released::Marked) => return self.wake_remover(),
            None => None,
        };
        // Its segment has the record counted until `remove_record`.
        let Some(segment) = place.and_then(|place| self.segments.get(place)) else {
            if may_shrink {
                self.wake_remover();
            }
            debug_assert!(false, "a record was released twice");
            crate::log_throttled!(60, WARN, "tier: a record was released twice");
            return;
        };
        let emptied = segment.remove_record(len);
        drop(segment);
        if may_shrink || emptied {
            self.wake_remover();
        }
    }

    fn stats(&self) -> TierStats {
        let totals = self.segments.totals();
        let (snapshots, snapshot_bytes) = {
            let published = self.published.lock();
            let files = published.iter().flat_map(|snapshot| &snapshot.segments);
            let each: HashMap<_, _> = files
                .map(|file| (Arc::as_ptr(file), u64::from(file.length())))
                .collect();
            (published.len() as u64, each.values().sum())
        };
        TierStats {
            records: totals.records,
            live_bytes: totals.live_bytes,
            disk_bytes: self.room.lengths(),
            table_bytes: self.table.bytes() as u64,
            snapshots,
            snapshot_bytes,
            demotion_stopped: self.sync_stop.is_stopped(),
            ..TierStats::default()
        }
    }

    /// Allocates nothing and waits for nothing: a release calls it.
    fn wake_remover(&self) {
        if let Some(remover) = self.remover.get() {
            remover.unpark();
        }
    }

    /// Removes the files of segments that are empty, and of those that were
    /// not made, and the directories of captures and snapshots that are over.
    /// `false` when one stays, since somebody holds it or since it cannot be
    /// removed.
    fn remove_empty(&self) -> bool {
        let _one = self.removing.lock();
        let dirs = self.remove_doomed();
        let segments = self.segments.remove_empty(&self.unlink);
        let segments = segments.unwrap_or_else(|e| {
            crate::log_throttled!(60, WARN, "tier: a segment's file cannot be removed: {e}");
            false
        });
        dirs && segments
    }

    fn remove_doomed(&self) -> bool {
        let doomed = std::mem::take(&mut *self.doomed.lock());
        let mut stay = Vec::new();
        for dir in doomed {
            if let Err(e) = (self.remove_dir)(dir.number) {
                crate::log_throttled!(
                    60,
                    WARN,
                    "tier: the directory of a capture or a snapshot cannot be removed: {e}"
                );
                stay.push(dir);
            }
        }
        let all = stay.is_empty();
        self.doomed.lock().extend(stay);
        all
    }

    /// Also returns the free chunks of the table, which waits for no disk and so
    /// goes first, and makes the next segment ahead of time. It tries that again
    /// once files went, since there may be room then. A wake that comes meanwhile
    /// ends the next wait at once, so nothing else in here may park the thread, as
    /// a channel would.
    ///
    /// Whoever lets go of an empty segment last does not say so. While one
    /// stays, this looks again after a delay that grows from `shortest`.
    fn remove_until_stopped(&self, shortest: Duration) {
        const LONGEST: Duration = Duration::from_secs(5);
        let mut delay = shortest;
        while !self.stopped.load(Relaxed) {
            self.table.shrink();
            self.make_ahead();
            let removed = self.remove_empty();
            let retry = self.make_ahead();
            let look = (!removed).then_some(delay);
            match look.into_iter().chain(retry).min() {
                Some(wait) => park_timeout(wait),
                None => park(),
            }
            delay = match removed {
                true => shortest,
                false => (delay * 2).min(LONGEST),
            };
        }
    }
}

/// The turn of a capture. Dropped, it frees what was released meanwhile, and is
/// another's then.
struct Turn<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize>(
    Arc<Records<GROUP, GROUPS, CHUNKS>>,
);

impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize> Turn<GROUP, GROUPS, CHUNKS> {
    /// Waits for the turn, or gives `None` when it would have to. From here on,
    /// releases mark their slots.
    fn take(records: &Arc<Records<GROUP, GROUPS, CHUNKS>>, wait: bool) -> Option<Self> {
        let mut taken = records.turn.lock();
        while *taken {
            if !wait {
                return None;
            }
            taken = wait_until(&records.turn_over, taken, None);
        }
        *taken = true;
        records.table.start_marking();
        Some(Turn(records.clone()))
    }
}

impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize> Drop
    for Turn<GROUP, GROUPS, CHUNKS>
{
    fn drop(&mut self) {
        self.0.sweep();
        *self.0.turn.lock() = false;
        self.0.turn_over.notify_one();
    }
}

/// The batch's segment keeps the error, for whoever asks whether its records
/// are synced.
fn write(batch: Batch) {
    let number = batch.segment().header().number;
    if let Err(e) = batch.write() {
        crate::log_throttled!(60, WARN, "tier: a write to segment {number} failed: {e}");
    }
}

fn read(pinned: &Pinned) -> io::Result<Buf> {
    let Some((segment, offset)) = &pinned.at else {
        return Err(invalid("an entry names a record that was released"));
    };
    let record = segment.read(*offset, pinned.expect.len)?;
    decode_record(&record, segment.header().number, &pinned.expect)?;
    Ok(Buf::new(Payload(record)))
}

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;
    use crate::tier::identity::tests::{failing, failing_both, with_failing, with_panic};
    use crate::tier::memory::MemoryStore;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};
    use std::collections::BTreeMap;
    use std::io::ErrorKind::{InvalidData, InvalidInput, OutOfMemory, StorageFull, WouldBlock};
    use std::os::unix::fs::FileExt;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicU64, AtomicUsize};
    use std::task::{Context, Poll, Waker};

    /// 15 blocks of 64 bytes to a segment after its header, 4 to a batch.
    const SMALL: Options = Options {
        segment_len: 1024,
        batch_len: 256,
        align: 64,
        most_disk_bytes: 1 << 20,
        spare_files: 0,
        reads: ReadLimits {
            threads: 8,
            admitted: 8,
            bytes: 32 << 10,
            waiting: 1000,
        },
    };
    const MAX: u32 = 1024 - 64 - 32;
    /// What a store gives `remove_until_stopped`.
    const SHORTEST: Duration = Duration::from_millis(10);

    fn at_most(segments: u64) -> Options {
        Options {
            most_disk_bytes: segments * 1024 + 1023,
            ..SMALL
        }
    }

    fn now() -> Instant {
        Instant::now()
    }

    fn payload(key: u64, len: u32) -> Vec<u8> {
        let mut rng = StdRng::seed_from_u64(key);
        (0..len).map(|_| rng.r#gen()).collect()
    }

    fn record(key: u64, payload: &[u8]) -> Record<'_> {
        Record {
            key_hash: key,
            db: key as u16 % 3,
            kind: 1,
            payload,
        }
    }

    fn expect(key: u64, len: u32) -> Expect {
        Expect {
            key_hash: key,
            db: key as u16 % 3,
            len,
        }
    }

    fn kind<T>(result: io::Result<T>) -> io::ErrorKind {
        result.err().expect("an error").kind()
    }

    /// Few ids: 63 of them.
    type Few = Records<4, 2, 8>;

    /// Records in files of no directory. Nothing is synced or removed but by
    /// the test.
    struct Fake {
        records: Few,
        files: std::sync::Arc<parking_lot::Mutex<BTreeMap<u64, File>>>,
        events: Receiver<Event>,
        awaited: std::cell::RefCell<Vec<Awaited>>,
    }

    impl Fake {
        fn new(options: Options) -> Self {
            Fake::with(options, |_, file| file)
        }

        /// `change` gives the file to use for the segment with this number.
        fn with(
            options: Options,
            change: impl Fn(u64, File) -> File + Send + Sync + 'static,
        ) -> Self {
            let files = std::sync::Arc::new(parking_lot::Mutex::new(BTreeMap::new()));
            let (made, gone, used) = (files.clone(), files.clone(), files.clone());
            let next = std::sync::Arc::new(AtomicU64::new(0));
            let next_used = next.clone();
            let reuse = move |old: u64, file: &File| {
                let number = next_used.fetch_add(1, Relaxed);
                let mut files = used.lock();
                let kept = files.remove(&old).expect("it is there, and once");
                files.insert(number, kept);
                let header = SegmentHeader {
                    region: 64,
                    align: 64,
                    number,
                    tier_id: [7; 16],
                };
                file.write_all_at(&header.encode()?, 0)?;
                Ok(header)
            };
            let make = move || {
                let number = next.fetch_add(1, Relaxed);
                let file = tempfile::tempfile()?;
                file.set_len(64)?;
                made.lock().insert(number, file.try_clone()?);
                let header = SegmentHeader {
                    region: 64,
                    align: 64,
                    number,
                    tier_id: [7; 16],
                };
                Ok((header, change(number, file)))
            };
            let unlink = move |number| {
                gone.lock().remove(&number).expect("it is unlinked once");
                Ok(())
            };
            let records = Records::new(
                options,
                Box::new(|_| true),
                Box::new(make),
                Box::new(unlink),
            );
            let (mut records, events) = records.unwrap();
            records.reuse = Box::new(reuse);
            Fake {
                records,
                files,
                events,
                awaited: Default::default(),
            }
        }

        /// Has `check` run before each segment is made, with how many there
        /// were before. Gives that count.
        fn check_making(
            &mut self,
            check: impl Fn(u64) -> Result<(), NotMade> + Send + Sync + 'static,
        ) -> std::sync::Arc<AtomicU64> {
            let asked = std::sync::Arc::new(AtomicU64::new(0));
            let count = asked.clone();
            let make = std::mem::replace(&mut self.records.make, Box::new(none));
            self.records.make = Box::new(move || {
                check(count.fetch_add(1, Relaxed))?;
                make()
            });
            asked
        }

        fn append(&self, key: u64, len: u32) -> io::Result<ExtentId> {
            self.records.append(&record(key, &payload(key, len)))
        }

        fn pin(&self, id: ExtentId, key: u64, len: u32) -> Pinned {
            self.records.pin(id, expect(key, len))
        }

        fn check(&self, id: ExtentId, key: u64, len: u32) {
            let read = self.records.read_now(self.pin(id, key, len)).unwrap();
            assert_eq!(*read, payload(key, len));
        }

        /// What the thread that syncs does with what it was told by now.
        fn sync(&self) {
            let mut awaited = self.awaited.borrow_mut();
            while let Ok(event) = self.events.try_recv() {
                if let Event::Awaited(more) = event {
                    awaited.push(more);
                }
            }
            self.records.sync_awaited(&mut awaited);
        }

        /// Its answer after that, if there is one.
        fn durable(&self, ids: &[ExtentId]) -> Option<io::Result<()>> {
            let mut completion = self.records.durable(ids);
            self.sync();
            answer(&mut completion)
        }

        fn segment(&self, id: ExtentId) -> (Arc<Segment>, u32) {
            self.records.hold(id).unwrap()
        }

        fn is_stopped(&self) -> bool {
            self.records.stats().demotion_stopped
        }

        fn numbers(&self) -> Vec<u64> {
            self.files.lock().keys().copied().collect()
        }

        /// The bytes of the files, as the system has them.
        fn file_bytes(&self) -> u64 {
            let files = self.files.lock();
            files.values().map(|f| f.metadata().unwrap().len()).sum()
        }

        /// The batch that takes records, for the test to write.
        fn take_batch(&self) -> Batch {
            let mut batch = self.records.open.lock().batch.take().unwrap();
            batch.close();
            batch
        }

        /// Checks that nothing is left but what is on the way to being empty.
        fn check_empty(&self) {
            self.records.use_segment(None);
            assert!(self.records.remove_empty());
            assert!(self.numbers().is_empty());
            assert_eq!(self.records.room.taken(), 0);
            self.records.table.shrink();
            let part = Few::new(
                SMALL,
                Box::new(|_| true),
                Box::new(none),
                Box::new(|_| Ok(())),
            );
            let (part, _) = part.unwrap();
            drop(part.table.take(|_| true).unwrap());
            let expected = TierStats {
                table_bytes: part.table.bytes() as u64,
                ..TierStats::default()
            };
            assert_eq!(self.records.stats(), expected);
        }
    }

    /// How many files there are, none of them being made, after checking that
    /// each has its room and that nothing else has any.
    fn files_with_room(records: &Few) -> usize {
        let files = records.segments.files();
        let taken = files as u64 * u64::from(records.segment_len);
        assert_eq!(records.room.taken(), taken);
        files
    }

    /// Has the next try be `left` from now. Gives when it was to be.
    fn set_delay(records: &Few, left: Duration) -> Option<Instant> {
        match &mut *records.making.lock() {
            Next::Failed { at, .. } => Some(std::mem::replace(at, now() + left)),
            _ => None,
        }
    }

    /// Ends `remove_until_stopped`, also when a check fails.
    struct Stop<'a>(&'a Few);

    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.stopped.store(true, Relaxed);
            self.0.wake_remover();
        }
    }

    /// Ends a thread that runs until this is set, also when a check fails.
    struct Done<'a>(&'a AtomicBool);

    impl Drop for Done<'_> {
        fn drop(&mut self) {
            self.0.store(true, Relaxed);
        }
    }

    fn none() -> Result<(SegmentHeader, File), NotMade> {
        Err(io::Error::other("no segment").into())
    }

    /// Without waiting for it.
    fn answer<T>(completion: &mut Completion<T>) -> Option<io::Result<T>> {
        let mut context = Context::from_waker(Waker::noop());
        match Pin::new(completion).poll(&mut context) {
            Poll::Ready(answer) => Some(answer),
            Poll::Pending => None,
        }
    }

    /// Of the segments in a tier's directory.
    fn file_names(path: &std::path::Path) -> Vec<String> {
        let names = std::fs::read_dir(path).unwrap();
        let mut names: Vec<String> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "identity")
            .collect();
        names.sort();
        names
    }

    struct Tier {
        path: tempfile::TempDir,
        store: DiskStore,
    }

    impl Tier {
        fn new(options: Options) -> Self {
            let path = tempfile::tempdir().unwrap();
            let dir = TierDir::create(path.path()).unwrap();
            let store = DiskStore::new(dir, options, |_| true).unwrap();
            Tier { path, store }
        }

        /// `run` is given what the thread `kividb-tier` is to run.
        fn with_remover(options: Options, run: fn(Run)) -> Self {
            let path = tempfile::tempdir().unwrap();
            let dir = TierDir::create(path.path()).unwrap();
            let start = |name: &str, given: Run| match name {
                "kividb-tier" => spawn(name, Box::new(move || run(given))),
                _ => spawn(name, given),
            };
            let store = DiskStore::start(dir, options, |_| true, start).unwrap();
            Tier { path, store }
        }

        /// Reads nothing until the sender is dropped.
        fn stuck(options: Options) -> (Self, Sender<()>) {
            let path = tempfile::tempdir().unwrap();
            let dir = TierDir::create(path.path()).unwrap();
            let (stuck, end) = channel();
            let end = Arc::new(Mutex::new(end));
            let start = |name: &str, run: Run| {
                if name != "kividb-tier-read" {
                    return spawn(name, run);
                }
                let end = end.clone();
                let run = move || {
                    let _ = end.lock().recv();
                    run();
                };
                spawn(name, Box::new(run))
            };
            let store = DiskStore::start(dir, options, |_| true, start).unwrap();
            (Tier { path, store }, stuck)
        }

        fn append(&self, key: u64, len: u32) -> io::Result<ExtentId> {
            self.store.append(record(key, &payload(key, len)))
        }

        fn read(&self, id: ExtentId, key: u64, len: u32) -> io::Result<Vec<u8>> {
            let pinned = self.store.pin(id, expect(key, len));
            self.store.read_now(pinned, now()).map(|buf| buf.to_vec())
        }

        /// Waits while one is under way. The guard keeps the state as it is.
        fn next(&self) -> crate::tier::sync::MutexGuard<'_, Next> {
            let records = &self.store.records;
            let mut next = records.making.lock();
            while matches!(*next, Next::UnderWay) {
                next = wait_until(&records.made, next, None);
            }
            next
        }

        fn wait_for_next(&self) {
            let until = now() + Duration::from_secs(20);
            while !matches!(*self.next(), Next::Made(_) | Next::Failed { .. }) {
                assert!(now() < until);
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        /// Without the one that is made ahead of time.
        fn files(&self) -> Vec<String> {
            let next = self.next();
            let ahead = match &*next {
                Next::Made(segment) => format!("seg-{}.dat", segment.header().number),
                _ => String::new(),
            };
            let mut names = file_names(self.path.path());
            names.retain(|name| *name != ahead);
            names
        }

        /// Waits for the thread that removes them.
        fn wait_for_files(&self, expected: &[&str]) {
            let until = now() + Duration::from_secs(20);
            while self.files() != expected {
                assert!(now() < until, "{:?}", self.files());
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    #[test]
    fn a_record_reads_back_until_it_is_released() {
        let tier = Tier::new(SMALL);
        assert_eq!(tier.store.max_payload(), MAX);
        let lens = [0, 1, 32, 200, 224, 225, 500, MAX, 0, MAX - 1, 31];
        let mut kept = Vec::new();
        for (key, len) in (1..).zip(lens) {
            kept.push((tier.append(key, len).unwrap(), key, len));
            for &(id, key, len) in &kept {
                assert_eq!(tier.read(id, key, len).unwrap(), payload(key, len));
            }
            let stats = tier.store.stats();
            let live: u64 = kept.iter().map(|&(_, _, len)| u64::from(len)).sum();
            assert_eq!(stats.records, key);
            assert_eq!(stats.live_bytes, live);
            assert_eq!(stats.reads_in_flight, 0);
        }
        let files = tier.files();
        assert!(files.len() > 3);
        for (id, _, len) in kept {
            tier.store.release(id, len);
        }
        let stats = tier.store.stats();
        assert_eq!((stats.records, stats.live_bytes), (0, 0));
        tier.wait_for_files(&[files.last().unwrap()]);
    }

    /// Nobody says that a pin was dropped.
    #[test]
    fn a_file_goes_once_no_pin_keeps_it() {
        let tier = Tier::new(SMALL);
        let ids = [1, 2].map(|key| tier.append(key, 700).unwrap());
        let pinned = tier.store.pin(ids[0], expect(1, 700));
        tier.store.release(ids[0], 700);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(tier.files(), ["seg-0.dat", "seg-1.dat"]);
        let read = tier.store.read_now(pinned, now()).unwrap();
        assert_eq!(*read, payload(1, 700));
        tier.wait_for_files(&["seg-1.dat"]);
    }

    #[test]
    fn a_store_that_is_dropped_lets_go_of_its_directory() {
        let tier = Tier::new(SMALL);
        tier.append(1, 10).unwrap();
        let pinned = tier.store.pin(ExtentId(1), expect(1, 10));
        let Tier { path, store } = tier;
        drop(store);
        let refused = TierDir::open(path.path()).err().unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::Unsupported, "not in use");
        assert_eq!(
            *read(&pinned).unwrap_err().to_string(),
            *"a record is cut short"
        );
    }

    #[test]
    fn options_no_record_fits_are_refused() {
        let options = |segment_len, align| Options {
            segment_len,
            align,
            ..SMALL
        };
        for refused in [
            options(95, 1),
            options(127, 64),
            options(1024, 0),
            options(1024, 96),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let store = DiskStore::new(TierDir::create(dir.path()).unwrap(), refused, |_| true);
            assert_eq!(kind(store), InvalidInput, "{refused:?}");
        }
        let smallest = Fake::new(options(128, 64));
        smallest.check(smallest.append(1, 32).unwrap(), 1, 32);
        let most = Fake::new(Options {
            most_disk_bytes: u64::MAX,
            ..options(128, 64)
        });
        assert_eq!(most.records.room.most(), 0x7fff_ffff * 128);
    }

    /// The layout, up to where one batch and one segment end and the next
    /// begin.
    #[test]
    fn records_fill_batches_and_batches_segments() {
        let fake = Fake::new(SMALL);
        let range = || fake.records.open.lock().batch.as_ref().unwrap().range();
        let mut kept = Vec::new();
        // Of 64 bytes each: 4 to a batch, and 3 in the last of a segment.
        for (key, batch) in (0..).zip([64, 320, 576, 832, 64]) {
            for n in 0..if batch == 832 { 3 } else { 4 } {
                let key = key * 4 + n;
                kept.push((fake.append(key, 32).unwrap(), key));
                assert_eq!(range(), batch..(batch + 256).min(1024));
            }
        }
        assert_eq!(fake.numbers(), [0, 1]);
        let mut bytes = Vec::new();
        for file in fake.files.lock().values() {
            let mut file_bytes = vec![0; file.metadata().unwrap().len() as usize];
            file.read_exact_at(&mut file_bytes, 0).unwrap();
            bytes.push(file_bytes);
        }
        assert_eq!((bytes[0].len(), bytes[1].len()), (1024, 64));
        for (n, &(id, key)) in kept.iter().enumerate() {
            fake.check(id, key, 32);
            if let Some(found) = bytes[0].get(64 + n * 64..128 + n * 64) {
                let found = decode_record(found, 0, &expect(key, 32)).unwrap();
                assert_eq!(found, payload(key, 32));
            }
        }
        // One that is not a whole number of blocks: zeros follow it, and the
        // next batch begins at the block after.
        drop(fake.take_batch().write());
        fake.append(50, 33).unwrap();
        assert_eq!(range(), 320..576);
        fake.append(51, 225).unwrap();
        assert_eq!(range(), 448..768, "one that is longer than a batch");
        let mut found = [0; 128];
        fake.files.lock()[&1]
            .read_exact_at(&mut found, 320)
            .unwrap();
        decode_record(&found[..65], 1, &expect(50, 33)).unwrap();
        assert_eq!(found[65..], [0; 63]);
    }

    #[test]
    fn a_payload_too_long_is_refused_before_anything_is_taken() {
        let refuse = |_| panic!("asked to grow");
        let unlink = Box::new(|_| Ok(()));
        let records = Few::new(SMALL, Box::new(refuse), Box::new(|| panic!()), unlink);
        let (records, _events) = records.unwrap();
        for len in [MAX + 1, 10 * MAX] {
            let refused = records.append(&record(1, &payload(1, len)));
            assert_eq!(kind(refused), InvalidInput);
        }
        assert!(records.open.lock().segment.is_none());
    }

    #[test]
    fn a_full_disk_refuses_before_an_id_is_taken() {
        let fake = Fake::new(at_most(2));
        let [a, b] = [1, 2].map(|key| fake.append(key, 600).unwrap());
        let before = fake.records.stats();
        for _ in 0..3 {
            assert_eq!(kind(fake.append(3, 600)), StorageFull);
        }
        let stats = fake.records.stats();
        assert_eq!((stats.records, stats.table_bytes), (2, before.table_bytes));
        assert_eq!(
            fake.append(4, 100).unwrap(),
            ExtentId(3),
            "a shorter one fits"
        );
        fake.check(b, 2, 600);

        // Room comes with a segment that is empty, not with a record released.
        fake.records.release(b, 600);
        assert_eq!(kind(fake.append(3, 600)), StorageFull);
        fake.records.release(a, 600);
        let c = fake.append(3, 600).unwrap();
        assert_eq!(fake.numbers(), [1, 2]);
        fake.records.release(ExtentId(3), 100);
        // Also when that is the one in use.
        fake.records.release(c, 600);
        let d = fake.append(5, 800).unwrap();
        assert_eq!(fake.numbers(), [3]);

        // Not while a pin keeps it.
        let pinned = fake.pin(d, 5, 800);
        fake.records.release(d, 800);
        fake.append(6, 800).unwrap();
        assert_eq!(kind(fake.append(7, 800)), StorageFull);
        assert_eq!(*fake.records.read_now(pinned).unwrap(), payload(5, 800));
        fake.append(7, 800).unwrap();
        assert_eq!(fake.numbers(), [4, 5]);
    }

    /// Segments of one size: as many as the bound has room for whole ones, also
    /// where their last bytes are of no use.
    #[test]
    fn the_bound_is_a_number_of_whole_segments() {
        for (segment_len, whole) in [(1024, 0), (1024, 1), (1000, 2), (1024, 5)] {
            let len = u64::from(segment_len);
            for most in [whole * len, whole * len + 1, whole * len + len - 1] {
                for ahead in [false, true] {
                    let fake = Fake::new(Options {
                        segment_len,
                        most_disk_bytes: most,
                        ..SMALL
                    });
                    let mut appended = 0;
                    while fake.append(appended, 700).is_ok() {
                        appended += 1;
                        if ahead {
                            fake.records.make_ahead();
                        }
                    }
                    assert_eq!(appended, whole, "{segment_len}, {most}, {ahead}");
                    assert_eq!(files_with_room(&fake.records) as u64, whole);
                }
            }
        }
    }

    #[test]
    fn an_append_that_fails_has_the_chunks_returned_that_its_id_kept() {
        let mut fake = Fake::new(at_most(1));
        let mut ids: Vec<_> = (1..=23).map(|key| fake.append(key, 0).unwrap()).collect();
        let three = fake.records.stats().table_bytes;
        let (asks, asked) = channel();
        let (go, goes) = channel();
        let goes = Mutex::new(goes);
        fake.records.may_grow = Box::new(move |_| {
            asks.send(()).unwrap();
            goes.lock().recv().is_ok()
        });
        // Tells of each wake. Not the scope's own thread, which others wake too.
        let (wakes, woken) = channel();
        let remover = std::thread::spawn(move || {
            loop {
                std::thread::park();
                if wakes.send(()).is_err() {
                    return;
                }
            }
        });
        let records = &fake.records;
        records.remover.set(remover.thread().clone()).unwrap();
        let wait = Duration::from_secs(20);
        std::thread::scope(|scope| {
            // Dropped should this panic, or the append would wait for good.
            let go = go;
            let append = scope.spawn(|| kind(records.append(&record(99, b""))));
            asked.recv_timeout(wait).unwrap();
            records.use_segment(None);
            woken.recv_timeout(wait).expect("a sealed segment wakes it");
            // It takes one of these ids, finds no batch, and then no room for one.
            for id in ids.drain(7..) {
                records.release(id, 0);
            }
            woken.recv_timeout(wait).expect("the releases wake it");
            go.send(()).unwrap();
            assert_eq!(append.join().unwrap(), StorageFull);
            woken.recv_timeout(wait).expect("the append wakes it");
        });
        drop(woken);
        records.wake_remover();
        remover.join().unwrap();
        records.table.shrink();
        assert!(records.stats().table_bytes < three);
        for (id, key) in ids.into_iter().zip(1..) {
            fake.check(id, key, 0);
            fake.records.release(id, 0);
        }
        fake.check_empty();
    }

    #[test]
    fn a_release_that_finds_no_segment_wakes_the_remover_too() {
        let fake = Fake::new(SMALL);
        let records = &fake.records;
        let place = Place::new(9, 0).unwrap();
        let take = |_| records.table.take(|_| true).unwrap().place(place);
        let mut ids: Vec<_> = (1..=15).map(take).collect();
        let last = ids.pop().unwrap();
        for id in ids {
            records.table.release(id).unwrap();
        }
        let (wakes, woken) = channel();
        let remover = std::thread::spawn(move || {
            std::thread::park();
            let _ = wakes.send(());
        });
        records.remover.set(remover.thread().clone()).unwrap();
        let release = std::panic::AssertUnwindSafe(|| records.release(last, 0));
        let released = std::panic::catch_unwind(release);
        assert_eq!(released.is_err(), cfg!(debug_assertions));
        assert!(!records.table.take_may_shrink(), "the flag was left set");
        let woken = woken.recv_timeout(Duration::from_secs(20));
        woken.expect("the release wakes it");
    }

    /// With nothing that wakes the thread again, whatever it was at: it would
    /// look again by itself only long after the test has given up.
    #[test]
    fn free_chunks_are_returned_behind_the_release() {
        const RETRY: Duration = Duration::from_secs(3600);
        for at in ["rest", "a wait for a pin", "the removal of a file"] {
            let mut fake = Fake::new(SMALL);
            let (removes, removing) = channel();
            let file = Arc::new(Mutex::new(()));
            let unlinks = file.clone();
            fake.records.unlink = Box::new(move |_| {
                removes.send(()).unwrap();
                drop(unlinks.lock());
                Ok(())
            });
            let alone = [1, 2].map(|key| {
                let id = fake.append(key, 700).unwrap();
                fake.records.use_segment(None);
                id
            });
            let one = fake.records.stats().table_bytes;
            // Of one segment, which stays in use.
            let ids: Vec<_> = (3..=23).map(|key| fake.append(key, 0).unwrap()).collect();
            assert!(fake.records.stats().table_bytes > one);
            // The other file is still removed, which tells where the thread is.
            let _pin = (at == "a wait for a pin").then(|| fake.pin(alone[0], 1, 700));

            let records = &fake.records;
            // They wake nobody yet: that wake could stand in for the one below.
            for id in alone {
                records.release(id, 700);
            }
            std::thread::scope(|scope| {
                let mut held = Some(file.lock());
                let remover = scope.spawn(|| records.remove_until_stopped(RETRY));
                records.remover.set(remover.thread().clone()).unwrap();
                let _stop = Stop(records);
                // Past its look at the table.
                removing.recv_timeout(Duration::from_secs(20)).unwrap();
                if at != "the removal of a file" {
                    held = None;
                }
                for id in ids {
                    records.release(id, 0);
                }
                drop(held);
                let until = now() + Duration::from_secs(20);
                while records.stats().table_bytes != one {
                    assert!(now() < until, "the thread was at {at}");
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
        }
    }

    #[test]
    fn a_store_returns_its_chunks_while_it_runs_and_when_it_stops() {
        let tier = Tier::new(Options::new(1 << 40));
        tier.store.release(tier.append(1, 0).unwrap(), 0);
        let one = tier.store.stats().table_bytes;
        let fill = || -> Vec<_> {
            let ids = (0..2 << 16).map(|_| tier.store.append(record(1, b"")).unwrap());
            ids.collect()
        };
        for id in fill() {
            tier.store.release(id, 0);
        }
        let until = now() + Duration::from_secs(20);
        while tier.store.stats().table_bytes != one {
            assert!(now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        for id in fill() {
            tier.store.release(id, 0);
        }
        let records = Arc::downgrade(&tier.store.records);
        drop(tier);
        assert!(records.upgrade().is_none(), "the table goes with the store");
    }

    #[test]
    fn an_append_with_no_id_leaves_nothing() {
        let allowed = std::sync::Arc::new(AtomicBool::new(false));
        let allow = allowed.clone();
        let mut fake = Fake::new(SMALL);
        fake.records.may_grow = Box::new(move |_| allow.load(Relaxed));
        for _ in 0..3 {
            assert_eq!(kind(fake.append(1, 10)), OutOfMemory);
        }
        assert_eq!(fake.records.stats().records, 0);
        assert_eq!(fake.numbers(), [0], "a segment is made once");
        allowed.store(true, Relaxed);
        let ids: Vec<_> = (1..=63).map(|key| fake.append(key, 10).unwrap()).collect();
        assert_eq!(kind(fake.append(99, 10)), OutOfMemory, "every id is in use");
        for (key, id) in (1..).zip(ids) {
            fake.check(id, key, 10);
            fake.records.release(id, 10);
        }
        fake.check_empty();
    }

    #[test]
    fn a_segment_that_cannot_be_made_fails_the_append_that_needs_it() {
        // None is made ahead of time.
        let tier = Tier::with_remover(SMALL, drop);
        let steps = [
            "segment create",
            "segment write",
            "segment sync",
            "segment rename",
            "segment sync dir",
        ];
        for step in steps {
            failing(step, || tier.append(1, 10));
            assert!(tier.files().is_empty(), "{step}");
            assert_eq!(tier.store.records.room.taken(), 0, "{step}");
            assert_eq!(tier.store.stats().records, 0, "{step}");
        }
        let id = tier.append(1, 700).unwrap();
        for step in steps {
            failing(step, || tier.append(2, 700));
            assert_eq!(tier.files(), ["seg-5.dat"], "{step}");
        }
        assert_eq!(tier.append(3, 10).unwrap(), ExtentId(2), "it has room yet");
        assert_eq!(tier.append(2, 700).unwrap(), ExtentId(3));
        let all = [1, 2, 3].map(ExtentId);
        tier.store.durable(&all).wait().unwrap();
        assert_eq!(tier.read(id, 1, 700).unwrap(), payload(1, 700));
        assert_eq!(tier.files(), ["seg-11.dat", "seg-5.dat"]);
    }

    /// The first segment's file refuses a write after `good` of them.
    fn failing_after(good: u32, error: fn() -> File) -> Fake {
        let fake = Fake::with(SMALL, move |number, file| match number {
            0 if good == 0 => error(),
            _ => file,
        });
        for key in 0..u64::from(good) {
            fake.append(key, 224).unwrap();
        }
        fake
    }

    fn read_only() -> File {
        File::open("/dev/null").unwrap()
    }

    #[test]
    fn a_failed_write_fails_its_segment_and_the_appends_go_on() {
        type Broken = (fn() -> File, io::ErrorKind);
        let errors: &[Broken] = &[
            (read_only, io::Error::from_raw_os_error(libc::EBADF).kind()),
            #[cfg(target_os = "linux")]
            (
                || File::options().write(true).open("/dev/full").unwrap(),
                StorageFull,
            ),
        ];
        for &(file, error) in errors {
            let fake = failing_after(0, file);
            let lost = fake.append(1, 200).unwrap();
            let segment = fake.records.open.lock().segment.clone().unwrap();
            // This one finds the batch full, and its write fails.
            let kept = fake.append(2, 200).unwrap();
            assert_eq!(kind(segment.sync(|| {})), error);
            assert_eq!(fake.numbers(), [0, 1]);
            fake.check(kept, 2, 200);
            let place = |id| fake.records.table.locate(id, |place| place).unwrap();
            assert_eq!(segment.synced(place(lost).offset()), Synced::Never);
            assert!(fake.records.read_now(fake.pin(lost, 1, 200)).is_err());

            fake.records.release(lost, 200);
            assert!(!fake.records.remove_empty(), "the test has it");
            drop(segment);
            assert!(fake.records.remove_empty());
            assert_eq!(fake.numbers(), [1]);
            fake.records.release(kept, 200);
            fake.check_empty();
        }
    }

    /// What was written before the failure stays, and so does its segment.
    #[test]
    fn a_failed_segment_gives_what_it_has() {
        let fake = failing_after(2, read_only);
        let segment = fake.records.open.lock().segment.clone().unwrap();
        segment.sync(|| {}).unwrap();
        let batch = fake.take_batch();
        batch
            .write_with(|_, _, _| Err(io::Error::other("lost")))
            .unwrap_err();
        let next = fake.append(9, 224).unwrap();
        assert_eq!(fake.numbers(), [0, 1]);
        fake.check(ExtentId(1), 0, 224);
        fake.check(next, 9, 224);
        assert_eq!(segment.synced(64), Synced::Yes);
        assert_eq!(segment.synced(320), Synced::Never);
        assert_eq!(
            kind(fake.records.read_now(fake.pin(ExtentId(2), 1, 224))),
            InvalidData
        );
        drop(segment);
        fake.records.release(ExtentId(2), 224);
        fake.records.remove_empty();
        assert_eq!(fake.numbers(), [0, 1], "it has a record");
        fake.records.release(ExtentId(1), 224);
        fake.records.release(next, 224);
        fake.check_empty();
    }

    #[test]
    fn a_damaged_record_is_an_error() {
        let fake = Fake::new(SMALL);
        let ids = [1, 2, 3].map(|key| fake.append(key, 40).unwrap());
        fake.take_batch().write().unwrap();
        let file = fake.files.lock()[&0].try_clone().unwrap();
        let read = |id, expect| fake.records.read_now(fake.records.pin(id, expect));
        let good = expect(2, 40);
        assert_eq!(*read(ids[1], good).unwrap(), payload(2, 40));

        // Any byte of it: its header, its payload and its checksum.
        for at in 64 + 72..64 + 144 {
            let mut byte = [0];
            file.read_exact_at(&mut byte, at).unwrap();
            file.write_all_at(&[byte[0] ^ 0x10], at).unwrap();
            assert_eq!(kind(read(ids[1], good)), InvalidData, "{at}");
            file.write_all_at(&byte, at).unwrap();
        }
        fake.check(ids[0], 1, 40);
        fake.check(ids[2], 3, 40);

        // Another record than the entry says, in memory as in the file.
        let in_memory = fake.append(2, 40).unwrap();
        for id in [ids[1], in_memory] {
            let Expect { key_hash, db, len } = good;
            for wrong in [
                Expect {
                    key_hash: 3,
                    ..good
                },
                Expect { db: db + 1, ..good },
                Expect {
                    len: len - 1,
                    ..good
                },
                Expect {
                    len: len + 1,
                    ..good
                },
                Expect { len: 0, ..good },
                Expect { len: MAX, ..good },
                Expect {
                    len: u32::MAX,
                    key_hash,
                    db,
                },
            ] {
                assert_eq!(kind(read(id, wrong)), InvalidData, "{wrong:?}");
            }
            assert_eq!(*read(id, good).unwrap(), payload(2, 40));
        }

        // Whole, and of another segment.
        let mut other = vec![0; 72];
        file.read_exact_at(&mut other, 64 + 72).unwrap();
        fake.records.use_segment(None);
        let moved = fake.append(2, 40).unwrap();
        fake.take_batch().write().unwrap();
        fake.files.lock()[&1].write_all_at(&other, 64).unwrap();
        assert_eq!(kind(read(moved, good)), InvalidData);

        file.set_len(64 + 143).unwrap();
        assert_eq!(kind(read(ids[1], good)), InvalidData, "cut short");
        fake.check(ids[0], 1, 40);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_no_damaged_record() {
        let fake = Fake::with(SMALL, |_, _| {
            File::options().write(true).open("/dev/null").unwrap()
        });
        let id = fake.append(1, 100).unwrap();
        fake.check(id, 1, 100);
        fake.take_batch().write().unwrap();
        let error = fake.records.read_now(fake.pin(id, 1, 100)).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EBADF));
    }

    /// Neither its release, nor its id or its segment's index given to others,
    /// changes what a pin reads.
    #[test]
    fn a_pinned_record_stays() {
        for written in [false, true] {
            let fake = Fake::new(SMALL);
            let id = fake.append(1, 700).unwrap();
            if written {
                fake.take_batch().write().unwrap();
            }
            let pins = [0; 3].map(|_| fake.pin(id, 1, 700));
            fake.records.release(id, 700);
            assert_eq!(fake.append(2, 700).unwrap(), id);
            assert!(!fake.records.remove_empty(), "it is pinned");
            assert_eq!(fake.numbers(), [0, 1]);
            for pin in pins {
                assert_eq!(*fake.records.read_now(pin).unwrap(), payload(1, 700));
            }
            fake.check(id, 2, 700);
            assert!(fake.records.remove_empty());
            assert_eq!(fake.numbers(), [1]);
            fake.records.use_segment(None);
            let next = fake.append(3, 700).unwrap();
            let place = fake.records.table.locate(next, |place| place).unwrap();
            assert_eq!(place.segment(), 0, "the index is used again");
            fake.check(id, 2, 700);
            fake.check(next, 3, 700);
        }
    }

    #[test]
    fn a_record_is_released_while_its_batch_is_written() {
        let fake = Fake::new(SMALL);
        let ids = [1, 2].map(|key| fake.append(key, 80).unwrap());
        let batch = fake.take_batch();
        fake.records.use_segment(None);
        let pin = fake.pin(ids[0], 1, 80);
        let write = |file: &File, bytes: &[u8], at| {
            fake.check(ids[1], 2, 80);
            for id in [ids[1], ids[0]] {
                fake.records.release(id, 80);
            }
            assert_eq!(fake.append(3, 80).unwrap(), ids[0]);
            assert!(!fake.records.remove_empty(), "it is being written");
            file.write_all_at(bytes, at)
        };
        batch.write_with(write).unwrap();
        assert_eq!(*fake.records.read_now(pin).unwrap(), payload(1, 80));
        assert!(fake.records.remove_empty());
        assert_eq!(fake.numbers(), [1]);
        fake.check(ids[0], 3, 80);
        fake.records.release(ids[0], 80);
        fake.check_empty();
    }

    /// A batch cut short gives its last blocks to the next one. While both are
    /// written, whichever ends first, each record is found in its own.
    #[test]
    fn batches_are_written_in_any_order() {
        for first_ends_first in [true, false] {
            let fake = Fake::new(SMALL);
            let a = fake.append(1, 10).unwrap();
            let first = fake.take_batch();
            let b = fake.append(2, 10).unwrap();
            let second = fake.take_batch();
            assert_eq!((first.range(), second.range()), (64..128, 128..192));
            let check = || {
                fake.check(a, 1, 10);
                fake.check(b, 2, 10);
            };
            check();
            let [now, later] = match first_ends_first {
                true => [first, second],
                false => [second, first],
            };
            now.write().unwrap();
            check();
            later.write().unwrap();
            check();
            assert_eq!(fake.file_bytes(), fake.records.stats().disk_bytes);
        }
    }

    /// Those that count are taken from the file, not from memory.
    #[test]
    fn a_request_is_answered_once_its_records_are_synced() {
        let fake = Fake::new(SMALL);
        assert!(fake.durable(&[]).unwrap().is_ok());
        assert!(fake.events.try_recv().is_err(), "nothing was asked for");
        let ids = [1, 2, 3].map(|key| fake.append(key, 32).unwrap());
        let mut asked = fake.records.durable(&[ids[1], ids[0], ids[1]]);
        assert!(answer(&mut asked).is_none(), "they are in the open batch");
        fake.sync();
        assert!(answer(&mut asked).unwrap().is_ok());
        for (key, at) in (1..=3).zip([64, 128, 192]) {
            let mut found = [0; 64];
            fake.files.lock()[&0].read_exact_at(&mut found, at).unwrap();
            decode_record(&found, 0, &expect(key, 32)).unwrap();
        }

        // Synced already, the third with the others: no sync, nothing told.
        let later = fake.append(4, 32).unwrap();
        for asked in [&ids[..], &ids[2..], &[ids[0]]] {
            let again = answer(&mut fake.records.durable(asked));
            assert!(again.unwrap().is_ok());
        }
        assert!(fake.events.try_recv().is_err());
        let (segment, at) = fake.segment(later);
        assert_eq!(segment.synced(at), Synced::Pending, "nobody asked for it");
        assert_eq!(segment.synced_end(), 256);
    }

    #[test]
    fn a_request_needs_every_segment_it_has_records_in() {
        // The second one's file cannot be written.
        let fake = Fake::with(SMALL, |number, file| match number {
            1 => read_only(),
            _ => file,
        });
        let ids = [0, 1, 2, 3].map(|key| fake.append(key, 700).unwrap());
        let [a, lost, c, d] = ids;
        assert!(fake.durable(&[a, c]).unwrap().is_ok());
        for asked in [&ids[..], &[lost], &[d, lost], &[a, lost]] {
            let error = fake.durable(asked).unwrap().unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::EBADF));
        }
        // Nothing of that is held against the others.
        assert!(fake.durable(&[c, d, a]).unwrap().is_ok());
        for (key, id) in (0..).zip(ids) {
            if id != lost {
                fake.check(id, key, 700);
            }
            fake.records.release(id, 700);
        }
        fake.check_empty();
    }

    /// Linux tells of a failed writeback once. The syncs after it succeed.
    #[test]
    fn a_record_that_a_failed_sync_left_is_never_synced() {
        let fake = Fake::new(SMALL);
        let a = fake.append(1, 32).unwrap();
        assert!(fake.durable(&[a]).unwrap().is_ok());
        let b = fake.append(2, 32).unwrap();
        let c = fake.append(3, 32).unwrap();
        let mut both = [[b], [c]].map(|ids| fake.records.durable(&ids));
        with_failing([SYNC; 2], || fake.sync());
        for asked in &mut both {
            let error = answer(asked).unwrap().unwrap_err();
            assert_eq!(error.to_string(), SYNC);
        }
        for asked in [&[b][..], &[a, c], &[b, c, a]] {
            assert!(fake.durable(asked).unwrap().is_err());
        }
        assert!(fake.durable(&[a]).unwrap().is_ok(), "synced before");
        // The next ones are in another segment.
        fake.records.sync_stop.set_left(HOUR);
        assert_eq!(kind(fake.append(4, 32)), WouldBlock);
        fake.records.sync_stop.set_left(Duration::ZERO);
        let d = fake.append(4, 32).unwrap();
        assert!(fake.durable(&[d, a]).unwrap().is_ok());
        assert!(fake.durable(&[d, b]).unwrap().is_err());
        assert_eq!(fake.numbers(), [0, 1]);
        fake.check(a, 1, 32);
        for id in [b, c, a, d] {
            fake.records.release(id, 32);
        }
        fake.check_empty();
    }

    /// Its own batch is written, and one before that is not.
    #[test]
    fn a_request_waits_for_the_writes_that_appends_have_under_way() {
        for written in [true, false] {
            let fake = Fake::new(SMALL);
            let a = fake.append(1, 10).unwrap();
            let first = fake.take_batch();
            let b = fake.append(2, 10).unwrap();
            let mut asked = [[a], [b]].map(|ids| fake.records.durable(&ids));
            fake.sync();
            assert!(asked.iter_mut().all(|asked| answer(asked).is_none()));
            assert!(fake.records.open.lock().batch.is_none(), "it wrote that");
            match written {
                true => fake.records.write_full(Some(first)),
                false => drop(first),
            }
            assert_eq!(fake.events.try_recv().is_ok(), written, "it is told");
            fake.sync();
            for asked in &mut asked {
                assert_eq!(answer(asked).unwrap().is_ok(), written);
            }
            assert!(fake.awaited.borrow().is_empty());
        }
    }

    /// Whoever asked lets go of all of them at once, also of one that is being
    /// written.
    #[test]
    fn a_request_fails_as_soon_as_one_record_is_lost() {
        let fake = Fake::with(SMALL, |number, file| match number {
            0 => read_only(),
            _ => file,
        });
        let lost = fake.append(1, 700).unwrap();
        let kept = fake.append(2, 700).unwrap();
        let writing = fake.take_batch();
        let asked = answer(&mut fake.records.durable(&[kept, lost]));
        assert!(asked.unwrap().is_err());
        fake.records.release(lost, 700);
        fake.records.release(kept, 700);
        fake.records.use_segment(None);
        assert!(!fake.records.remove_empty(), "it is being written");
        writing.write().unwrap();
        fake.check_empty();
    }

    #[test]
    fn what_is_awaited_is_answered_when_the_store_stops() {
        let tier = Tier::new(SMALL);
        let ids: Vec<_> = (0..20).map(|key| tier.append(key, 200).unwrap()).collect();
        let asked: Vec<_> = ids.iter().map(|&id| tier.store.durable(&[id])).collect();
        let Tier { path, store } = tier;
        drop(store);
        for mut asked in asked {
            assert!(answer(&mut asked).unwrap().is_ok());
        }
        let last = path.path().join("seg-6.dat");
        let file = std::fs::read(last).unwrap();
        decode_record(&file[64 + 256..][..232], 6, &expect(19, 200)).unwrap();

        // With the thread gone too soon, nobody waits for good.
        let mut fake = Fake::new(SMALL);
        fake.events = channel().1;
        let id = fake.append(1, 10).unwrap();
        let asked = answer(&mut fake.records.durable(&[id]));
        assert_eq!(kind(asked.unwrap()), io::ErrorKind::BrokenPipe);
    }

    /// Answers against what the segments say, with syncs that fail at times.
    /// `synced` compares where a record starts: that is enough only while no
    /// record lies across the end of what is synced.
    #[test]
    fn a_record_is_synced_whole_and_an_answer_stays() {
        let mut retries = 0;
        for seed in 0..40 {
            let mut rng = StdRng::seed_from_u64(seed);
            let fake = Fake::new(SMALL);
            let mut kept: Vec<(ExtentId, u64, u32, Option<bool>)> = Vec::new();
            for key in 0..150 {
                if rng.gen_bool(0.5) {
                    fake.records.sync_stop.set_left(Duration::ZERO);
                }
                if kept.len() < 60 {
                    let len = rng.gen_range(0..if key % 10 == 0 { MAX } else { 150 });
                    let stopped = fake.records.stats().demotion_stopped;
                    match fake.append(key, len) {
                        Ok(id) => {
                            retries += stopped as u32;
                            kept.push((id, key, len, None));
                        }
                        Err(e) => assert!(stopped && e.kind() == WouldBlock),
                    }
                }
                if kept.is_empty() {
                    continue;
                }
                if rng.gen_bool(0.4) {
                    let some: Vec<_> = (0..rng.gen_range(1..5))
                        .map(|_| kept[rng.gen_range(0..kept.len())].0)
                        .collect();
                    let failing = if rng.gen_bool(0.1) { SYNC } else { "" };
                    let answer = with_failing([failing; 2], || fake.durable(&some)).unwrap();
                    let all = some.iter().all(|&id| {
                        let (segment, at) = fake.segment(id);
                        segment.synced(at) == Synced::Yes
                    });
                    assert_eq!(answer.is_ok(), all, "seed {seed}, key {key}");
                }
                for (id, _, len, last) in &mut kept {
                    let (segment, at) = fake.segment(*id);
                    let end = at + record_len(*len).unwrap();
                    let now = match segment.synced(at) {
                        Synced::Yes => Some(true),
                        Synced::Pending => None,
                        Synced::Never => Some(false),
                    };
                    assert_eq!(now == Some(true), end <= segment.synced_end());
                    assert!(last.is_none() || now == *last, "seed {seed}, key {key}");
                    *last = now;
                }
                if rng.gen_bool(0.5) {
                    let (id, key, len, last) = kept.swap_remove(rng.gen_range(0..kept.len()));
                    if last == Some(true) {
                        fake.check(id, key, len);
                    }
                    fake.records.release(id, len);
                }
            }
            for (id, _, len, _) in kept {
                fake.records.release(id, len);
            }
            // Whatever came before, one retry ends the stop.
            fake.sync();
            fake.records.sync_stop.set_left(Duration::ZERO);
            fake.records.release(fake.append(0, 10).unwrap(), 10);
            fake.sync();
            assert!(!fake.is_stopped());
            fake.check_empty();
        }
        assert!(retries > 50, "{retries}");
    }

    const SYNC: &str = "segment data sync";
    const HOUR: Duration = Duration::from_secs(3600);

    /// With a record synced, and one after it whose sync failed.
    fn stopped(options: Options) -> (Fake, [ExtentId; 2]) {
        let fake = Fake::new(options);
        let kept = fake.append(1, 32).unwrap();
        assert!(fake.durable(&[kept]).unwrap().is_ok());
        let lost = fake.append(2, 32).unwrap();
        let answer = with_failing([SYNC; 2], || fake.durable(&[lost]));
        assert!(answer.unwrap().is_err());
        assert!(fake.is_stopped());
        fake.records.sync_stop.set_left(HOUR);
        (fake, [kept, lost])
    }

    #[test]
    fn a_failed_sync_stops_appends_until_a_retry_is_synced() {
        let (fake, [kept, lost]) = stopped(SMALL);
        for _ in 0..3 {
            assert_eq!(kind(fake.append(3, 32)), WouldBlock);
        }
        assert_eq!(fake.numbers(), [0], "nothing was tried");
        fake.check(kept, 1, 32);

        fake.records.sync_stop.set_left(Duration::ZERO);
        let retry = fake.append(3, 32).unwrap();
        assert_eq!(fake.numbers(), [0, 1]);
        fake.check(retry, 3, 32);
        assert!(fake.is_stopped(), "nothing in the new segment is synced");
        assert_eq!(kind(fake.append(4, 32)), WouldBlock);
        // Nobody asks for its sync.
        fake.sync();
        assert!(!fake.is_stopped());

        let next = fake.append(4, 32).unwrap();
        assert_eq!(fake.numbers(), [0, 1], "it goes on where the retry was");
        assert!(fake.durable(&[kept, retry, next]).unwrap().is_ok());
        for asked in [&[lost][..], &[next, lost]] {
            assert_eq!(fake.durable(asked).unwrap().unwrap_err().to_string(), SYNC);
        }
        assert!(!fake.is_stopped(), "that was known");
        fake.check(kept, 1, 32);
        for id in [kept, lost, retry, next] {
            fake.records.release(id, 32);
        }
        fake.check_empty();
    }

    /// By its sync, its write, or the segment it needs.
    #[test]
    fn a_retry_that_fails_doubles_the_delay() {
        let broken = std::sync::Arc::new(AtomicU64::new(0));
        let now_broken = broken.clone();
        let mut fake = Fake::with(SMALL, move |_, file| match now_broken.load(Relaxed) {
            1 => read_only(),
            _ => file,
        });
        let unmade = broken.clone();
        fake.check_making(move |_| match unmade.load(Relaxed) {
            2 => Err(io::Error::other("not made").into()),
            _ => Ok(()),
        });
        let stop = fake.records.sync_stop.clone();
        let delay = || stop.delay().unwrap().as_millis();
        let lost = fake.append(0, 32).unwrap();
        with_failing([SYNC; 2], || fake.durable(&[lost]))
            .unwrap()
            .unwrap_err();
        fake.records.release(lost, 32);
        assert_eq!(delay(), 100);
        for (how, expected) in [(0, 200), (1, 400), (2, 800), (0, 1600)] {
            stop.set_left(Duration::ZERO);
            broken.store(how, Relaxed);
            let retry = fake.append(1, 32);
            if how == 2 {
                assert_eq!(kind(retry), io::ErrorKind::Other);
            } else {
                let id = retry.unwrap();
                let failing = if how == 0 { SYNC } else { "" };
                let answer = with_failing([failing; 2], || fake.durable(&[id]));
                assert!(answer.unwrap().is_err());
                fake.records.release(id, 32);
            }
            assert_eq!(delay(), expected, "once");
            broken.store(0, Relaxed);
            stop.set_left(HOUR);
            assert_eq!(kind(fake.append(1, 32)), WouldBlock);
        }
        stop.set_left(Duration::ZERO);
        let id = fake.append(1, 32).unwrap();
        assert!(fake.durable(&[id]).unwrap().is_ok());
        assert!(!fake.is_stopped());
        fake.records.release(id, 32);
        fake.check_empty();
    }

    #[test]
    fn one_of_many_appends_is_the_retry() {
        for _ in 0..50 {
            let (fake, ids) = stopped(SMALL);
            fake.records.sync_stop.set_left(Duration::ZERO);
            let records = &fake.records;
            let start = std::sync::Barrier::new(8);
            let appended: Vec<_> = std::thread::scope(|scope| {
                let append = |key| {
                    start.wait();
                    records.append(&record(key, &payload(key, 32)))
                };
                let threads: Vec<_> = (10..18)
                    .map(|key| scope.spawn(move || append(key)))
                    .collect();
                threads.into_iter().map(|t| t.join().unwrap()).collect()
            });
            let (taken, refused): (Vec<_>, Vec<_>) = appended.into_iter().partition(Result::is_ok);
            assert!(
                refused
                    .into_iter()
                    .all(|refused| kind(refused) == WouldBlock)
            );
            assert_eq!(taken.len(), 1);
            assert_eq!(fake.numbers(), [0, 1]);
            fake.sync();
            assert!(!fake.is_stopped());
            for id in taken.into_iter().map(Result::unwrap).chain(ids) {
                fake.records.release(id, 32);
            }
            fake.check_empty();
        }
    }

    /// Written before the failure or after it, and with nothing to sync.
    #[test]
    fn no_sync_but_the_retry_ends_the_stop() {
        for before in [true, false] {
            let fake = Fake::new(SMALL);
            let [lost, other] = [1, 2].map(|key| fake.append(key, 700).unwrap());
            if before {
                fake.take_batch().write().unwrap();
            }
            let answer = with_failing([SYNC; 2], || fake.durable(&[lost]));
            assert!(answer.unwrap().is_err());
            fake.records.sync_stop.set_left(Duration::ZERO);
            let (segment, at) = fake.segment(other);
            assert_eq!(segment.awaits_sync(at), before);
            for _ in 0..2 {
                assert!(fake.durable(&[other]).unwrap().is_ok());
                assert!(fake.is_stopped());
                segment.sync(|| panic!("there is nothing to sync")).unwrap();
            }
            assert!(fake.durable(&[]).unwrap().is_ok());
            fake.records.make_ahead();
            assert!(fake.is_stopped(), "a segment that is made says nothing");

            let retry = fake.append(3, 32).unwrap();
            assert_ne!(fake.segment(retry).0.header().number, 1, "a new one");
            fake.sync();
            assert!(!fake.is_stopped());
        }
    }

    /// The retry is synced, and before that is known another sync fails.
    #[test]
    fn a_sync_from_before_the_latest_failure_does_not_end_the_stop() {
        let fake = Fake::new(SMALL);
        let [lost, other] = [1, 2].map(|key| fake.append(key, 700).unwrap());
        let answer = with_failing([SYNC; 2], || fake.durable(&[lost]));
        assert!(answer.unwrap().is_err());
        let stop = &fake.records.sync_stop;
        stop.set_left(Duration::ZERO);
        let retry = fake.append(3, 32).unwrap();
        fake.take_batch().write().unwrap();
        fake.segment(retry).0.sync(|| {}).unwrap();
        let later = fake.segment(other).0;
        with_failing([SYNC; 2], || later.sync(|| stop.sync_failed())).unwrap_err();
        drop(later);
        fake.sync();
        assert!(fake.durable(&[retry]).unwrap().is_ok(), "it is synced");
        assert!(fake.is_stopped());
        assert_eq!(stop.delay().unwrap().as_millis(), 200);
        stop.set_left(HOUR);
        assert_eq!(kind(fake.append(4, 32)), WouldBlock);

        stop.set_left(Duration::ZERO);
        let next = fake.append(4, 32).unwrap();
        assert_eq!(fake.numbers(), [0, 1, 2, 3]);
        fake.sync();
        assert!(!fake.is_stopped());
        for (id, len) in [(lost, 700), (other, 700), (retry, 32), (next, 32)] {
            fake.records.release(id, len);
        }
        fake.check_empty();
    }

    #[test]
    fn the_retry_takes_the_segment_made_ahead_of_time() {
        let (fake, ids) = stopped(at_most(2));
        fake.records.make_ahead();
        assert_eq!(fake.numbers(), [0, 1]);
        fake.records.sync_stop.set_left(Duration::ZERO);
        let retry = fake.append(3, 32).unwrap();
        assert_eq!(fake.segment(retry).0.header().number, 1);
        assert_eq!(files_with_room(&fake.records), 2);
        fake.sync();
        assert!(!fake.is_stopped());
        for id in ids.into_iter().chain([retry]) {
            fake.records.release(id, 32);
        }
        fake.check_empty();
    }

    #[test]
    fn a_retry_at_the_bound_waits_for_room() {
        let (fake, [kept, lost]) = stopped(at_most(1));
        let stop = &fake.records.sync_stop;
        assert_eq!(kind(fake.append(3, 32)), WouldBlock, "not yet");
        stop.set_left(Duration::ZERO);
        for _ in 0..3 {
            assert_eq!(kind(fake.append(3, 32)), StorageFull);
            assert!(fake.is_stopped());
            assert_eq!(files_with_room(&fake.records), 1);
        }
        assert_eq!(stop.delay().unwrap().as_millis(), 100);
        fake.check(kept, 1, 32);
        fake.records.release(lost, 32);
        fake.records.release(kept, 32);
        let retry = fake
            .append(3, 32)
            .expect("there is room, and no other delay");
        assert_eq!(fake.numbers(), [1]);
        fake.sync();
        assert!(!fake.is_stopped());
        fake.records.release(retry, 32);
        fake.check_empty();
    }

    /// Unlike one that `maxdisk` has no room for, also when the file that is left
    /// of it takes the last room there.
    #[test]
    fn a_retry_that_the_device_has_no_room_for_has_failed() {
        for left in [false, true] {
            let (mut fake, _) = stopped(at_most(2));
            fake.records.unlink = Box::new(|_| Err(io::Error::other("not removed")));
            let asked = fake.check_making(move |asked| {
                let cause = io::Error::from_raw_os_error(libc::ENOSPC);
                let header = SegmentHeader {
                    region: 64,
                    align: 64,
                    number: 100 + asked,
                    tier_id: [7; 16],
                };
                let leftover = left.then_some(header);
                Err(NotMade { cause, leftover })
            });
            let stop = &fake.records.sync_stop;
            stop.set_left(Duration::ZERO);
            assert_eq!(kind(fake.append(3, 32)), StorageFull);
            assert_eq!(asked.load(Relaxed), if left { 1 } else { 2 });
            assert_eq!(stop.delay().unwrap().as_millis(), 200, "left {left}");
            stop.set_left(HOUR);
            assert_eq!(kind(fake.append(3, 32)), WouldBlock);
        }
    }

    #[test]
    fn a_retry_ends_whatever_its_caller_does() {
        for released in [true, false] {
            let (fake, ids) = stopped(SMALL);
            fake.records.sync_stop.set_left(Duration::ZERO);
            let retry = fake.append(3, 32).unwrap();
            if released {
                fake.records.release(retry, 32);
                fake.records.remove_unused();
            } else {
                drop(fake.records.durable(&[retry]));
            }
            fake.sync();
            assert!(!fake.is_stopped());
            if !released {
                fake.records.release(retry, 32);
            }
            for id in ids {
                fake.records.release(id, 32);
            }
            fake.check_empty();
        }
    }

    #[test]
    fn a_record_that_is_too_long_is_no_retry() {
        let (fake, _) = stopped(SMALL);
        fake.records.sync_stop.set_left(Duration::ZERO);
        assert_eq!(kind(fake.append(3, MAX + 1)), InvalidInput);
        assert_eq!(fake.records.sync_stop.delay().unwrap().as_millis(), 100);
        fake.append(3, MAX).expect("the retry is this one");
    }

    #[test]
    fn a_retry_ends_when_the_thread_that_syncs_does() {
        let (fake, _) = stopped(SMALL);
        fake.records.sync_stop.set_left(Duration::ZERO);
        fake.append(3, 32).unwrap();
        fake.records.tell(Event::Stop);
        fake.records.sync_until_stopped(&fake.events);
        assert!(!fake.is_stopped(), "it was synced before that");

        // With the thread gone too soon, nobody keeps the retry for good.
        let (mut fake, _) = stopped(SMALL);
        fake.events = channel().1;
        let stop = &fake.records.sync_stop;
        for expected in [200, 400] {
            stop.set_left(Duration::ZERO);
            fake.append(3, 32).unwrap();
            assert_eq!(stop.delay().unwrap().as_millis(), expected);
        }
    }

    /// With the store's own threads, and a disk on which no sync succeeds.
    #[test]
    fn a_store_whose_syncs_fail_tries_less_and_less_often() {
        let path = tempfile::tempdir().unwrap();
        let dir = TierDir::create(path.path()).unwrap();
        let start = |name: &str, run: Run| match name {
            "kividb-tier-sync" => spawn(name, Box::new(|| with_failing([SYNC; 2], run))),
            _ => spawn(name, run),
        };
        let store = DiskStore::start(dir, SMALL, |_| true, start).unwrap();
        let tier = Tier { path, store };
        // Before the append whose sync failed last.
        let mut tried = now();
        for (key, delay) in (0..).zip([0, 100, 200, 400]) {
            let (began, id) = loop {
                let began = now();
                match tier.append(key, 32) {
                    Ok(id) => break (began, id),
                    Err(e) => assert_eq!(e.kind(), WouldBlock),
                }
                assert!(tried.elapsed() < Duration::from_secs(20));
                std::thread::sleep(Duration::from_millis(1));
            };
            assert!(tried.elapsed() >= Duration::from_millis(delay));
            tried = began;
            let error = tier.store.durable(&[id]).wait().unwrap_err();
            assert_eq!(error.to_string(), SYNC);
            assert!(tier.store.stats().demotion_stopped);
            tier.store.release(id, 32);
        }
    }

    /// The file of a segment that was not made counts against the bound, until
    /// it is gone.
    #[test]
    fn a_file_that_could_not_be_removed_counts() {
        let kept = std::sync::Arc::new(AtomicBool::new(true));
        let (keep, next) = (kept.clone(), AtomicU64::new(0));
        let make = move || {
            let number = next.fetch_add(1, Relaxed);
            let header = SegmentHeader {
                region: 64,
                align: 64,
                number,
                tier_id: [7; 16],
            };
            match number {
                0 | 1 => Err(NotMade {
                    cause: io::Error::other("not made"),
                    leftover: Some(header),
                }),
                _ => Ok((header, tempfile::tempfile()?)),
            }
        };
        let unlink = move |_| match keep.load(Relaxed) {
            true => Err(io::Error::other("not removed")),
            false => Ok(()),
        };
        let records = Few::new(
            at_most(2),
            Box::new(|_| true),
            Box::new(make),
            Box::new(unlink),
        );
        let (records, _events) = records.unwrap();
        let append = || records.append(&record(1, b"value"));
        for files in 1..=2 {
            assert_eq!(append().unwrap_err().to_string(), "not made");
            assert_eq!(files_with_room(&records), files);
            assert_eq!(records.stats().disk_bytes, 64 * files as u64);
        }
        assert_eq!(kind(append()), StorageFull);
        assert!(!records.remove_empty());
        kept.store(false, Relaxed);
        append().unwrap();
        assert_eq!(files_with_room(&records), 1);
        assert_eq!(records.stats().disk_bytes, 64);

        // The thread that removes files tries until it is gone.
        let tier = Tier::new(SMALL);
        failing_both(["segment sync dir", "segment unlink"], || {
            tier.append(1, 10)
        });
        while tier.store.records.segments.files() > 0 {
            std::thread::yield_now();
        }
        tier.wait_for_files(&[]);
    }

    #[test]
    fn an_append_goes_on_in_the_segment_made_ahead_of_time() {
        let mut fake = Fake::new(SMALL);
        let asked = fake.check_making(|_| Ok(()));
        fake.records.make_ahead();
        assert_eq!(asked.load(Relaxed), 0, "none is in use yet");
        for key in 0..20 {
            let id = fake.append(key, 700).unwrap();
            assert_eq!(asked.load(Relaxed), key + 1, "it made the first one only");
            assert_eq!(fake.segment(id).0.header().number, key);
            for _ in 0..3 {
                assert_eq!(fake.records.make_ahead(), None);
            }
            assert_eq!(asked.load(Relaxed), key + 2);
            assert_eq!(fake.records.stats().disk_bytes, fake.file_bytes());
            fake.check(id, key, 700);
        }
    }

    #[test]
    fn a_segment_made_ahead_of_time_is_used_at_the_bound() {
        let mut fake = Fake::new(at_most(2));
        let asked = fake.check_making(|_| Ok(()));
        let state = |fake: &Fake| (asked.load(Relaxed), files_with_room(&fake.records));
        let a = fake.append(1, 700).unwrap();
        fake.records.make_ahead();
        assert_eq!(state(&fake), (2, 2), "at the bound");
        let b = fake.append(2, 700).unwrap();
        for _ in 0..3 {
            assert_eq!(fake.records.make_ahead(), None);
            assert_eq!(kind(fake.append(3, 700)), StorageFull);
        }
        assert_eq!(state(&fake), (2, 2));

        fake.records.release(a, 700);
        assert_eq!(fake.records.make_ahead(), None, "it removes nothing");
        assert_eq!(state(&fake), (2, 2));
        assert!(fake.records.remove_empty());
        fake.records.make_ahead();
        assert_eq!(state(&fake), (3, 2));
        let c = fake.append(3, 700).unwrap();
        assert_eq!(state(&fake), (3, 2));
        fake.check(b, 2, 700);
        fake.check(c, 3, 700);
    }

    /// At a bound that is reached all the time, and with tries that fail and may
    /// leave a file.
    #[test]
    fn no_append_is_refused_for_what_is_made_ahead_of_time() {
        let (mut refused, mut failed) = (0, 0);
        for seed in 0..60 {
            let mut rng = StdRng::seed_from_u64(seed);
            let options = at_most(rng.gen_range(1..5));
            let (mut with, without) = (Fake::new(options), Fake::new(options));
            let fails = std::sync::Arc::new(AtomicU64::new(0));
            let (failing, files) = (fails.clone(), with.files.clone());
            with.check_making(move |asked| {
                let header = SegmentHeader {
                    region: 64,
                    align: 64,
                    number: 1 << 32 | asked,
                    tier_id: [7; 16],
                };
                let leftover = match failing.load(Relaxed) {
                    0 => return Ok(()),
                    1 => None,
                    _ => {
                        let file = tempfile::tempfile()?;
                        file.set_len(64)?;
                        files.lock().insert(header.number, file);
                        Some(header)
                    }
                };
                let cause = io::Error::other("not made");
                Err(NotMade { cause, leftover })
            });
            let mut kept: Vec<(ExtentId, ExtentId, u64, u32)> = Vec::new();
            for key in 0..300 {
                if rng.gen_bool(0.6) && kept.len() < 60 {
                    let len = rng.gen_range(0..=MAX);
                    match (with.append(key, len), without.append(key, len)) {
                        (Ok(a), Ok(b)) => kept.push((a, b, key, len)),
                        (Err(a), Err(b)) => {
                            assert_eq!((a.kind(), b.kind()), (StorageFull, StorageFull));
                            refused += 1;
                        }
                        (a, b) => panic!("seed {seed}, key {key}: {a:?}, else {b:?}"),
                    }
                } else if !kept.is_empty() {
                    let (a, b, key, len) = kept.swap_remove(rng.gen_range(0..kept.len()));
                    with.check(a, key, len);
                    with.records.release(a, len);
                    without.records.release(b, len);
                }
                if rng.gen_bool(0.3) {
                    with.records.remove_empty();
                    without.records.remove_empty();
                }
                if rng.gen_bool(0.5) {
                    set_delay(&with.records, Duration::ZERO);
                    fails.store(rng.gen_range(0..4), Relaxed);
                    failed += with.records.make_ahead().is_some() as u32;
                    fails.store(0, Relaxed);
                }
                assert!(with.file_bytes() <= options.most_disk_bytes);
                assert_eq!(files_with_room(&with.records), with.numbers().len());
                assert_eq!(with.records.stats().disk_bytes, with.file_bytes());
            }
        }
        assert!(refused > 100 && failed > 100, "{refused}, {failed}");
    }

    #[test]
    fn a_failure_ahead_of_time_is_tried_again_after_a_growing_delay() {
        let mut fake = Fake::new(SMALL);
        let fails = std::sync::Arc::new(AtomicBool::new(false));
        let failing = fails.clone();
        let asked = fake.check_making(move |_| match failing.load(Relaxed) {
            true => Err(io::Error::other("not made").into()),
            false => Ok(()),
        });
        let records = &fake.records;
        for round in 0..2 {
            fake.append(round, 700).unwrap();
            fails.store(true, Relaxed);
            let before = asked.load(Relaxed);
            let mut delays = Vec::new();
            for tries in 1..=12 {
                let began = now();
                let delay = records.make_ahead().unwrap();
                let at = set_delay(records, HOUR).unwrap();
                assert!((began + delay..=now() + delay).contains(&at));
                for _ in 0..10 {
                    assert!(records.make_ahead().unwrap() > HOUR / 2);
                }
                assert_eq!(asked.load(Relaxed) - before, tries, "one for each delay");
                delays.push(delay.as_millis());
                set_delay(records, Duration::ZERO);
            }
            assert_eq!(delays[..4], [100, 200, 400, 800]);
            assert_eq!(delays[9..], [51_200, 60_000, 60_000]);

            set_delay(records, HOUR);
            fake.append(10 + round, 10).expect("it needs none");
            assert_eq!(kind(fake.append(99, 700)), io::ErrorKind::Other);
            fails.store(false, Relaxed);
            let before = asked.load(Relaxed);
            fake.append(20 + round, 700).unwrap();
            assert_eq!(asked.load(Relaxed) - before, 1);
        }
        // The one that the append made ended the delays.
        assert_eq!(records.make_ahead(), None);
        assert!(matches!(*records.making.lock(), Next::Made(_)));
    }

    /// Or each try could leave one.
    #[test]
    fn a_file_left_ahead_of_time_is_removed_before_the_next_try() {
        let mut fake = Fake::new(at_most(8));
        let kept = std::sync::Arc::new(AtomicBool::new(true));
        let keep = kept.clone();
        fake.records.unlink = Box::new(move |_| match keep.load(Relaxed) {
            true => Err(io::Error::other("not removed")),
            false => Ok(()),
        });
        let asked = fake.check_making(|asked| {
            let leftover = SegmentHeader {
                region: 64,
                align: 64,
                number: 1 << 32 | asked,
                tier_id: [7; 16],
            };
            match asked {
                0 | 3.. => Ok(()),
                _ => Err(NotMade {
                    cause: io::Error::other("not made"),
                    leftover: Some(leftover),
                }),
            }
        });
        fake.append(1, 700).unwrap();
        assert!(fake.records.make_ahead().is_some());
        for _ in 0..10 {
            set_delay(&fake.records, Duration::ZERO);
            assert!(!fake.records.remove_empty());
            assert_eq!(fake.records.make_ahead(), None, "nothing to wait for");
        }
        assert_eq!(
            (asked.load(Relaxed), files_with_room(&fake.records)),
            (2, 2)
        );
        kept.store(false, Relaxed);
        assert!(fake.records.remove_empty());
        assert!(fake.records.make_ahead().is_some());
        assert!(fake.records.remove_empty());
        set_delay(&fake.records, Duration::ZERO);
        fake.records.make_ahead();
        assert_eq!(
            (asked.load(Relaxed), files_with_room(&fake.records)),
            (4, 2)
        );
    }

    /// The only refusal there would not be with nothing made ahead of time.
    #[test]
    fn a_file_left_ahead_of_time_takes_the_room_of_a_segment() {
        for ahead in [false, true] {
            let mut fake = Fake::new(at_most(2));
            let kept = std::sync::Arc::new(AtomicBool::new(true));
            let (keep, fails) = (kept.clone(), ahead);
            fake.records.unlink = Box::new(move |_| match keep.load(Relaxed) {
                true => Err(io::Error::other("not removed")),
                false => Ok(()),
            });
            fake.check_making(move |asked| {
                let leftover = SegmentHeader {
                    region: 64,
                    align: 64,
                    number: 1 << 32,
                    tier_id: [7; 16],
                };
                match asked {
                    1 if fails => Err(NotMade {
                        cause: io::Error::other("not made"),
                        leftover: Some(leftover),
                    }),
                    _ => Ok(()),
                }
            });
            fake.append(1, 700).unwrap();
            if ahead {
                fake.records.make_ahead();
                assert_eq!(kind(fake.append(2, 700)), StorageFull);
                fake.append(3, 10).expect("it needs none");
                kept.store(false, Relaxed);
            }
            fake.append(2, 700).unwrap();
            assert_eq!(files_with_room(&fake.records), 2);
        }
    }

    /// Neither a removal nor a stop.
    #[test]
    fn the_delay_after_a_failure_holds_nothing_up() {
        const MINUTE: Duration = Duration::from_secs(60);
        let mut fake = Fake::new(SMALL);
        let asked = fake.check_making(|asked| match asked {
            2.. => Err(io::Error::other("not made").into()),
            _ => Ok(()),
        });
        let id = fake.append(1, 700).unwrap();
        fake.append(2, 700).unwrap();
        let records = &fake.records;
        records.make_ahead().unwrap();
        set_delay(records, MINUTE).unwrap();
        std::thread::scope(|scope| {
            let remover = scope.spawn(|| records.remove_until_stopped(SHORTEST));
            records.remover.set(remover.thread().clone()).unwrap();
            let stop = Stop(records);
            let wait_for = |done: &dyn Fn() -> bool| {
                let until = now() + MINUTE / 3;
                while !done() {
                    assert!(now() < until);
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            // At rest by then.
            std::thread::sleep(Duration::from_millis(50));
            records.release(id, 700);
            wait_for(&|| fake.numbers() == [1]);
            drop(stop);
            wait_for(&|| remover.is_finished());
        });
        assert_eq!(asked.load(Relaxed), 3, "no try before its time");
    }

    #[test]
    fn the_thread_tries_again_by_itself() {
        let mut fake = Fake::new(SMALL);
        let (tells, told) = channel();
        fake.check_making(move |asked| {
            tells.send(now()).unwrap();
            match asked {
                1 | 2 => Err(io::Error::other("not made").into()),
                _ => Ok(()),
            }
        });
        fake.append(1, 700).unwrap();
        let records = &fake.records;
        std::thread::scope(|scope| {
            let remover = scope.spawn(|| records.remove_until_stopped(SHORTEST));
            records.remover.set(remover.thread().clone()).unwrap();
            let _stop = Stop(records);
            let wait = || told.recv_timeout(Duration::from_secs(20)).unwrap();
            let times = [(); 4].map(|()| wait());
            assert!(times[2] - times[1] >= Duration::from_millis(100));
            assert!(times[3] - times[2] >= Duration::from_millis(200));
        });
        assert!(told.try_recv().is_err(), "no other try");
        assert!(matches!(*records.making.lock(), Next::Made(_)));
    }

    /// The one made ahead of time waits for the lock. The receiver is told once
    /// it is under way.
    fn held_ahead(
        fake: &mut Fake,
        then: fn() -> Result<(), NotMade>,
    ) -> (std::sync::Arc<AtomicU64>, Arc<Mutex<()>>, Receiver<()>) {
        let (tells, told) = channel();
        let gate = Arc::new(Mutex::new(()));
        // Not a channel: waiting for one would use up a wake of the thread.
        let waits = gate.clone();
        let asked = fake.check_making(move |asked| {
            if asked != 1 {
                return Ok(());
            }
            tells.send(()).unwrap();
            drop(waits.lock());
            then()
        });
        (asked, gate, told)
    }

    /// Who waits for it at the bound gets the room of one that is not made, and
    /// of one that is left only once its file is gone.
    #[test]
    fn a_segment_under_way_has_its_room_from_the_start() {
        type Then = fn() -> Result<(), NotMade>;
        let left: Then = || {
            let header = SegmentHeader {
                region: 64,
                align: 64,
                number: 1 << 32,
                tier_id: [7; 16],
            };
            Err(NotMade {
                cause: io::Error::other("not made"),
                leftover: Some(header),
            })
        };
        let ends: [(Then, bool); 4] = [
            (|| Ok(()), true),
            (|| Err(io::Error::other("not made").into()), true),
            (|| panic!("for the test"), true),
            (left, false),
        ];
        for (n, (then, fits)) in ends.into_iter().enumerate() {
            let mut fake = Fake::new(at_most(2));
            let kept = std::sync::Arc::new(AtomicBool::new(true));
            let keep = kept.clone();
            fake.records.unlink = Box::new(move |_| match keep.load(Relaxed) {
                true => Err(io::Error::other("not removed")),
                false => Ok(()),
            });
            let (_, gate, under_way) = held_ahead(&mut fake, then);
            fake.append(1, 700).unwrap();
            let records = &fake.records;
            let second = std::thread::scope(|scope| {
                let held = gate.lock();
                let maker = scope.spawn(|| records.make_ahead());
                under_way.recv_timeout(Duration::from_secs(20)).unwrap();
                assert_eq!(records.segments.files(), 1);
                assert_eq!(records.room.taken(), 2 * 1024);
                assert!(records.take_room().is_none());
                let waiting = scope.spawn(|| records.append(&record(2, &payload(2, 700))));
                drop(held);
                assert_eq!(maker.join().is_err(), n == 2);
                waiting.join().unwrap()
            });
            assert_eq!(second.is_ok(), fits, "{n}");
            assert_eq!(files_with_room(records), 2, "{n}");
            kept.store(false, Relaxed);
            assert_eq!(fake.append(3, 700).is_ok(), !fits, "{n}");
            assert_eq!(files_with_room(records), 2, "{n}");
        }
    }

    /// Some make segments without [`Records::making`], as only the room keeps
    /// them apart from the appends.
    #[test]
    fn whoever_makes_files_at_once_stays_within_the_bound() {
        const SEGMENTS: u64 = 4;
        let mut fake = Fake::new(at_most(SEGMENTS));
        // Counted by who makes and unlinks them, and not by the store.
        let files = std::sync::Arc::new(AtomicU64::new(0));
        let (made, gone) = (files.clone(), files.clone());
        fake.check_making(move |asked| {
            if asked % 7 == 3 {
                return Err(io::Error::other("not made").into());
            }
            assert!(made.fetch_add(1, Relaxed) < SEGMENTS);
            Ok(())
        });
        let unlink = std::mem::replace(&mut fake.records.unlink, Box::new(|_| Ok(())));
        let tries = AtomicU64::new(0);
        fake.records.unlink = Box::new(move |number| {
            if tries.fetch_add(1, Relaxed) % 5 == 2 {
                return Err(io::Error::other("not removed"));
            }
            gone.fetch_sub(1, Relaxed);
            unlink(number)
        });
        let records = &fake.records;
        let (full, done) = (AtomicU64::new(0), AtomicBool::new(false));
        std::thread::scope(|scope| {
            let _done = Done(&done);
            scope.spawn(|| {
                while !done.load(Relaxed) {
                    records.make_ahead();
                    set_delay(records, Duration::ZERO);
                    records.remove_empty();
                }
            });
            let makers = [(); 3].map(|()| {
                scope.spawn(|| {
                    for _ in 0..500 {
                        match records
                            .take_place()
                            .map(|place| records.make_segment(place))
                        {
                            Some(Ok(segment)) => segment.seal(),
                            Some(Err(e)) => assert_eq!(e.to_string(), "not made"),
                            None => drop(full.fetch_add(1, Relaxed)),
                        }
                    }
                })
            });
            let appends = [0, 1000].map(|first| {
                scope.spawn(move || {
                    for key in first..first + 500 {
                        if let Ok(id) = records.append(&record(key, &payload(key, 700))) {
                            records.release(id, 700);
                        }
                    }
                })
            });
            let ended = makers
                .into_iter()
                .chain(appends)
                .map(|thread| thread.join());
            assert!(ended.collect::<Vec<_>>().iter().all(Result::is_ok));
        });
        assert!(full.into_inner() > 0, "the bound was reached");
        assert_eq!(files_with_room(records) as u64, files.load(Relaxed));
    }

    /// One that has room goes on.
    #[test]
    fn appends_wait_for_the_segment_that_is_under_way() {
        type Then = fn() -> Result<(), NotMade>;
        let ends: [(Then, u64); 2] = [
            (|| Ok(()), 2),
            (|| Err(io::Error::other("not made").into()), 3),
        ];
        for (then, in_all) in ends {
            let mut fake = Fake::new(SMALL);
            let (asked, gate, under_way) = held_ahead(&mut fake, then);
            fake.append(0, 500).unwrap();
            let (records, done) = (&fake.records, &AtomicUsize::new(0));
            let ids = std::thread::scope(|scope| {
                let held = gate.lock();
                scope.spawn(|| records.make_ahead());
                under_way.recv_timeout(Duration::from_secs(20)).unwrap();
                fake.records
                    .append(&record(1, &payload(1, 100)))
                    .expect("it has room");
                let waiting = [2, 3, 4].map(|key| {
                    scope.spawn(move || {
                        let id = records.append(&record(key, &payload(key, 200)));
                        done.fetch_add(1, Relaxed);
                        (id.unwrap(), key)
                    })
                });
                std::thread::sleep(Duration::from_millis(100));
                assert_eq!((done.load(Relaxed), asked.load(Relaxed)), (0, 2));
                let next = records.making.try_lock_for(Duration::from_secs(20));
                let next = next.expect("nobody keeps it");
                assert!(matches!(*next, Next::UnderWay));
                drop(next);
                drop(held);
                waiting.map(|append| append.join().unwrap())
            });
            // They share one.
            assert_eq!(asked.load(Relaxed), in_all);
            for (id, key) in ids {
                assert_eq!(fake.segment(id).0.header().number, 1);
                fake.check(id, key, 200);
            }
        }
    }

    /// Records of 700 bytes have a segment each.
    #[test]
    fn threads_claim_each_segment_once() {
        let mut fake = Fake::new(SMALL);
        let asked = fake.check_making(|asked| match asked % 5 {
            4 => Err(io::Error::other("not made").into()),
            _ => Ok(()),
        });
        let (records, done) = (&fake.records, AtomicBool::new(false));
        let append = |key| {
            loop {
                match records.append(&record(key, &payload(key, 700))) {
                    Ok(id) => return (id, key),
                    Err(e) => assert_eq!(e.to_string(), "not made"),
                }
            }
        };
        let ids: Vec<(ExtentId, u64)> = std::thread::scope(|scope| {
            let _done = Done(&done);
            scope.spawn(|| {
                while !done.load(Relaxed) {
                    records.make_ahead();
                    set_delay(records, Duration::ZERO);
                }
            });
            let threads = [0, 10, 20, 30, 40, 50].map(|first| {
                let keys = first..first + 10;
                scope.spawn(|| keys.map(&append).collect::<Vec<_>>())
            });
            threads.map(|thread| thread.join().unwrap()).concat()
        });
        let number = |&(id, _): &(ExtentId, u64)| fake.segment(id).0.header().number;
        let mut used: Vec<_> = ids.iter().map(number).collect();
        used.sort_unstable();
        used.dedup();
        assert_eq!(used.len(), ids.len());
        let made = fake.numbers().len();
        assert!((ids.len()..=ids.len() + 1).contains(&made), "{made}");
        assert!(asked.load(Relaxed) >= made as u64);
        ids.iter().for_each(|&(id, key)| fake.check(id, key, 700));
    }

    #[test]
    fn a_panic_ahead_of_time_leaves_nobody_waiting() {
        let mut fake = Fake::new(at_most(3));
        let (asked, gate, under_way) = held_ahead(&mut fake, || panic!("for the test"));
        let first = fake.append(1, 700).unwrap();
        let records = &fake.records;
        std::thread::scope(|scope| {
            let held = gate.lock();
            let remover = scope.spawn(|| records.remove_until_stopped(SHORTEST));
            records.remover.set(remover.thread().clone()).unwrap();
            under_way.recv_timeout(Duration::from_secs(20)).unwrap();
            let waiting = scope.spawn(|| records.append(&record(2, &payload(2, 700))));
            std::thread::sleep(Duration::from_millis(50));
            assert!(!waiting.is_finished());
            drop(held);
            assert!(remover.join().is_err());
            waiting.join().unwrap().unwrap();
        });
        fake.records.release(first, 700);
        // The appends remove what is empty once they are at the bound.
        for key in 3..10 {
            let id = fake.append(key, 700).unwrap();
            fake.check(id, key, 700);
            fake.records.release(id, 700);
        }
        assert_eq!(asked.load(Relaxed), 10);
        assert!(files_with_room(records) <= 3);
    }

    /// Also where the file that is left takes the last room.
    #[test]
    fn a_step_that_fails_ahead_of_time_fails_no_append() {
        type Fails = fn(Run);
        let fails: [Fails; 8] = [
            |run| with_failing(["segment create"; 2], run),
            |run| with_failing(["segment write"; 2], run),
            |run| with_failing(["segment sync"; 2], run),
            |run| with_failing(["segment rename"; 2], run),
            |run| with_failing(["segment sync dir"; 2], run),
            |run| with_panic(["segment sync dir"; 2], run),
            |run| with_failing(["segment sync dir", "segment unlink"], run),
            |run| with_panic(["segment sync dir", "segment unlink"], run),
        ];
        for (n, fails) in (0..).zip(fails) {
            let tier = Tier::with_remover(at_most(2), fails);
            let a = tier.append(1, 700).unwrap();
            tier.wait_for_next();
            assert!(matches!(*tier.next(), Next::Failed { .. }), "{n}");
            let left: &[&str] = if n >= 6 { &["seg-1.dat"] } else { &[] };
            assert_eq!(tier.files(), [&["seg-0.dat"], left].concat(), "{n}");
            let files = tier.store.records.room.taken() / 1024;
            assert_eq!(files, 1 + left.len() as u64, "{n}");
            let b = tier.append(2, 700).unwrap();
            for (id, key) in [(a, 1), (b, 2)] {
                assert_eq!(tier.read(id, key, 700).unwrap(), payload(key, 700));
            }
            // A number that failed is not used again.
            let files = tier.files();
            assert_eq!(files.len(), 2, "{n}: {files:?}");
            assert!(!files.contains(&"seg-1.dat".into()), "{n}: {files:?}");
            tier.store.durable(&[a, b]).wait().unwrap();
        }
    }

    /// A start that recovers is to unlink it, which is done by hand here.
    #[test]
    fn a_store_that_stops_leaves_the_segment_it_did_not_use() {
        let tier = Tier::new(SMALL);
        assert!(tier.files().is_empty() && matches!(*tier.next(), Next::None));
        tier.append(1, 10).unwrap();
        tier.wait_for_next();
        let Tier { path, store } = tier;
        drop(store);
        assert_eq!(file_names(path.path()), ["seg-0.dat", "seg-1.dat"]);
        let left = std::fs::read(path.path().join("seg-1.dat")).unwrap();
        assert_eq!(left.len(), 64);
        assert_eq!(SegmentHeader::decode(&left).unwrap().number, 1);
        let refused = TierDir::open(path.path()).err().unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::Unsupported);

        for name in file_names(path.path()) {
            std::fs::remove_file(path.path().join(name)).unwrap();
        }
        let dir = TierDir::open(path.path()).unwrap();
        let store = DiskStore::new(dir, SMALL, |_| true).unwrap();
        let tier = Tier { path, store };
        tier.append(1, 10).unwrap();
        assert_eq!(tier.files(), ["seg-1024.dat"]);
    }

    #[test]
    fn a_store_stops_once_the_segment_under_way_is_made() {
        let mut fake = Fake::new(SMALL);
        let (asked, gate, under_way) = held_ahead(&mut fake, || Ok(()));
        let records = &fake.records;
        std::thread::scope(|scope| {
            let held = gate.lock();
            let remover = scope.spawn(|| records.remove_until_stopped(SHORTEST));
            records.remover.set(remover.thread().clone()).unwrap();
            fake.records.append(&record(1, &payload(1, 700))).unwrap();
            under_way.recv_timeout(Duration::from_secs(20)).unwrap();
            // As a store that is dropped does.
            drop(Stop(records));
            std::thread::sleep(Duration::from_millis(50));
            assert!(!remover.is_finished());
            drop(held);
            remover.join().unwrap();
        });
        assert_eq!(asked.load(Relaxed), 2);
        assert_eq!(files_with_room(records), 2);
        *records.making.lock() = Next::Wanted;
        assert_eq!(records.make_ahead(), None);
        assert_eq!(asked.load(Relaxed), 2, "none once it stops");
    }

    /// The bound is far off: the device is what is full.
    #[test]
    fn a_full_device_gets_back_the_segment_in_use_once_that_is_empty() {
        let files = std::sync::Arc::new(AtomicUsize::new(0));
        let tries = std::sync::Arc::new(AtomicU64::new(0));
        let (made, tried, removed) = (files.clone(), tries.clone(), files.clone());
        let make = move || {
            let header = SegmentHeader {
                region: 64,
                align: 64,
                number: tried.fetch_add(1, Relaxed),
                tier_id: [7; 16],
            };
            if made.load(Relaxed) == 1 {
                return Err(io::Error::from(StorageFull).into());
            }
            made.store(1, Relaxed);
            Ok((header, tempfile::tempfile()?))
        };
        let unlink = move |_| {
            removed.store(0, Relaxed);
            Ok(())
        };
        let records = Few::new(SMALL, Box::new(|_| true), Box::new(make), Box::new(unlink));
        let (records, _events) = records.unwrap();
        let append = |key| records.append(&record(key, &payload(key, 700)));
        for round in 0..3 {
            let before = tries.load(Relaxed);
            let id = append(round).unwrap();
            assert_eq!(kind(append(9)), StorageFull);
            assert_eq!(kind(append(9)), StorageFull);
            assert_eq!(tries.load(Relaxed) - before, if round == 0 { 5 } else { 6 });
            let read = records.read_now(records.pin(id, expect(round, 700)));
            assert_eq!(*read.unwrap(), payload(round, 700)[..]);
            records.release(id, 700);
        }
        assert_eq!(records.segments.files(), 1);
    }

    /// Against the store that keeps its records in memory: the same payloads,
    /// errors and figures, whatever is pinned, reused or written meanwhile.
    #[test]
    fn it_does_what_the_memory_store_does() {
        for seed in 0..100 {
            let mut rng = StdRng::seed_from_u64(seed);
            let options = Options {
                spare_files: seed as usize % 4,
                ..SMALL
            };
            let (fake, memory) = (Fake::new(options), MemoryStore::new(1, 1 << 30));
            let mut kept: Vec<(ExtentId, ExtentId, u64, u32)> = Vec::new();
            let mut pins = Vec::new();
            for key in 0..400 {
                let filling = if key / 100 % 2 == 0 { 0.6 } else { 0.3 };
                if rng.gen_bool(filling) && kept.len() < 63 {
                    let len = match rng.gen_range(0..10) {
                        0 => 0,
                        1 => MAX,
                        2 | 3 => rng.gen_range(0..=MAX),
                        _ => rng.gen_range(0..100),
                    };
                    let bytes = payload(key, len);
                    let id = fake.records.append(&record(key, &bytes)).unwrap();
                    let other = memory.append(record(key, &bytes)).unwrap();
                    kept.push((id, other, key, len));
                } else if !kept.is_empty() {
                    let at = rng.gen_range(0..kept.len());
                    let (id, other, key, len) = kept[at];
                    let mut expect = expect(key, len);
                    if rng.gen_bool(0.1) {
                        expect.len = rng.gen_range(0..=MAX);
                    }
                    let both = (fake.records.pin(id, expect), memory.pin(other, expect));
                    pins.push(both);
                    if rng.gen_bool(0.6) {
                        kept.swap_remove(at);
                        fake.records.release(id, len);
                        memory.release(other, len);
                    }
                }
                while pins.len() > rng.gen_range(0..8) {
                    let (pin, other) = pins.swap_remove(rng.gen_range(0..pins.len()));
                    let found = fake.records.read_now(pin).map(|buf| buf.to_vec());
                    let expected = memory.read_now(other, now()).map(|buf| buf.to_vec());
                    let kinds = |result: io::Result<_>| result.map_err(|e| e.kind());
                    assert_eq!(kinds(found), kinds(expected), "seed {seed}, key {key}");
                }
                if rng.gen_bool(0.2) {
                    fake.records.table.shrink();
                    fake.records.remove_empty();
                }
                let (stats, expected) = (fake.records.stats(), memory.stats());
                assert_eq!(
                    (stats.records, stats.live_bytes),
                    (expected.records, expected.live_bytes)
                );
                assert_eq!(
                    stats.disk_bytes,
                    fake.file_bytes(),
                    "seed {seed}, key {key}"
                );
                assert_eq!(files_with_room(&fake.records), fake.numbers().len());
            }
            pins.clear();
            for (id, _, key, len) in kept {
                fake.check(id, key, len);
                fake.records.release(id, len);
            }
            // Those that are kept go with the last segments.
            fake.records.use_segment(None);
            fake.records.remove_empty();
            assert!(fake.numbers().len() <= options.spare_files, "seed {seed}");
            fake.records.segments.drop_spares(|number| {
                fake.files.lock().remove(&number).expect("it is there");
            });
            fake.check_empty();
        }
    }

    /// Threads append, pin, read and release, each its own records, on a disk
    /// that is full at times. A pin is read after its record's release too.
    #[test]
    fn threads_share_a_store() {
        for spare_files in [0, 2] {
            share_a_store(spare_files);
        }
    }

    fn share_a_store(spare_files: usize) {
        const SEGMENTS: u64 = 8;
        let options = Options {
            segment_len: 16 << 10,
            batch_len: 1 << 10,
            most_disk_bytes: SEGMENTS * (16 << 10),
            spare_files,
            ..SMALL
        };
        let tier = Tier::new(options);
        let (full, done) = (AtomicUsize::new(0), AtomicBool::new(false));
        std::thread::scope(|scope| {
            let watch = scope.spawn(|| {
                while !done.load(Relaxed) {
                    assert!(tier.store.records.segments.files() as u64 <= SEGMENTS);
                    assert!(tier.store.stats().disk_bytes <= options.most_disk_bytes);
                }
            });
            let workers: Vec<_> = (0..8u64)
                .map(|thread| {
                    let (tier, full) = (&tier, &full);
                    scope.spawn(move || {
                        let mut rng = StdRng::seed_from_u64(thread);
                        let (mut kept, mut pins) = (Vec::new(), Vec::new());
                        for step in 0..3000 {
                            let keep = if step / 500 % 2 == 0 { 400 } else { 5 };
                            if kept.len() < keep && rng.gen_bool(0.7) {
                                let key = thread << 32 | step;
                                let len = rng.gen_range(0..300);
                                match tier.append(key, len) {
                                    Ok(id) => kept.push((id, key, len)),
                                    Err(e) => {
                                        assert_eq!(e.kind(), StorageFull);
                                        full.fetch_add(1, Relaxed);
                                    }
                                }
                            }
                            if kept.is_empty() {
                                continue;
                            }
                            let at = rng.gen_range(0..kept.len());
                            let (id, key, len) = kept[at];
                            pins.push((tier.store.pin(id, expect(key, len)), key, len));
                            if kept.len() >= keep || rng.gen_bool(0.3) {
                                kept.swap_remove(at);
                                tier.store.release(id, len);
                            }
                            if pins.len() > 3 {
                                let (pin, key, len) = pins.swap_remove(rng.gen_range(0..4));
                                let read = tier.store.read_now(pin, now()).unwrap();
                                assert_eq!(*read, payload(key, len));
                            }
                        }
                        for (id, _, len) in kept {
                            tier.store.release(id, len);
                        }
                    })
                })
                .collect();
            let ended: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
            done.store(true, Relaxed);
            watch.join().unwrap();
            assert!(ended.iter().all(Result::is_ok));
        });
        assert!(full.into_inner() > 0, "the disk was full at times");
        let stats = tier.store.stats();
        assert_eq!((stats.records, stats.live_bytes), (0, 0));
        tier.store.records.use_segment(None);
        let until = now() + Duration::from_secs(20);
        while tier.files().len() > spare_files {
            assert!(now() < until, "{:?}", tier.files());
            std::thread::sleep(Duration::from_millis(2));
        }
        tier.wait_for_next();
        if spare_files > 0 {
            let left = tier.store.stats().disk_bytes;
            assert!(left <= (spare_files as u64 + 1) * (16 << 10), "{left}");
            return;
        }
        // The one made ahead of time. A file counts until it is closed, which is
        // after its name went.
        let until = now() + Duration::from_secs(20);
        while tier.store.stats().disk_bytes != 64 {
            assert!(now() < until, "{:?}", tier.store.stats());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// What the engine calls with a shard locked waits for no append, though
    /// that waits for the disk.
    #[test]
    fn a_pin_and_a_release_wait_for_no_append() {
        let fake = Fake::new(SMALL);
        let ids = [1, 2].map(|key| fake.append(key, 700).unwrap());
        let _making = fake.records.making.lock();
        let _removing = fake.records.removing.lock();
        let _open = fake.records.open.lock();
        for (id, key) in ids.into_iter().zip(1..) {
            let pinned = fake.pin(id, key, 700);
            fake.records.release(id, 700);
            assert_eq!(*fake.records.read_now(pinned).unwrap(), payload(key, 700));
        }
        assert_eq!(fake.records.stats().records, 0);
    }

    #[test]
    fn limits_too_low_for_the_longest_record_are_refused() {
        let dirs = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let store = |at: usize, bytes| {
            let reads = ReadLimits {
                bytes,
                ..SMALL.reads
            };
            let options = Options { reads, ..SMALL };
            DiskStore::new(TierDir::create(dirs[at].path())?, options, |_| true)
        };
        assert_eq!(kind(store(0, u64::from(MAX) + 31)), InvalidInput);
        let store = store(1, u64::from(MAX) + 32).unwrap();
        let id = store.append(record(1, &payload(1, MAX))).unwrap();
        let read = store.read_now(store.pin(id, expect(1, MAX)), now());
        assert_eq!(*read.unwrap(), payload(1, MAX));
        for longer in [MAX + 1, u32::MAX] {
            let read = store.read_now(store.pin(id, expect(1, longer)), now());
            assert_eq!(kind(read), InvalidData);
        }
    }

    /// Whichever thread is refused, the others have ended when the error is
    /// returned, and have let go of the directory.
    #[test]
    fn a_thread_that_cannot_start_leaves_none_behind() {
        use std::sync::atomic::Ordering::SeqCst;
        let path = tempfile::tempdir().unwrap();
        drop(TierDir::create(path.path()).unwrap());
        let all = 2 + SMALL.reads.threads + 1;
        for refused in 0..=all {
            let (asked, running) = (AtomicUsize::new(0), Arc::new(AtomicUsize::new(0)));
            let start = |name: &str, run: Run| {
                let started = asked.fetch_add(1, SeqCst);
                if started == refused {
                    return Err(io::Error::other("refused"));
                }
                running.fetch_add(1, SeqCst);
                let running = running.clone();
                let run = move || {
                    run();
                    // For a thread that nobody joins to be seen: the later it was
                    // started, the longer it outlives those that are joined.
                    std::thread::sleep(Duration::from_millis(10 + 5 * started as u64));
                    running.fetch_sub(1, SeqCst);
                };
                spawn(name, Box::new(run))
            };
            let dir = TierDir::open(path.path()).unwrap();
            let store = DiskStore::start(dir, SMALL, |_| true, start);
            if refused < all {
                assert_eq!(store.err().unwrap().to_string(), "refused");
                assert_eq!(asked.into_inner(), refused + 1);
            } else {
                assert_eq!(running.load(SeqCst), all);
                drop(store.unwrap());
            }
            assert_eq!(running.load(SeqCst), 0, "{refused}");
        }
    }

    /// All are of one segment. Its file goes once the reads that were accepted
    /// are done, though the answers of the refused are still held.
    #[test]
    fn a_refused_read_does_not_keep_its_segment() {
        use crate::memory_use::peak_during;
        let reads = ReadLimits {
            threads: 1,
            admitted: 1,
            waiting: 3,
            ..SMALL.reads
        };
        let (tier, stuck) = Tier::stuck(Options { reads, ..SMALL });
        let [id, _] = [1, 2].map(|key| tier.append(key, 700).unwrap());
        let pin = || tier.store.pin(id, expect(1, 700));
        let ask = || tier.store.read(pin(), now() + Duration::from_secs(60));
        let (segment, _) = tier.store.records.hold(id).unwrap();
        let before = Arc::strong_count(&segment);
        let accepted = [(); 4].map(|()| ask());
        let mut refused = Vec::new();
        for n in 1..=100 {
            refused.push(ask());
            assert_eq!(Arc::strong_count(&segment), before + accepted.len());
            let stats = tier.store.stats();
            assert_eq!((stats.reads_in_flight, stats.reads_refused), (1, n));
        }
        let (_, peak) = peak_during(|| (0..1000).for_each(|_| drop(ask())));
        assert!(peak.unwrap_or(0) < 700, "no record, and nothing adds up");
        let in_place = tier.store.read_now(pin(), now() + Duration::from_secs(60));
        assert_eq!(kind(in_place), io::ErrorKind::WouldBlock);
        assert_eq!(Arc::strong_count(&segment), before + accepted.len());

        drop(segment);
        tier.store.release(id, 700);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(tier.files(), ["seg-0.dat", "seg-1.dat"]);
        drop(stuck);
        for read in accepted {
            assert_eq!(*read.wait().unwrap(), payload(1, 700));
        }
        tier.wait_for_files(&["seg-1.dat"]);
        for read in &mut refused {
            let error = answer(read).expect("it is answered").unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        }
        let stats = tier.store.stats();
        assert_eq!((stats.reads_in_flight, stats.reads_refused), (0, 1101));
    }

    /// What a read may take at once is counted by the length of its record.
    #[test]
    fn a_read_allocates_no_more_than_is_counted_for_it() {
        use crate::memory_use::peak_during;
        let fake = Fake::new(Options {
            segment_len: 1 << 20,
            batch_len: 1 << 20,
            ..SMALL
        });
        let ids = [0, 1000, 500_000].map(|len| (fake.append(1, len).unwrap(), len));
        for written in [false, true] {
            if written {
                fake.take_batch().write().unwrap();
            }
            for (id, len) in ids {
                let pinned = fake.pin(id, 1, len);
                let (buf, peak) = peak_during(|| read(&pinned).unwrap());
                assert_eq!(*buf, payload(1, len));
                // `None` on a thread with no counter of its own.
                if let Some(peak) = peak {
                    let counted = pinned.record_len().unwrap() as isize;
                    let boxed = size_of::<Payload>() as isize;
                    assert!((counted..=counted + boxed).contains(&peak), "{peak}");
                }
            }
        }
    }

    /// A snapshot holds one for each key on disk, for as long as it takes.
    #[test]
    fn a_pin_takes_no_more_than_its_size() {
        use crate::memory_use::peak_during;
        assert!(size_of::<Pinned>() <= 32);
        let tier = Tier::new(SMALL);
        let ids = [1, 2, 3].map(|key| (tier.append(key, 700).unwrap(), key));
        let mut pins = Vec::with_capacity(3000);
        let (_, peak) = peak_during(|| {
            for _ in 0..1000 {
                pins.extend(ids.map(|(id, key)| tier.store.pin(id, expect(key, 700))));
            }
        });
        assert_eq!(peak.unwrap_or(0), 0);
        assert_eq!(tier.store.stats().reads_in_flight, 0);
        for (id, _) in ids {
            tier.store.release(id, 700);
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(tier.files().len(), 3);
        drop(pins);
        tier.wait_for_files(&["seg-2.dat"]);
    }

    #[test]
    fn a_damaged_record_harms_no_other_read() {
        let tier = Tier::new(SMALL);
        let ids = [1, 2, 3].map(|key| (key, tier.append(key, 100).unwrap()));
        tier.store.durable(&ids.map(|(_, id)| id)).wait().unwrap();
        let file = File::options()
            .write(true)
            .open(tier.path.path().join("seg-0.dat"))
            .unwrap();
        let (_, second) = tier.store.records.hold(ids[1].1).unwrap();
        file.write_all_at(b"damage", u64::from(second) + 60)
            .unwrap();
        let reads = ids.map(|(key, id)| {
            let pinned = tier.store.pin(id, expect(key, 100));
            (key, tier.store.read(pinned, now() + Duration::from_secs(5)))
        });
        for (key, read) in reads {
            match key {
                2 => assert_eq!(kind(read.wait()), InvalidData),
                _ => assert_eq!(*read.wait().unwrap(), payload(key, 100)),
            }
        }
        assert_eq!(tier.store.stats().reads_in_flight, 0);
    }

    /// A snapshot pins every record, and reads 32 at a time with a minute to
    /// be admitted. Meanwhile the records are released, their ids name others,
    /// and commands and a sweep of 64 values read beside it.
    #[test]
    fn a_snapshot_reads_what_it_pinned_beside_commands() {
        const RECORDS: u64 = 300;
        let limits = ReadLimits {
            threads: 6,
            admitted: 4,
            bytes: 4096,
            ..SMALL.reads
        };
        let tier = Tier::new(Options {
            segment_len: 4096,
            reads: limits,
            ..SMALL
        });
        let len = |key: u64| (key * 37 % 900) as u32;
        let ids: Vec<_> = (0..RECORDS)
            .map(|key| tier.append(key, len(key)).unwrap())
            .collect();
        let mut pins: Vec<_> = (0..)
            .zip(&ids)
            .map(|(key, &id)| (key, tier.store.pin(id, expect(key, len(key)))))
            .collect();
        for (key, &id) in (0..).zip(&ids) {
            tier.store.release(id, len(key));
        }
        let held = tier.files();
        let done = AtomicBool::new(false);
        let (reused, most) = (AtomicUsize::new(0), AtomicU64::new(0));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Relaxed) {
                    most.fetch_max(tier.store.stats().reads_in_flight, Relaxed);
                }
            });
            let others = [(1, 100), (1, 100), (1, 100), (64, 4)].map(|(together, rounds)| {
                let (tier, ids, reused) = (&tier, &ids, &reused);
                scope.spawn(move || {
                    for round in 0..rounds {
                        let kept: Vec<_> = (0..together)
                            .map(|n| (RECORDS + round * together + n, 200))
                            .map(|(key, len)| (tier.append(key, len).unwrap(), key, len))
                            .collect();
                        let reads = kept.iter().map(|&(id, key, len)| {
                            let pinned = tier.store.pin(id, expect(key, len));
                            tier.store.read(pinned, now() + Duration::from_secs(5))
                        });
                        let reads: Vec<_> = reads.collect();
                        for (read, (id, key, len)) in reads.into_iter().zip(kept) {
                            tier.store.release(id, len);
                            assert_eq!(*read.wait().unwrap(), payload(key, len));
                            reused.fetch_add(ids.contains(&id).into(), Relaxed);
                        }
                    }
                })
            });
            let _done = Done(&done);
            assert!(held.iter().all(|file| tier.files().contains(file)));
            while !pins.is_empty() {
                let some = pins.split_off(pins.len().saturating_sub(32));
                let reads = some.into_iter().map(|(key, pinned)| {
                    let read = tier.store.read(pinned, now() + Duration::from_secs(60));
                    (key, read)
                });
                for (key, read) in reads.collect::<Vec<_>>() {
                    assert_eq!(*read.wait().unwrap(), payload(key, len(key)));
                }
            }
            for other in others {
                other.join().unwrap();
            }
        });
        assert_ne!(
            reused.into_inner(),
            0,
            "else this shows less than it should"
        );
        assert!((1..=4).contains(&most.into_inner()));
        let stats = tier.store.stats();
        assert_eq!((stats.records, stats.reads_in_flight), (0, 0));
        tier.store.records.use_segment(None);
        tier.wait_for_files(&[]);
    }

    #[test]
    fn every_read_is_answered_when_the_store_stops() {
        let reads = ReadLimits {
            threads: 1,
            admitted: 1,
            ..SMALL.reads
        };
        let Tier { path: _path, store } = Tier::new(Options { reads, ..SMALL });
        let id = store.append(record(1, &payload(1, 700))).unwrap();
        let mut asked: Vec<_> = (0..500)
            .map(|_| store.pin(id, expect(1, 700)))
            .map(|pinned| store.read(pinned, now() + Duration::from_secs(60)))
            .collect();
        drop(store);
        for asked in &mut asked {
            match answer(asked).expect("it is answered") {
                Ok(read) => assert_eq!(*read, payload(1, 700)),
                Err(e) => assert_eq!(e.kind(), io::ErrorKind::BrokenPipe),
            }
        }
    }

    #[test]
    fn a_release_allocates_nothing() {
        use crate::memory_use::peak_during;
        let tier = Tier::new(SMALL);
        let ids: Vec<_> = (0..40).map(|key| tier.append(key, 200).unwrap()).collect();
        let (_, peak) = peak_during(|| ids.iter().for_each(|&id| tier.store.release(id, 200)));
        // `None` on a thread with no counter of its own.
        assert_eq!(peak.unwrap_or(0), 0);
        assert_eq!(tier.store.stats().records, 0);
    }

    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "for a record released"))]
    fn a_request_for_no_record_is_an_error() {
        let fake = Fake::new(SMALL);
        let asked = answer(&mut fake.records.durable(&[ExtentId(5)]));
        assert_eq!(kind(asked.unwrap()), InvalidData);
    }

    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "released twice"))]
    fn a_second_release_changes_nothing() {
        let fake = Fake::new(SMALL);
        let ids = [1, 2].map(|key| fake.append(key, 50).unwrap());
        fake.records.release(ids[0], 50);
        let before = fake.records.stats();
        fake.records.release(ids[0], 50);
        assert_eq!(fake.records.stats(), before);
        fake.check(ids[1], 2, 50);
    }

    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "a record that was released")
    )]
    fn a_pin_of_no_record_reads_an_error() {
        let fake = Fake::new(SMALL);
        let pinned = fake.pin(ExtentId(5), 1, 50);
        assert_eq!(kind(fake.records.read_now(pinned)), InvalidData);
    }

    /// During a start, or the load of a full sync: as far as the filesystem has
    /// room, with what the files may grow to and a reserve left.
    #[test]
    fn a_load_takes_what_the_filesystem_has() {
        let mut fake = Fake::new(at_most(1));
        let free = std::sync::Arc::new(AtomicU64::new(u64::MAX));
        let left = free.clone();
        fake.records.free_bytes = Box::new(move || Ok(left.load(Relaxed)));
        fake.append(1, 700).unwrap();
        assert_eq!(kind(fake.append(2, 700)), StorageFull);
        fake.records.room.set_loading(true);
        fake.append(3, 700).unwrap();
        fake.append(4, 700).unwrap();
        // The append that finds the third full writes its batch all the same.
        free.store(0, Relaxed);
        assert_eq!(kind(fake.append(5, 700)), StorageFull);
        let grows = fake.records.room.to_grow();
        assert_eq!(grows, 3 * 1024 - fake.file_bytes());
        let needed = 1024 + grows + 1024 + Manifest::len(4) as u64;
        free.store(needed - 1, Relaxed);
        assert_eq!(kind(fake.append(5, 700)), StorageFull);
        free.store(needed, Relaxed);
        fake.append(5, 700).unwrap();
        fake.records.room.set_loading(false);
        free.store(u64::MAX, Relaxed);
        assert_eq!(kind(fake.append(6, 700)), StorageFull);
        fake.records.room.set_loading(true);
        fake.records.free_bytes = Box::new(|| Err(io::Error::other("not known")));
        assert_eq!(kind(fake.append(6, 700)), StorageFull);
    }

    /// The manifest that room is kept for names every segment, also those that are
    /// shorter than a new one.
    #[test]
    fn a_load_keeps_room_for_a_manifest_of_many_short_segments() {
        const SHORT: u32 = 128;
        let mut fake = Fake::new(at_most(1));
        let room = fake.records.room.clone();
        let found = [(); 1000].map(|()| {
            let charge = Charge::always(&room, SHORT);
            charge.set_len(SHORT);
            charge
        });
        room.set_loading(true);
        let free = std::sync::Arc::new(AtomicU64::new(0));
        let left = free.clone();
        fake.records.free_bytes = Box::new(move || Ok(left.load(Relaxed)));
        let needed = 1024 + 1024 + Manifest::len(found.len() + 1) as u64;
        free.store(needed - 1, Relaxed);
        assert_eq!(kind(fake.append(1, 700)), StorageFull);
        free.store(needed, Relaxed);
        fake.append(1, 700).unwrap();
    }
}

/// Appends, pins, reads and releases, in every order their threads can run in,
/// with files that are written and read:
///
/// `RUSTFLAGS="--cfg kividb_loom" cargo test --release --lib tier::disk`
#[cfg(all(test, kividb_loom))]
pub(super) mod loom_tests {
    use super::*;
    use crate::tier::identity::tests::with_failing;
    use crate::tier::sync::before_file_access;
    use loom::thread;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicU64, AtomicUsize};
    use std::task::{Context, Poll, Wake, Waker};

    const LEN: u32 = 32;

    /// Three ids, and two files.
    type Few = Records<4, 1, 1>;

    fn explore(
        preemptions: Option<usize>,
        records: u32,
        run: impl Fn(Arc<Few>, Receiver<Event>) + Send + Sync + 'static,
    ) {
        explore_any(preemptions, records, None, run);
    }

    /// Runs `run` with a store whose records are a batch each, and whose
    /// segments have this many. The segment asked for after `fails` others is
    /// not made.
    fn explore_any<const A: usize, const B: usize, const C: usize>(
        preemptions: Option<usize>,
        records: u32,
        fails: Option<u64>,
        run: impl Fn(Arc<Records<A, B, C>>, Receiver<Event>) + Send + Sync + 'static,
    ) {
        explore_spares(preemptions, records, fails, 0, run);
    }

    /// With so many files of empty segments kept for others.
    fn explore_spares<const A: usize, const B: usize, const C: usize>(
        preemptions: Option<usize>,
        records: u32,
        fails: Option<u64>,
        spare_files: usize,
        run: impl Fn(Arc<Records<A, B, C>>, Receiver<Event>) + Send + Sync + 'static,
    ) {
        // Written over in each run, by segments that have other numbers: a
        // record of an earlier run is not taken for one of this.
        let files = std::sync::Arc::new([(); 2].map(|()| tempfile::tempfile().unwrap()));
        let numbers = std::sync::Arc::new(AtomicU64::new(0));
        let options = Options {
            segment_len: 64 * (records + 1),
            batch_len: 64,
            align: 64,
            spare_files,
            ..Options::new(2 * 64 * u64::from(records + 1))
        };
        let mut model = loom::model::Builder::new();
        model.preemption_bound = preemptions;
        model.max_branches = 10_000;
        model.check(move || {
            let (files, numbers) = (files.clone(), numbers.clone());
            let (asked, made) = (AtomicU64::new(0), AtomicUsize::new(0));
            let next_used = numbers.clone();
            let reuse = move |_, _: &File| {
                before_file_access();
                Ok(SegmentHeader {
                    region: 64,
                    align: 64,
                    number: next_used.fetch_add(1, Relaxed),
                    tier_id: [0; 16],
                })
            };
            let make = move || {
                if Some(asked.fetch_add(1, Relaxed)) == fails {
                    return Err(io::Error::other("not made").into());
                }
                let number = numbers.fetch_add(1, Relaxed);
                let header = SegmentHeader {
                    region: 64,
                    align: 64,
                    number,
                    tier_id: [0; 16],
                };
                let file = made.fetch_add(1, Relaxed) % 2;
                Ok((header, files[file].try_clone()?))
            };
            let records = Records::new(
                options,
                Box::new(|_| true),
                Box::new(make),
                Box::new(|_| Ok(())),
            );
            let (mut records, events) = records.unwrap();
            records.reuse = Box::new(reuse);
            run(Arc::new(records), events);
        });
    }

    fn append<const A: usize, const B: usize, const C: usize>(
        records: &Records<A, B, C>,
        key: u8,
    ) -> io::Result<ExtentId> {
        records.append(&Record {
            key_hash: key.into(),
            db: 0,
            kind: 0,
            payload: &[key; LEN as usize],
        })
    }

    fn pin(records: &Few, id: ExtentId, key: u8) -> Pinned {
        let expect = Expect {
            key_hash: key.into(),
            db: 0,
            len: LEN,
        };
        records.pin(id, expect)
    }

    fn check(records: &Few, pinned: Pinned, key: u8) {
        assert_eq!(*records.read_now(pinned).unwrap(), [key; LEN as usize]);
    }

    /// How many files there are, each with its room, once no thread runs.
    fn files(records: &Few) -> u64 {
        let files = records.segments.files() as u64;
        let taken = files * u64::from(records.segment_len);
        assert_eq!(records.room.taken(), taken);
        files
    }

    /// The thread that removes is at rest, or on its way there or back. Were a
    /// wake lost, the chunk would stay and this would never end.
    #[test]
    fn a_release_has_the_thread_that_removes_return_a_chunk() {
        explore_any::<2, 1, 3>(Some(2), 1, None, |records, _events| {
            let take = || {
                let id = records.table.take(|_| true).unwrap();
                id.place(Place::new(9, 0).unwrap())
            };
            take();
            let id = append(&records, 1).unwrap();
            for id in [(); 3].map(|()| take()) {
                records.table.release(id).unwrap();
            }
            let three = records.table.bytes();
            let remover = {
                let records = records.clone();
                thread::spawn(move || records.remove_until_stopped(Duration::ZERO))
            };
            records.remover.set(remover.thread().clone()).unwrap();
            records.release(id, LEN);
            while records.table.bytes() == three {
                thread::yield_now();
            }
            records.stopped.store(true, Relaxed);
            records.wake_remover();
            remover.join().unwrap();
        });
    }

    /// As its batch goes from memory to the file.
    #[test]
    fn a_record_is_found_while_its_batch_is_written() {
        explore(None, 2, |records, _events| {
            let first = append(&records, 1).unwrap();
            let writer = {
                let records = records.clone();
                thread::spawn(move || append(&records, 2).unwrap())
            };
            check(&records, pin(&records, first, 1), 1);
            let second = writer.join().unwrap();
            check(&records, pin(&records, first, 1), 1);
            check(&records, pin(&records, second, 2), 2);
        });
    }

    /// The id goes to another record, and the segment is empty, written and
    /// looked at by who removes it, while the pin is read.
    #[test]
    fn a_pin_reads_its_record_whatever_becomes_of_the_id() {
        explore(Some(3), 1, |records, _events| {
            let id = append(&records, 1).unwrap();
            let pinned = pin(&records, id, 1);
            let other = {
                let records = records.clone();
                thread::spawn(move || {
                    records.release(id, LEN);
                    append(&records, 2).unwrap()
                })
            };
            let remover = {
                let records = records.clone();
                thread::spawn(move || records.remove_empty())
            };
            check(&records, pinned, 1);
            let next = other.join().unwrap();
            remover.join().unwrap();
            check(&records, pin(&records, next, 2), 2);
            assert!(records.remove_empty());
            assert_eq!(files(&records), 1);
        });
    }

    /// The last record goes while an append writes its batch: the segment is
    /// removed after both, once.
    #[test]
    fn a_segment_goes_after_its_last_release_and_its_last_write() {
        explore(Some(3), 1, |records, _events| {
            let id = append(&records, 1).unwrap();
            let writer = {
                let records = records.clone();
                thread::spawn(move || append(&records, 2).unwrap())
            };
            let remover = {
                let records = records.clone();
                thread::spawn(move || records.remove_empty())
            };
            records.release(id, LEN);
            let kept = writer.join().unwrap();
            remover.join().unwrap();
            assert!(records.remove_empty());
            assert_eq!(files(&records), 1);
            check(&records, pin(&records, kept, 2), 2);
            assert_eq!(records.stats().records, 1);
        });
    }

    /// Room for one more: one append has it, and the other leaves nothing.
    #[test]
    fn two_appends_do_not_share_the_last_room() {
        explore(Some(3), 1, |records, _events| {
            append(&records, 1).unwrap();
            let other = {
                let records = records.clone();
                thread::spawn(move || append(&records, 2))
            };
            let mine = append(&records, 3);
            let (id, key, error) = match (mine, other.join().unwrap()) {
                (Ok(id), Err(e)) => (id, 3, e),
                (Err(e), Ok(id)) => (id, 2, e),
                both => panic!("{both:?}"),
            };
            assert_eq!(error.kind(), io::ErrorKind::StorageFull);
            assert_eq!(files(&records), 2);
            check(&records, pin(&records, id, key), key);
            assert_eq!(records.stats().records, 2);
            records.release(ExtentId(1), LEN);
            records.release(id, LEN);
            append(&records, 4).unwrap();
        });
    }

    #[test]
    fn an_append_makes_none_beside_one_made_ahead_of_time() {
        explore(Some(3), 1, |records, _events| {
            let first = append(&records, 1).unwrap();
            let maker = {
                let records = records.clone();
                thread::spawn(move || records.make_ahead())
            };
            let second = append(&records, 2).unwrap();
            maker.join().unwrap();
            assert_eq!(files(&records), 2);
            check(&records, pin(&records, first, 1), 1);
            check(&records, pin(&records, second, 2), 2);
            let full = append(&records, 3).unwrap_err();
            assert_eq!(full.kind(), io::ErrorKind::StorageFull);
        });
    }

    #[test]
    fn two_appends_do_not_share_the_segment_made_ahead_of_time() {
        explore(Some(3), 1, |records, _events| {
            append(&records, 1).unwrap();
            records.make_ahead();
            assert_eq!(files(&records), 2);
            let other = {
                let records = records.clone();
                thread::spawn(move || append(&records, 2))
            };
            let mine = append(&records, 3);
            let (id, key) = match (mine, other.join().unwrap()) {
                (Ok(id), Err(_)) => (id, 3),
                (Err(_), Ok(id)) => (id, 2),
                both => panic!("{both:?}"),
            };
            assert_eq!(files(&records), 2);
            check(&records, pin(&records, id, key), key);
        });
    }

    #[test]
    fn a_removal_leaves_room_for_one_segment() {
        explore(Some(2), 1, |records, _events| {
            let first = append(&records, 1).unwrap();
            let thread = {
                let records = records.clone();
                thread::spawn(move || {
                    records.make_ahead();
                    records.remove_empty();
                    records.make_ahead();
                    assert!(records.segments.files() <= 2);
                })
            };
            let second = append(&records, 2).unwrap();
            records.release(first, LEN);
            thread.join().unwrap();
            assert!(files(&records) <= 2);
            check(&records, pin(&records, second, 2), 2);
            records.remove_empty();
            append(&records, 3).unwrap();
        });
    }

    /// Only the room keeps them apart: the other does not take `making`.
    #[test]
    fn who_else_makes_a_segment_does_not_share_the_last_room() {
        explore(Some(3), 1, |records, _events| {
            append(&records, 1).unwrap();
            let other = {
                let records = records.clone();
                thread::spawn(move || {
                    let place = records.take_place()?;
                    Some(records.make_segment(place).unwrap())
                })
            };
            let mine = append(&records, 2);
            let other = other.join().unwrap();
            assert!(mine.is_ok() != other.is_some());
            assert_eq!(files(&records), 2);
        });
    }

    /// The thread that removes finds the segment empty, and an append needs a file,
    /// while somebody reads what was in it: by a pin, or by the link of a capture,
    /// which has the file and not the segment.
    #[test]
    fn a_file_is_used_again_only_once_nobody_reads_it() {
        for captured in [false, true] {
            explore_spares(Some(3), 1, None, 1, move |records: Arc<Few>, _events| {
                let id = append(&records, 1).unwrap();
                records.use_segment(None);
                let mut pinned = pin(&records, id, 1);
                if captured {
                    let (segment, offset) = pinned.at.take().unwrap();
                    segment.sync(|| {}).unwrap();
                    pinned.at = Some((Arc::new(segment.captured()), offset));
                }
                records.release(id, LEN);
                let remover = {
                    let records = records.clone();
                    thread::spawn(move || records.remove_empty())
                };
                let other = {
                    let records = records.clone();
                    thread::spawn(move || {
                        let id = append(&records, 2).unwrap();
                        // Written over what was there, if it has that file.
                        records.use_segment(None);
                        id
                    })
                };
                check(&records, pinned, 1);
                remover.join().unwrap();
                let second = other.join().unwrap();
                check(&records, pin(&records, second, 2), 2);
                assert!(files(&records) <= 2);
                // And it is used again.
                records.use_segment(None);
                records.remove_empty();
                let third = append(&records, 3).unwrap();
                check(&records, pin(&records, second, 2), 2);
                check(&records, pin(&records, third, 3), 3);
                assert!(files(&records) <= 2);
            });
        }
    }

    /// Two that need a file, and one that is kept: nobody shares it.
    #[test]
    fn a_spare_is_given_to_one() {
        explore_spares(Some(3), 1, None, 1, |records: Arc<Few>, _events| {
            let id = append(&records, 1).unwrap();
            records.use_segment(None);
            records.release(id, LEN);
            assert!(records.remove_empty());
            assert_eq!(files(&records), 1);
            let maker = {
                let records = records.clone();
                thread::spawn(move || {
                    let place = records.take_place().unwrap();
                    records.make_segment(place).unwrap().header().number
                })
            };
            let second = append(&records, 2).unwrap();
            let number = maker.join().unwrap();
            let (segment, _) = records.hold(second).unwrap();
            assert_ne!(segment.header().number, number);
            drop(segment);
            assert_eq!(files(&records), 2);
            check(&records, pin(&records, second, 2), 2);
        });
    }

    /// The capture finds the record of a key that is deleted meanwhile, in a
    /// segment that stays until the sweep and goes after it.
    #[test]
    fn a_segment_stays_for_the_capture_that_may_name_it() {
        explore(Some(3), 1, |records, _events| {
            let id = append(&records, 1).unwrap();
            let turn = Turn::take(&records, true).unwrap();
            let release = {
                let records = records.clone();
                thread::spawn(move || {
                    records.release(id, LEN);
                    // Seals the segment that is empty now, and removes it.
                    records.remove_unused();
                })
            };
            let (segment, offset) = records.hold_captured(id).expect("it is there");
            let at = Some((segment, offset));
            let expect = Expect {
                key_hash: 1,
                db: 0,
                len: LEN,
            };
            check(&records, Pinned { at, expect }, 1);
            drop(turn);
            release.join().unwrap();
            records.remove_unused();
            assert_eq!(files(&records), 0);
            assert_eq!(records.stats().records, 0);
        });
    }

    /// The next capture has the turn after the sweep, so that none of its ids is
    /// freed by that.
    #[test]
    fn a_capture_waits_for_the_sweep_of_the_one_before() {
        explore(Some(3), 2, |records, _events| {
            let first = append(&records, 1).unwrap();
            let second = append(&records, 2).unwrap();
            let turn = Turn::take(&records, true).unwrap();
            records.release(first, LEN);
            let other = {
                let records = records.clone();
                thread::spawn(move || {
                    let _turn = Turn::take(&records, true).unwrap();
                    assert!(records.hold_captured(first).is_none());
                    records.release(second, LEN);
                    assert!(records.hold_captured(second).is_some());
                })
            };
            if let Some(both) = Turn::take(&records, false) {
                unreachable!("two have the turn: {}", both.0.stats().records);
            }
            drop(turn);
            other.join().unwrap();
            assert_eq!(records.stats().records, 0);
            assert!(Turn::take(&records, false).is_some());
        });
    }

    /// Two appends, and room for one of them.
    #[test]
    fn who_waits_for_the_segment_under_way_is_woken() {
        explore(Some(2), 1, |records, _events| {
            append(&records, 1).unwrap();
            let maker = {
                let records = records.clone();
                thread::spawn(move || records.make_ahead())
            };
            let other = {
                let records = records.clone();
                thread::spawn(move || append(&records, 2).is_ok())
            };
            let mine = append(&records, 3).is_ok();
            assert!(mine != other.join().unwrap());
            maker.join().unwrap();
            assert_eq!(files(&records), 2);
        });
    }

    /// The append has the error only if it asked for the segment itself.
    #[test]
    fn who_waits_for_a_segment_that_is_not_made_makes_it() {
        explore_any::<4, 1, 1>(Some(3), 1, Some(1), |records, _events| {
            append(&records, 1).unwrap();
            let maker = {
                let records = records.clone();
                thread::spawn(move || records.make_ahead().is_some())
            };
            let second = append(&records, 2);
            assert!(maker.join().unwrap() == second.is_ok());
            let id = second.or_else(|_| append(&records, 2)).unwrap();
            check(&records, pin(&records, id, 2), 2);
            assert_eq!(files(&records), 2);
        });
    }

    /// Waits as the engine does. Loom finds it when nothing comes.
    pub fn wait<T>(mut completion: Completion<T>) -> io::Result<T> {
        struct Unpark(thread::Thread);
        impl Wake for Unpark {
            fn wake(self: std::sync::Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(std::sync::Arc::new(Unpark(thread::current())));
        let mut context = Context::from_waker(&waker);
        loop {
            if let Poll::Ready(answer) = Pin::new(&mut completion).poll(&mut context) {
                return answer;
            }
            thread::park();
        }
    }

    /// The batch of the first record is written by the append that finds it
    /// full or by the thread that syncs. In the first case nothing else tells
    /// that thread: the append asks for nothing, or its request waits too.
    #[test]
    fn a_request_is_answered_whoever_writes_its_batch() {
        for asks in [false, true] {
            explore(Some(2), 2, move |records, events| {
                let syncer = {
                    let records = records.clone();
                    thread::spawn(move || records.sync_until_stopped(&events))
                };
                let first = append(&records, 1).unwrap();
                let other = {
                    let records = records.clone();
                    thread::spawn(move || {
                        let second = append(&records, 2).unwrap();
                        if asks {
                            wait(records.durable(&[second])).unwrap();
                            check_synced(&records, second);
                        }
                    })
                };
                wait(records.durable(&[first])).unwrap();
                check_synced(&records, first);
                other.join().unwrap();
                records.tell(Event::Stop);
                syncer.join().unwrap();
            });
        }
    }

    fn check_synced(records: &Few, id: ExtentId) {
        let (segment, at) = records.hold(id).unwrap();
        assert_eq!(segment.synced(at), Synced::Yes);
    }

    /// In a model this fails the syncs of every thread.
    fn fail_sync(records: &Few, id: ExtentId) {
        let (segment, offset) = records.hold(id).unwrap();
        let mut last = LastRecords::default();
        last.add(segment, offset);
        let (completer, _) = completion();
        let waiter = Waiter::Caller(completer);
        let mut awaited = vec![Awaited {
            records: last,
            waiter,
        }];
        with_failing(["segment data sync"; 2], || {
            records.sync_awaited(&mut awaited)
        });
    }

    /// One of the two only appends and releases, and may be the retry.
    #[test]
    fn a_retry_ends_the_stop_whoever_it_is_from() {
        explore(Some(2), 2, |records, events| {
            let lost = append(&records, 1).unwrap();
            fail_sync(&records, lost);
            assert!(records.stats().demotion_stopped);
            let syncer = {
                let records = records.clone();
                thread::spawn(move || records.sync_until_stopped(&events))
            };
            let other = {
                let records = records.clone();
                thread::spawn(move || match append(&records, 2) {
                    Ok(id) => records.release(id, LEN),
                    Err(e) => assert_eq!(e.kind(), io::ErrorKind::WouldBlock),
                })
            };
            match append(&records, 3) {
                Ok(id) => wait(records.durable(&[id])).unwrap(),
                Err(e) => assert_eq!(e.kind(), io::ErrorKind::WouldBlock),
            }
            other.join().unwrap();
            records.tell(Event::Stop);
            syncer.join().unwrap();
            assert!(!records.stats().demotion_stopped);
            assert_eq!(files(&records), 2);
        });
    }

    #[test]
    fn who_sees_that_a_sync_failed_finds_demotion_stopped() {
        explore(None, 2, |records, _events| {
            let id = append(&records, 1).unwrap();
            let syncer = {
                let records = records.clone();
                thread::spawn(move || fail_sync(&records, id))
            };
            let (segment, at) = records.hold(id).unwrap();
            if segment.synced(at) == Synced::Never {
                assert!(records.stats().demotion_stopped);
            }
            drop(segment);
            syncer.join().unwrap();
            assert!(records.stats().demotion_stopped);
        });
    }

    #[test]
    fn a_request_is_answered_before_the_thread_stops() {
        explore(None, 2, |records, events| {
            let syncer = {
                let records = records.clone();
                thread::spawn(move || records.sync_until_stopped(&events))
            };
            let id = append(&records, 1).unwrap();
            let asked = records.durable(&[id]);
            records.tell(Event::Stop);
            wait(asked).unwrap();
            syncer.join().unwrap();
            check_synced(&records, id);
        });
    }
}
