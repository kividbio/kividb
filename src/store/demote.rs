//! Values that go to disk to make room: the least used ones, by a thread of
//! its own, so that no command waits for the disk to write.
//!
//! A round picks a batch as eviction picks keys (`eviction::coldest`), writes
//! a record of each value with nothing locked, waits for the records to be
//! synced, and only then has each key's entry name its record in place of the
//! value ([`swap`]). A value that was written meanwhile, or that something
//! else holds, stays in memory, and its record is released.
//!
//! It is not a write to the dataset: nobody is told of it, and it goes to no
//! log and no replica.
//!
//! A collection changes with its entry staying the same, so that the entry cannot
//! tell: its writers do (`write_order::writes`). It is watched from before it is
//! serialized until the swap. Hashes and JSON documents that a search index covers
//! stay ([`is_document`]). A hash or a set with deadlines of its own leaves the
//! first of them in its entry, and comes back when that is due (`field_expiry`).
//! A time series that others feed or are fed by stays ([`is_linked`]), as vector
//! sets do.

use super::clean::{self, Clean};
use super::on_disk::OnDisk;
use super::promote::identity_of;
use super::{EntryRef, EntryView, Kind, Store, get_shard};
use crate::tier::{ExtentId, Record, SegmentStore as _};
use crate::types::KiviDBValue;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How many values go in one round, which share a sync: this many, and up to
/// [`MOST_AT_ONCE`] where a sync takes long ([`Passed::at_once`]).
const BATCH: usize = 64;
const MOST_AT_ONCE: usize = 4096;
/// So many times as many as in the last round, at most.
const GROWTH: u128 = 16;
/// The bytes of records one round writes, about: a few large values are a
/// round. No more than are to go, but for [`LEAST_BYTES`].
const BATCH_BYTES: usize = 4 << 20;
const LEAST_BYTES: usize = 256 << 10;
/// A value smaller than this stays: its entry on disk would take as much.
const MIN_SIZE: usize = 64;
/// The longest text that goes: shorter than a segment of the store. (A longer one
/// is to have a segment of its own.)
const LARGEST_TEXT: usize = 32 << 20;
/// The largest collection that goes, about. It is serialized and
/// read back whole, a write to it waiting for the first.
const LARGEST: usize = 8 << 20;
/// How often memory use is looked at while there is room.
const LOOK: Duration = Duration::from_millis(10);
/// How long to wait after a round in which nothing could go.
const REST: Duration = Duration::from_millis(100);

/// Memory use above this has values go to disk, below `maxmemory` too; none do
/// for it at `usize::MAX`.
static KEEP: AtomicUsize = AtomicUsize::new(usize::MAX);
static THREAD: OnceLock<std::thread::Thread> = OnceLock::new();
/// The part of `maxmemory` that is kept free, so that a write finds room: one
/// in so many.
const AHEAD: usize = 16;
/// How far over `maxmemory` a write that waited goes on, one in so many: room
/// came, and others took some of it since.
const OVER: usize = 64;
/// How long a command at `maxmemory` waits for values to go, at most, over all
/// its dispatches. Long, as what comes after is to evict or to refuse: when
/// memory use does not come down, it is told so much sooner ([`FALLING`]).
const ROOM_WAIT: Duration = Duration::from_secs(2);
/// The same where no key may be evicted: a disk can take seconds over one sync,
/// and all that is left then is to refuse a write there is about to be room for.
const ROOM_WAIT_OR_REFUSE: Duration = Duration::from_secs(10);
/// How long a command whose values were read back waits for room before it runs.
const READ_WAIT: Duration = Duration::from_millis(100);
/// For how long memory use may stay over the limit without coming down before
/// values going to disk are taken to make no room.
const FALLING: Duration = Duration::from_millis(50);
/// And for how many rounds: on a slow disk one alone takes longer than that, and
/// may give back less than the store takes for its buffers.
const FALLING_ROUNDS: u32 = 5;
/// For how long that holds, before they are waited for again: twice as long
/// each time in a row, up to the second. Not long: what is written meanwhile may
/// well go, and keys are evicted for it.
const STUCK_FIRST: Duration = Duration::from_millis(100);
const STUCK_LONGEST: Duration = Duration::from_millis(400);

