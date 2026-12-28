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
    let clean = part(id).lock().remove(&id);
    if clean.is_some() {
        COUNT.fetch_sub(1, Ordering::Relaxed);
    }
    clean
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
