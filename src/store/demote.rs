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
//! Text values only, so far: a collection changes with its entry staying the
//! same, so that the swap could not tell.

use super::on_disk::OnDisk;
use super::promote::identity_of;
use super::{EntryRef, EntryView, Kind, Store, get_shard};
use crate::tier::{ExtentId, Record, SegmentStore as _};
use crate::types::KiviDBValue;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// How many values go in one round: they share a sync.
const BATCH: usize = 64;
/// The bytes of records one round writes, about: a few large values are a
/// round.
const BATCH_BYTES: usize = 4 << 20;
/// A value smaller than this stays: its entry on disk would take as much.
const MIN_SIZE: usize = 64;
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
/// How long a command at `maxmemory` waits for values to go, at most, before
/// room is made as the policy says.
pub const ROOM_WAIT: Duration = Duration::from_millis(500);

/// Memory use is above the mark, and the last round moved nothing.
static STUCK: AtomicBool = AtomicBool::new(false);
/// A round has ended.
static ROUND: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// Whether a round may be under way.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Values that went to disk since the server started, and those that were
/// written and then stayed in memory.
static DEMOTED: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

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

/// What memory use is kept at: under `maxmemory` by [`AHEAD`], or at [`KEEP`].
fn mark() -> usize {
    let limit = match crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed) {
        0 => usize::MAX,
        limit => limit - limit / AHEAD,
    };
    limit.min(KEEP.load(Ordering::SeqCst))
}

/// Whether memory use is over `maxmemory` and values going to disk may bring it
/// under: a write is to wait for that ([`room`]), and nothing is evicted.
pub fn may_make_room() -> bool {
    let limit = crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed);
    super::promote::on()
        && limit != 0
        && crate::memory_use::over(limit)
        && !STUCK.load(Ordering::Relaxed)
}

/// Done when there is room, when no value goes any more, or at `until`: the
/// caller looks which.
pub async fn room(until: tokio::time::Instant) {
    if let Some(thread) = THREAD.get() {
        thread.unpark();
    }
    while may_make_room() && tokio::time::Instant::now() < until {
        // Memory use falls between rounds too, as others free it.
        let look = until.min(tokio::time::Instant::now() + LOOK);
        let _ = tokio::time::timeout_at(look, ROUND.notified()).await;
    }
}

fn run(store: &Store) {
    // The commands that began before values could be on disk do not know what
    // to do with one: they end first.
    drop(crate::command_gate::enter_alone());
    loop {
        // Before the mark is read, for `busy`.
        BUSY.store(true, Ordering::SeqCst);
        let wait = if crate::memory_use::counted() <= mark() {
            STUCK.store(false, Ordering::Relaxed);
            LOOK
        } else {
            // A panic is one batch's: its values are in memory still.
            let round = std::panic::AssertUnwindSafe(|| round(store));
            match std::panic::catch_unwind(round) {
                Ok(0) | Err(_) => {
                    STUCK.store(true, Ordering::Relaxed);
                    ROUND.notify_waiters();
                    REST
                }
                Ok(_) => {
                    STUCK.store(false, Ordering::Relaxed);
                    ROUND.notify_waiters();
                    continue;
                }
            }
        };
        BUSY.store(false, Ordering::SeqCst);
        std::thread::park_timeout(wait);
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
        super::ValueRef::String(text) => text.len() >= MIN_SIZE,
        _ => false,
    }
}

/// A record written for a value, until its entry names it: released if it never
/// does.
struct Written {
    extent: ExtentId,
    len: u32,
    /// The identity of the database it was written for.
    db: u16,
}

impl Drop for Written {
    fn drop(&mut self) {
        if let Some(tier) = crate::tier::store() {
            tier.release(self.extent, self.len);
        }
    }
}

/// One batch to disk: how many went.
fn round(store: &Store) -> usize {
    let Some(tier) = crate::tier::store() else {
        return 0;
    };
    let mut written: Vec<(usize, EntryRef, Written)> = Vec::new();
    let mut bytes = 0;
    for (db, held) in crate::eviction::coldest(store, BATCH, can_go) {
        let value: KiviDBValue = held.value().to_value();
        let Ok(payload) = crate::snapshot::record_of(&value) else {
            continue;
        };
        drop(value);
        let identity = identity_of(db);
        let record = Record {
            key_hash: tier.record_hash(held.key()),
            db: identity,
            kind: Kind::String as u8,
            payload: &payload,
        };
        let extent = match tier.append(record) {
            Ok(extent) => extent,
            // Too long: it stays, and the others go.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => continue,
            // Full, or after a failed sync.
            Err(_) => break,
        };
        bytes += payload.len();
        let len = payload.len() as u32;
        let at = Written {
            extent,
            len,
            db: identity,
        };
        written.push((db, held, at));
        if bytes >= BATCH_BYTES {
            break;
        }
    }
    if written.is_empty() {
        return 0;
    }
    let extents: Vec<ExtentId> = written.iter().map(|(_, _, at)| at.extent).collect();
    if let Err(e) = tier.durable(&extents).wait() {
        log_throttled!(
            60,
            crate::loglevel::WARN,
            "Tiered storage: values could not be written to disk, and stay in memory: {e}"
        );
        return 0;
    }
    let mut went = 0;
    for (db, held, at) in written {
        if swap(store, db, held, at) {
            went += 1;
        }
    }
    DEMOTED.fetch_add(went, Ordering::Relaxed);
    went as usize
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
        kind: Kind::String,
        len: at.len,
        record_of: None,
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