/// Values going to disk make no room at the moment: the policy decides.
static STUCK: AtomicBool = AtomicBool::new(false);
/// Bytes that commands wait to have free besides (`sketch::room`), one for each
/// that waits. Room is made for the largest: they get it one after another.
static WANTED: parking_lot::Mutex<Vec<usize>> = parking_lot::Mutex::new(Vec::new());
/// A round has ended.
static ROUND: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// Whether a round may be under way.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Values that went to disk since the server started, and those that were
/// written and then stayed in memory.
static DEMOTED: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);
/// Of those that went, the ones that had not changed since they were read back,
/// and were not written.
static UNWRITTEN: AtomicU64 = AtomicU64::new(0);

/// See [`UNWRITTEN`].
pub fn unwritten() -> u64 {
    UNWRITTEN.load(Ordering::Relaxed)
}

/// Values that went to disk since the server started.
pub fn demoted() -> u64 {
    DEMOTED.load(Ordering::Relaxed)
}

/// Values that were written to disk and stayed in memory: changed meanwhile, or
/// in use.
pub fn left() -> u64 {
    LEFT.load(Ordering::Relaxed)
}

/// Whether a round may be under way: after [`keep`] has said that none is to
/// begin, no value goes once this is false.
pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// Have the thread keep memory use at `bytes`, or do nothing (`usize::MAX`).
/// The tier is open.
pub fn keep(store: &Store, bytes: usize) {
    KEEP.store(bytes, Ordering::SeqCst);
    THREAD
        .get_or_init(|| {
            let store = store.clone();
            crate::cpus::spawn(move || run(&store)).thread().clone()
        })
        .unpark();
}

fn limit() -> usize {
    match crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed) {
        0 => usize::MAX,
        limit => limit,
    }
}

fn most_wanted() -> usize {
    WANTED.lock().iter().copied().max().unwrap_or(0)
}

/// What memory use is kept at: under `maxmemory` by [`AHEAD`] and what is
/// [`WANTED`], or at [`KEEP`].
fn mark() -> usize {
    let limit = limit();
    let limit = match limit {
        usize::MAX => limit,
        _ => (limit - limit / AHEAD).saturating_sub(most_wanted()),
    };
    limit.min(KEEP.load(Ordering::SeqCst))
}

/// Whether values going to disk are what makes room at `maxmemory`: a command
/// that needs some waits for them, and nothing is evicted or refused for it
/// meanwhile. Not when they make none.
pub fn makes_room() -> bool {
    super::promote::on()
        && limit() != usize::MAX
        && !STUCK.load(Ordering::Relaxed)
        && THREAD.get().is_some()
}

/// Whether there is no room for `wanted` bytes more under `maxmemory`.
pub fn short_of(wanted: usize) -> bool {
    crate::memory_use::counted().saturating_add(wanted) > limit()
}

/// Whether memory use is at `maxmemory`, and not further over it than a command
/// that waited for room goes on with ([`OVER`]).
pub fn close() -> bool {
    let limit = limit();
    crate::memory_use::counted() <= limit.saturating_add(limit / OVER)
}

/// [`close`] for a command that waited and was let go on: twice as far. Between
/// the two, others write, and what goes to disk takes memory on its way there (a
/// round's records, the buffers of the store). Keys would be evicted for that,
/// though room is being made.
pub fn still_close() -> bool {
    let limit = limit();
    crate::memory_use::counted() <= limit.saturating_add(limit / OVER * 2)
}

/// Until when the connection's running command may wait for room, or `None` if
/// it has waited so long: one time for all its dispatches.
///
/// `None` sooner for one that wants no more than the limit (`wanted` 0): close to
/// it, once it has waited for [`FALLING`].
pub fn deadline(
    activity: &crate::client_registry::Activity,
    wanted: usize,
) -> Option<tokio::time::Instant> {
    let now = tokio::time::Instant::now();
    let longest = match crate::eviction::policy() {
        crate::eviction::Policy::NoEviction => ROOM_WAIT_OR_REFUSE,
        _ => ROOM_WAIT,
    };
    let since = activity.room_since(now);
    let (until, waited) = (since + longest, now - since);
    let goes_on = wanted == 0 && close() && waited >= FALLING;
    (now < until && !goes_on).then_some(until)
}

