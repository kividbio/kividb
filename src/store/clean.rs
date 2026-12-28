//! Values read back from disk that have not changed since: their records are
//! kept, so that they can go again without being written.
//!
//! What is kept is a hold of the entry the value was put in, and the entry that
//! was there before it, which names the record. An entry that anything besides
//! the table holds is never changed in place (`entry`, "Holders"): whatever
//! writes to the key, or changes its time to live or its mark, makes it a new
//! entry. So as long as the entry held is the key's, the record has the key's
//! value. To have the value go, the entry from before is put back
//! (`ShardMap::back_to`).
//!
//! Text values only: a collection changes with its entry staying the same.
//!
//! When the table lets go of an entry that is held here, for a write or a
//! deletion, both are let go of ([`forget`]), and the record is released. The
//! lock here is taken with a shard locked, and nothing is locked with it held.

use super::entry::Entry;
use super::{EntryRef, Taken};
use ahash::AHashMap;
use parking_lot::Mutex;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A value in memory, and what names its record.
pub(super) struct Clean {
    /// The entry the value is in now.
    pub(super) now: EntryRef,
    /// The entry from before, whose value is on disk.
    pub(super) before: Taken,
    /// The identity of the database the record was written for, if `before`
    /// does not say another.
    pub(super) db: u16,
}

/// A shorter value is not kept so: to keep it takes some ninety bytes, and to
/// write it again takes little.
pub(super) const MIN_SIZE: usize = 256;

const PARTS: usize = 64;
static KEPT: LazyLock<Vec<Mutex<AHashMap<usize, Clean>>>> =
    LazyLock::new(|| (0..PARTS).map(|_| Mutex::default()).collect());
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// Entries are 16-aligned blocks.
fn part(id: usize) -> &'static Mutex<AHashMap<usize, Clean>> {
    &KEPT[(id >> 4) % PARTS]
}

/// Keep what a value read back was. With the key's shard locked, so that nothing
/// lets go of the entry before it is here.
pub(super) fn keep(clean: Clean) {
    let id = clean.now.id();
    // First, so that it is never less than there are: at none, `forget` does
    // not look.
    COUNT.fetch_add(1, Ordering::Relaxed);
    let was = part(id).lock().insert(id, clean);
    if was.is_some() {
        COUNT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What was kept of the entry `id`, which is the caller's from here on.
pub(super) fn take(id: usize) -> Option<Clean> {
    let mut part = part(id).lock();
    let clean = part.remove(&id)?;
    // The room of what is gone is given back, once most of it is.
    if part.capacity() > 64 && part.len() < part.capacity() / 8 {
        let len = part.len();
        part.shrink_to(len * 2);
    }
    drop(part);
    COUNT.fetch_sub(1, Ordering::Relaxed);
    Some(clean)
}

/// Let go of what `goes` says of each part's, `most` of them at most.
fn let_go(most: usize, goes: impl Fn(&Clean) -> bool) {
    let mut left = most;
    for part in KEPT.iter() {
        if left == 0 {
            return;
        }
        let ids: Vec<usize> = {
            let part = part.lock();
            let going = part.iter().filter(|(_, clean)| goes(clean));
            going.map(|(id, _)| *id).take(left).collect()
        };
        left -= ids.len();
        // One at a time, and dropped with nothing locked here.
        for id in ids {
            drop(take(id));
        }
    }
}

/// Compaction empties slabs that the entries from before may be in, which it
/// does not find in any table: those are let go of. `regions` as for
/// `value_slab::is_evacuating`.
pub fn leave_slabs(regions: &[usize]) {
    if count() != 0 {
        let_go(usize::MAX, |clean| clean.before.is_evacuating(regions));
    }
}

/// The disk is full: `n` records are released for values that are not on it to
/// go there.
pub(super) fn shed(n: usize) {
    let_go(n, |_| true);
}

/// The table lets go of `entry`, which is held.
#[cold]
#[inline(never)]
pub(super) fn forget(entry: Entry) {
    if COUNT.load(Ordering::Relaxed) != 0 {
        // Dropped with nothing locked here: that releases the record.
        drop(take(entry.base() as usize));
    }
}

/// How many values are kept so.
pub fn count() -> usize {
    COUNT.load(Ordering::Relaxed)
}
