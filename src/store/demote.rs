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

/// Memory use above this has values go to disk; `usize::MAX`: none do.
static KEEP: AtomicUsize = AtomicUsize::new(usize::MAX);
static THREAD: OnceLock<std::thread::Thread> = OnceLock::new();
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

fn run(store: &Store) {
    loop {
        // Before the mark is read, for `busy`.
        BUSY.store(true, Ordering::SeqCst);
        let wait = if crate::memory_use::counted() <= KEEP.load(Ordering::SeqCst) {
            LOOK
        } else {
            // A panic is one batch's: its values are in memory still.
            let round = std::panic::AssertUnwindSafe(|| round(store));
            match std::panic::catch_unwind(round) {
                Ok(0) | Err(_) => REST,
                Ok(_) => continue,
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