/// Done when there is room for `wanted` bytes, when values going to disk make
/// none, or at `until`: the caller looks which.
pub async fn room(wanted: usize, until: tokio::time::Instant) {
    /// Off the count however the wait ends.
    struct Wants(usize);
    impl Drop for Wants {
        fn drop(&mut self) {
            let mut wanted = WANTED.lock();
            if let Some(at) = wanted.iter().position(|bytes| *bytes == self.0) {
                wanted.swap_remove(at);
            }
        }
    }
    if !(makes_room() && short_of(wanted)) {
        return;
    }
    WANTED.lock().push(wanted);
    let _wants = Wants(wanted);
    if let Some(thread) = THREAD.get() {
        thread.unpark();
    }
    let began = Instant::now();
    while makes_room() && short_of(wanted) && tokio::time::Instant::now() < until {
        if wanted == 0 && close() && began.elapsed() >= FALLING {
            return;
        }
        // Memory use falls between rounds too, as others free it.
        let look = until.min(tokio::time::Instant::now() + LOOK);
        let _ = tokio::time::timeout_at(look, ROUND.notified()).await;
    }
}

/// After a command's values are back, and before it runs: until there is room,
/// for a moment at most. Reads alone would otherwise bring values back faster
/// than they go. Not when values going make no room: it would be for nothing.
pub async fn room_after_reading() {
    room(0, tokio::time::Instant::now() + READ_WAIT).await;
}

/// Whether memory use comes down as values go: the thread's own notes.
struct Falling {
    /// The least it was since it was last under the limit, and when that was.
    least: usize,
    at: Instant,
    /// Rounds since then.
    rounds: u32,
    /// What was wanted then: of another size, it is another wait.
    wanted: usize,
    /// Not waited for until then.
    stuck_until: Option<Instant>,
    stuck_for: Duration,
    /// Since when they make room again.
    good_since: Option<Instant>,
}

impl Falling {
    fn new() -> Self {
        Falling {
            least: usize::MAX,
            at: Instant::now(),
            rounds: 0,
            wanted: 0,
            stuck_until: None,
            stuck_for: STUCK_FIRST,
            good_since: None,
        }
    }

    /// After a look, or after a round that moved `went` values: `None` if none
    /// was needed. By what memory use did and not by what went: values that are
    /// read back as fast as they go make no room.
    fn note(&mut self, went: Option<Round>) {
        let (now, used) = (Instant::now(), crate::memory_use::counted());
        let Some(went) = went else {
            *self = Falling::new();
            STUCK.store(false, Ordering::Relaxed);
            return;
        };
        if self.stuck_until.is_some_and(|until| now < until) {
            return;
        }
        if went.passed {
            // Not known yet.
            self.at = now;
            return;
        }
        if self.stuck_until.take().is_some() {
            (self.least, self.at) = (usize::MAX, now);
        }
        self.rounds += 1;
        let wanted = most_wanted();
        if used < self.least || used <= limit().saturating_sub(wanted) || wanted != self.wanted {
            (self.least, self.at, self.wanted) = (used, now, wanted);
            self.rounds = 0;
        }
        // Close to the limit, those that waited so long go on (`room`): there it
        // is no sign of anything that it stays where it is.
        let long = now.duration_since(self.at) >= FALLING && self.rounds >= FALLING_ROUNDS;
        let stuck = went.tried == 0 || (long && !close());
        if stuck {
            self.stuck_until = Some(now + self.stuck_for);
            self.stuck_for = (self.stuck_for * 2).min(STUCK_LONGEST);
            self.good_since = None;
        } else if now.duration_since(*self.good_since.get_or_insert(now)) >= STUCK_LONGEST {
            self.stuck_for = STUCK_FIRST;
        }
        STUCK.store(stuck, Ordering::Relaxed);
    }
}

fn run(store: &Store) {
    // The commands that began before values could be on disk do not know what
    // to do with one: they end first.
    drop(crate::command_gate::enter_alone());
    let mut falling = Falling::new();
    let mut passed = Passed::new();
    loop {
        // Before the mark is read, for `busy`.
        BUSY.store(true, Ordering::SeqCst);
        let mut went = None;
        if crate::memory_use::counted() > mark() {
            // A panic is one batch's: its values are in memory still.
            let round = std::panic::AssertUnwindSafe(|| round(store, &mut passed));
            went = Some(std::panic::catch_unwind(round).unwrap_or_default());
        }
        falling.note(went);
        BUSY.store(false, Ordering::SeqCst);
        ROUND.notify_waiters();
        std::thread::park_timeout(match went {
            Some(Round { passed: true, .. }) => continue,
            Some(Round { tried: 0, .. }) => REST,
            // All in use: they are let go of soon.
            Some(Round { went: 0, .. }) => LOOK,
            Some(_) => continue,
            None => LOOK,
        });
    }
}

/// Whether the entry's value can go: asked with its shard locked.
fn can_go(entry: &EntryView<'_>) -> bool {
    // Past its time: it goes by its expiry.
    if entry
        .expires()
        .is_some_and(crate::commands::helpers::is_past)
    {
        return false;
    }
    match entry.value() {
        super::ValueRef::String(text) => (MIN_SIZE..=LARGEST_TEXT).contains(&text.len()),
        super::ValueRef::List(_)
        | super::ValueRef::Set(_)
        | super::ValueRef::SortedSet(_)
        | super::ValueRef::Stream(_)
        | super::ValueRef::Array(_)
        | super::ValueRef::Hash(_)
        | super::ValueRef::HashEx(_)
        | super::ValueRef::SetEx(_)
        | super::ValueRef::Json(_)
        | super::ValueRef::TimeSeries(_)
        | super::ValueRef::Sketch(_) => true,
        // There already.
        super::ValueRef::OnDisk(_) => false,
        // See the module.
        _ => false,
    }
}

/// Whether a collection's record is longer than [`LARGEST`], about: counted as far
/// as that, before anything is serialized. A sketch's size is bounded when it is
/// made. `document`: its [`document_size`].
fn too_large(value: &KiviDBValue, document: u32) -> bool {
    /// Counts what each part takes, and stops once it is too much.
    fn sum(parts: impl Iterator<Item = usize>) -> usize {
        let mut sum = 0;
        for part in parts {
            sum += part + 8;
            if sum > LARGEST {
                break;
            }
        }
        sum
    }
    let size = match value {
        KiviDBValue::List(list) => {
            let list = list.read();
            let packed = list.packed_bytes();
            packed.unwrap_or_else(|| sum(list.iter().map(|item| item.len())))
        }
        KiviDBValue::Set(set) => set.read().allocation_size(),
        KiviDBValue::SortedSet(set) => {
            let set = set.read();
            set.packed_bytes().unwrap_or_else(|| set.allocation_size())
        }
        KiviDBValue::Hash(hash) => hash.read().allocation_size(),
        // The name of what has a deadline is there twice.
        KiviDBValue::HashEx(hash) => {
            let hash = hash.read();
            hash.fields.allocation_size() + sum(hash.expiries.keys().map(|name| name.len()))
        }
        KiviDBValue::SetEx(set) => {
            let set = set.read();
            set.members.allocation_size() + sum(set.expiries.keys().map(|name| name.len()))
        }
        KiviDBValue::Stream(stream) => {
            let stream = stream.read();
            let groups = stream.groups.iter().flat_map(|(name, group)| {
                let names = group.consumers.keys().map(|name| name.as_bytes().len());
                let pending = group.pel.len().saturating_mul(64);
                names.chain([name.as_bytes().len(), pending])
            });
            stream.entries.heap_bytes() + sum(groups)
        }
        KiviDBValue::TimeSeries(series) => series.read().samples.len().saturating_mul(16),
        KiviDBValue::Array(array) => sum(array.read().entries.values().map(|item| item.len())),
        _ => document as usize,
    };
    size > LARGEST
}

/// Whether the series has compactions, or is one: a sample written to the source
/// is one written to them, which the command that writes it does not name.
pub(super) fn is_linked(series: &crate::types::TsInner) -> bool {
    !series.rules.is_empty() || series.source.is_some()
}

/// [`OnDisk::in_memory`] of a JSON document, 0 of anything else.
pub(super) fn document_size(value: &KiviDBValue) -> u32 {
    match value {
        KiviDBValue::Json(json) => {
            let size = crate::commands::json::allocated_heap(&json.read());
            size.try_into().unwrap_or(u32::MAX)
        }
        _ => 0,
    }
}

/// Whether a search index covers `key`, whose value is a hash or a JSON document:
/// it reads the fields of what it finds, which stays in memory for it.
fn is_document(store: &Store, db: usize, key: &[u8], kind: Kind) -> bool {
    let on = match kind {
        Kind::Hash | Kind::HashEx => crate::vector::IndexOn::Hash,
        Kind::Json => crate::vector::IndexOn::Json,
        _ => return false,
    };
    crate::vector::indexes_of(crate::vector::store_id(store), db).is_some_and(|indexes| {
        let indexes = indexes.read();
        indexes
            .values()
            .any(|index| index.db_index == db && index.on == on && index.covers(key))
    })
}

/// A record written for a value, until its entry names it: released if it never
/// does.
struct Written {
    extent: ExtentId,
    kind: Kind,
    len: u32,
    /// The identity of the database it was written for.
    db: u16,
    /// [`OnDisk::due`].
    due: Option<crate::types::FieldDeadline>,
    /// [`OnDisk::in_memory`].
    in_memory: u32,
}

impl Drop for Written {
    fn drop(&mut self) {
        if let Some(tier) = crate::tier::store() {
            tier.release(self.extent, self.len);
        }
    }
}

/// What became of a batch: how many values were to go, and how many of them
/// went. The others are in use, or changed meanwhile.
#[derive(Clone, Copy, Default)]
struct Round {
    tried: usize,
    went: usize,
    /// All it picked was passed over, for the first time.
    passed: bool,
}

/// What the thread keeps from round to round.
///
/// Values that were picked and cannot go: too small, or too long for the store.
/// Only their serialization tells, for a collection. Being the least used, they
/// would be picked each time, before those that can.
struct Passed {
    /// How many values the next round picks: more than the last if that waited
    /// longer for its sync than all the rest of it took, by as much, so that a disk
    /// that syncs slowly takes as many bytes a second as one that does not.
    at_once: usize,
    /// Each until when, if that is before all of them are looked at again.
    ids: std::collections::HashMap<usize, Option<Instant>>,
    /// How many were noted.
    noted: usize,
    since: Instant,
}

/// For how long they are passed over: they may have grown, and an entry made
/// since may be where one was.
const PASSED: Duration = Duration::from_secs(60);
/// A hash or a set stays whose first deadline is as near as this.
const DUE_SOON: Duration = Duration::from_secs(5);
/// How many batches of nothing else a round goes through.
const PICKS: usize = 64;

impl Passed {
    fn new() -> Self {
        Passed {
            at_once: BATCH,
            ids: Default::default(),
            noted: 0,
            since: Instant::now(),
        }
    }

    fn pass(&mut self, id: usize) {
        self.noted += 1;
        self.ids.insert(id, None);
    }

    fn pass_for(&mut self, id: usize, time: Duration) {
        self.noted += 1;
        self.ids.insert(id, Some(Instant::now() + time));
    }

    fn over(&self, id: usize) -> bool {
        let found = self.ids.get(&id);
        found.is_some_and(|until| until.is_none_or(|until| Instant::now() < until))
    }
}

/// One batch to disk.
fn round(store: &Store, passed: &mut Passed) -> Round {
    if passed.since.elapsed() > PASSED {
        *passed = Passed {
            at_once: passed.at_once,
            ..Passed::new()
        };
    }
    for _ in 0..PICKS {
        let before = passed.noted;
        let round = batch(store, passed);
        if round.tried != 0 || passed.noted == before {
            return round;
        }
    }
    // There may be others behind them.
    Round {
        passed: true,
        ..Round::default()
    }
}

fn batch(store: &Store, passed: &mut Passed) -> Round {
    let Some(tier) = crate::tier::store() else {
        return Round::default();
    };
    let began = Instant::now();
    let over = crate::memory_use::counted().saturating_sub(mark());
    let enough = over.clamp(LEAST_BYTES, BATCH_BYTES);
    let at_once = passed.at_once;
    let fits = |entry: &EntryView<'_>| can_go(entry) && !passed.over(entry.id());
    let mut written: Vec<(usize, EntryRef, Written)> = Vec::new();
    let mut bytes = 0;
    let (mut tried, mut went) = (0, 0);
    let mut watched = std::collections::HashSet::new();
    for (db, held) in crate::eviction::coldest(store, at_once, fits) {
        if let Some(clean) = clean::take(held.id()) {
            tried += 1;
            went += back(store, db, held, clean) as usize;
            continue;
        }
        let kind = Kind::of(held.value());
        let mut identity = identity_of(db);
        if is_document(store, db, held.key(), kind) {
            passed.pass(held.id());
            continue;
        }
        if kind != Kind::String {
            // One of each group in a round: to watch another would forget what
            // was written to the first.
            if !watched.insert(crate::write_order::write_group(held.key())) {
                continue;
            }
            // In the database it was picked in, or not at all: the order of a
            // key is that of its database, and in another a write may be under
            // way that this did not wait for. Which that is says the identity,
            // read here, as `SWAPDB` does not run beside this.
            let watch = || {
                crate::write_order::watch_writes(held.key());
                identity = identity_of(db);
            };
            if ordered(db, held.key(), watch).is_none() {
                continue;
            }
        }
        // It would be back at once.
        let due = crate::field_expiry::earliest_of(held.value());
        let now = crate::types::field_now();
        let left = due.map(|due| Duration::from_millis(due.saturating_sub(now)));
        if let Some(left) = left.filter(|left| *left <= DUE_SOON) {
            passed.pass_for(held.id(), left + Duration::from_secs(1));
            continue;
        }
        // A handle on a collection, not a copy: serialized as it is, a write
        // waiting meanwhile.
        let value: KiviDBValue = held.value().to_value();
        let in_memory = document_size(&value);
        // Linking it is a write of it: it is watched from here on.
        let linked = matches!(&value, KiviDBValue::TimeSeries(series) if is_linked(&series.read()));
        if linked || too_large(&value, in_memory) {
            passed.pass(held.id());
            continue;
        }
        let Ok(payload) = crate::snapshot::record_of(&value) else {
            continue;
        };
        drop(value);
        // Or longer than it looked: a document's text may be, with its escapes.
        if payload.len() < MIN_SIZE || (kind != Kind::String && payload.len() > 2 * LARGEST) {
            passed.pass(held.id());
            continue;
        }
        let record = Record {
            key_hash: tier.record_hash(held.key()),
            db: identity,
            kind: kind as u8,
            payload: &payload,
        };
        let extent = match tier.append(record) {
            Ok(extent) => extent,
            // Too long: it stays, and the others go.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                passed.pass(held.id());
                continue;
            }
            // Full: the records of values in memory make room.
            Err(e) if e.kind() == std::io::ErrorKind::StorageFull => {
                clean::shed(BATCH);
                break;
            }
            // After a failed sync.
            Err(_) => break,
        };
        bytes += payload.len();
        let len = payload.len() as u32;
        let at = Written {
            extent,
            kind,
            len,
            db: identity,
            due,
            in_memory,
        };
        written.push((db, held, at));
        if bytes >= enough {
            break;
        }
    }
    UNWRITTEN.fetch_add(went as u64, Ordering::Relaxed);
    let done = |tried, went| {
        DEMOTED.fetch_add(went as u64, Ordering::Relaxed);
        Round {
            tried,
            went,
            passed: false,
        }
    };
    if written.is_empty() {
        return done(tried, went);
    }
    let extents: Vec<ExtentId> = written.iter().map(|(_, _, at)| at.extent).collect();
    let synced = tier.durable(&extents);
    let asked = Instant::now();
    let synced = synced.wait();
    let waited = asked.elapsed();
    if let Err(e) = synced {
        log_throttled!(
            60,
            crate::loglevel::WARN,
            "Tiered storage: values could not be written to disk, and stay in memory: {e}"
        );
        return done(tried, went);
    }
    tried += written.len();
    for (db, held, at) in written {
        if swap(store, db, held, at) {
            went += 1;
        }
    }
    let rest = began.elapsed().saturating_sub(waited);
    if waited > rest {
        let longer = waited.as_micros() / rest.as_micros().max(1);
        let more = longer.clamp(2, GROWTH) as usize;
        passed.at_once = (at_once * more).min(MOST_AT_ONCE);
    } else if waited * 4 < rest {
        passed.at_once = (at_once / 2).max(BATCH);
    }
    done(tried, went)
}

/// What a value going to disk is ordered by, as a write of its key (see
/// `helpers::expire_batch`): not in the middle of a transaction or a script, nor
/// of a command that names the key, which may look at it more than once. `None`
/// for a key whose hash tag a script holds: it is left.
fn ordered<T>(db: usize, key: &[u8], swap: impl FnOnce() -> T) -> Option<T> {
    let _command = crate::command_gate::enter();
    let _gate = crate::write_gate::enter();
    let _tag = crate::tag_locks::try_hold_for_eviction(key)?;
    let _order = crate::write_order::lock_keys(db, std::iter::once(key));
    Some(swap())
}

/// Have the value of `held`, unchanged since it was read back, go without being
/// written (`clean`). Whether it did.
fn back(store: &Store, db: usize, held: EntryRef, clean: Clean) -> bool {
    let key: Box<[u8]> = held.key().into();
    // What is let go of here goes with nothing locked.
    let mut both = Some((held, clean));
    let mut gone = None;
    let mut elsewhere = false;
    ordered(db, &key, || {
        let mut map = crate::write_lock!(get_shard(&store[db], &key));
        // Moved to another database since: its record says none.
        elsewhere = both.as_ref().is_some_and(|(_, clean)| {
            let at = clean.before.on_disk();
            identity_of(db) != clean.db && at.is_some_and(|at| at.record_of.is_none())
        });
        if elsewhere {
            return;
        }
        let Some((held, Clean { now, before, db })) = both.take() else {
            return;
        };
        // For the entry to have the table's hold and `held` alone.
        drop(now);
        match map.back_to(held, before) {
            Ok(value) => gone = Some(value),
            Err((held, before)) => {
                let now = held.clone();
                both = Some((held, Clean { now, before, db }));
            }
        }
    });
    if gone.is_some() {
        return true;
    }
    LEFT.fetch_add(1, Ordering::Relaxed);
    // In use, or its hash tag is: kept on, if the entry is its key's still.
    if let Some((held, clean)) = both.take_if(|_| !elsewhere) {
        let mut clean = Some(clean);
        let map = crate::read_lock!(get_shard(&store[db], &key));
        if map.holds(&key, &held) {
            clean.take().into_iter().for_each(clean::keep);
        }
        drop(map);
    }
    false
}

/// Have the key of `held` name its record on disk, `at`, in place of its value,
/// if that is still its value and nothing else holds it. Whether it does.
///
/// Ordered as a write of the key (see `helpers::expire_batch`): not in the
/// middle of a transaction or a script, nor of a command that names the key,
/// which may look at it more than once. A key whose hash tag a script holds is
/// left.
fn swap(store: &Store, db: usize, held: EntryRef, at: Written) -> bool {
    let key: Box<[u8]> = held.key().into();
    let named = OnDisk {
        extent: at.extent,
        kind: at.kind,
        len: at.len,
        record_of: None,
        due: at.due,
        in_memory: at.in_memory,
    };
    let done = {
        let _command = crate::command_gate::enter();
        let _gate = crate::write_gate::enter();
        let tag = crate::tag_locks::try_hold_for_eviction(&key);
        // `SWAPDB`, which is outside the gate now, may have moved the key since
        // it was picked, and back since its record was written: that would name
        // another database, and be refused when it is read.
        if tag.is_none() || identity_of(db) != at.db {
            LEFT.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let _order = crate::write_order::lock_keys(db, std::iter::once(&*key));
        // Written since it was serialized. Or an index covers it by now: that is
        // there before its walk takes this order (`vector::walk_documents`), so
        // either it is seen here, or the walk finds the value on disk.
        if (at.kind != Kind::String && crate::write_order::written(&key))
            || is_document(store, db, &key, at.kind)
        {
            LEFT.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        crate::write_lock!(get_shard(&store[db], &key)).demote(held, named)
    };
    // The value, or the hold on it, goes here, with nothing locked.
    match done {
        Ok(_value) => {
            // The entry's from here on.
            std::mem::forget(at);
            true
        }
        Err(_held) => {
            LEFT.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}
