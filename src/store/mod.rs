use std::sync::Arc;

use crate::cpus::available_parallelism;
use ahash::AHashMap;
use ahash::AHashSet;
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

mod access;
pub mod clean;
// Only `DEBUG TIER` starts it, in debug builds.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
pub mod demote;
mod entry;
mod on_disk;
pub mod promote;
mod shard_map;
mod ttl_list;
pub use access::AccessScope;
#[allow(unused_imports)] // Not every item is named outside the store yet.
pub use shard_map::{
    AppendRefused, EntryRef, EntryView, Kind, Leftover, Lookup, OnDisk, Relocated, Removal,
    SCAN_POSITIONS, ShardMap, StrRef, Taken, ValueRef, Written, any_blessed,
};

/// Which shard `key` is in, of `shards` (a power of two).
///
/// 64-bit FNV-1a on every target (a 32-bit `usize` can't hold its
/// constants); the shard is taken from its low bits.
#[inline(always)]
pub fn shard_index(shards: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> usize {
    shard_index_of_bytes(shards, key.as_ref())
}

/// [`shard_index`] of a key as the command gave it, not yet checked to be
/// UTF-8 (the same shard: the hash is of the bytes). In cluster mode the
/// shard is the key's slot's instead ([`shard_by_slot`]).
#[inline(always)]
pub fn shard_index_of_bytes(shards: usize, key: &[u8]) -> usize {
    if BY_SLOT.load(Ordering::Relaxed) {
        return shard_index_by_slot(shards, key);
    }
    let step = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    let mut hash: u64 = 0xcbf29ce484222325;
    // Four at a time: half the instructions of a byte at a time.
    let mut rest = key;
    while let Some((&[a, b, c, d], after)) = rest.split_first_chunk() {
        hash = step(step(step(step(hash, a), b), c), d);
        rest = after;
    }
    for &byte in rest {
        hash = step(hash, byte);
    }
    (hash as usize) & (shards - 1)
}

/// Whether a key's shard is chosen by its cluster slot (cluster mode), so
/// that the keys of one slot are all in one shard and `CLUSTER
/// GETKEYSINSLOT` and `COUNTKEYSINSLOT` look at that shard alone (#294).
/// Set once at startup, before the store holds a key, and never cleared:
/// every key of the process is then placed and found the same way.
///
/// What it costs: the keys of one hash tag (a BullMQ queue's `{queue}`, say)
/// are in one shard, so writes to them take one shard lock in turn where
/// they were spread over all. No worse than Redis, where every write takes
/// the one thread. And shards are filled unevenly, so whatever picks a key
/// at random picks a shard by its keys ([`pick_weighted`]).
static BY_SLOT: AtomicBool = AtomicBool::new(false);

/// Choose shards by slot from now on. Before the store holds any key.
pub fn shard_by_slot() {
    BY_SLOT.store(true, Ordering::Relaxed);
    crate::log_info!("Keys placed by : cluster slot");
}

/// Whether shards are chosen by slot.
pub fn sharded_by_slot() -> bool {
    BY_SLOT.load(Ordering::Relaxed)
}

/// [`shard_index_of_bytes`] in cluster mode. Out of line, so that the slot
/// hash is not inlined into every place a key's shard is looked up.
#[cold]
#[inline(never)]
fn shard_index_by_slot(shards: usize, key: &[u8]) -> usize {
    shard_of_slot(shards, crate::cluster::slot::key_hash_slot(key))
}

/// The shard of `slot`'s keys, of `shards`, when they are chosen by slot.
#[inline]
pub fn shard_of_slot(shards: usize, slot: u16) -> usize {
    slot as usize & (shards - 1)
}

/// The running totals of what each shard of `shards` weighs: its keys, or
/// (`volatile`) its keys with a time to live, as of the last write to each,
/// read without a lock. For [`pick_weighted`].
pub fn shard_weights(shards: &[Shard], volatile: bool, out: &mut Vec<usize>) {
    out.clear();
    let mut total = 0usize;
    out.extend(shards.iter().map(|shard| {
        total += if volatile {
            shard.ttl_count()
        } else {
            shard.key_count()
        };
        total
    }));
}

/// A shard picked at random in proportion to what it weighs, given the
/// running totals of [`shard_weights`] and a random number: `None` when
/// none weighs anything.
///
/// So that every key is as likely to be picked as any other, a shard is
/// picked in proportion to its keys, and then a key of it. Picked evenly, a
/// shard of a hundred keys came up as often as one of a million: in cluster
/// mode, where keys are placed by slot, one busy hash tag fills one shard,
/// and eviction then took nearly all its keys from the others (#294).
#[inline]
pub fn pick_weighted(weights: &[usize], random: usize) -> Option<usize> {
    let total = *weights.last()?;
    if total == 0 {
        return None;
    }
    let at = random % total;
    Some(weights.partition_point(|&w| w <= at))
}

/// Which of `shards` shards can hold keys of the slots `wanted` picks: the
/// shards of those slots when keys are placed by slot, else every one.
pub fn shards_of_slots(shards: usize, wanted: impl Fn(u16) -> bool) -> Vec<bool> {
    if !sharded_by_slot() {
        return vec![true; shards];
    }
    let mut holds = vec![false; shards];
    for slot in 0..crate::cluster::slot::CLUSTER_SLOTS as u16 {
        if wanted(slot) {
            holds[shard_of_slot(shards, slot)] = true;
        }
    }
    holds
}

#[inline(always)]
pub fn get_shard<'a>(db: &'a Db, key: &(impl AsRef<[u8]> + ?Sized)) -> &'a Shard {
    &db[shard_index(db.len(), key)]
}

/// [`get_shard`] of a key as the command gave it, in bytes.
#[inline(always)]
pub fn get_shard_of_bytes<'a>(db: &'a Db, key: &[u8]) -> &'a Shard {
    &db[shard_index_of_bytes(db.len(), key)]
}

pub fn num_shards() -> usize {
    let cores = available_parallelism().map(|n| n.get()).unwrap_or(8);

    // 8 shards per core, rounded up to nearest power of 2
    // 8 cores  → 64 shards
    // 16 cores → 128 shards
    // 64 cores → 512 shards
    let target = cores * 8;
    target.next_power_of_two()
}

/// One shard of expiry times.
///
/// Its table behind a lock, and beside the lock how many of its keys have a
/// time to live.
///
/// Nearly every command asks whether its key has expired, and in most
/// datasets most shards hold no key with a time to live. A read that finds
/// its key finds the key's time in the same entry; a command that asks
/// before it locks the shard for what it does would take the lock twice. So
/// the shard keeps the count beside the lock, written by whoever held the
/// lock for writing as they let go, and read by anybody without taking
/// anything.
pub struct ShardLock {
    map: RwLock<ShardMap>,
    /// Keys in `map` with a time to live, as of the last writer to let go.
    ttls: AtomicUsize,
    /// How many keys `map` holds, as of the last writer to let go: whether
    /// it holds any, and what a shard weighs when one is picked at random
    /// for eviction or `RANDOMKEY` (in cluster mode shards differ a lot).
    keys: AtomicUsize,
    /// The store (its address) and database this shard is in, for what is
    /// done about keys past their time that a write puts a value over
    /// (`expiry::written_over`).
    place: std::sync::OnceLock<(usize, usize)>,
    /// The keys a growth had left to move (`ShardMap::growth_left`) when
    /// [`ShardLock::step_growth`] last looked: whether writes have moved it
    /// on much since.
    growth_seen: AtomicU64,
}

/// How long [`ShardLock::write_after_spinning`] looks for a busy shard to
/// come free before it sleeps on it.
const SPIN_FOR: std::time::Duration = std::time::Duration::from_micros(50);

/// The write lock of a [`ShardLock`]. It is the table, and on the way out
/// it leaves the count of keys with a time to live where a reader can see
/// it without the lock.
pub struct ShardWrite<'a> {
    map: std::mem::ManuallyDrop<parking_lot::RwLockWriteGuard<'a, ShardMap>>,
    lock: &'a ShardLock,
}

impl std::ops::Deref for ShardWrite<'_> {
    type Target = ShardMap;
    #[inline(always)]
    fn deref(&self) -> &ShardMap {
        &self.map
    }
}

impl std::ops::DerefMut for ShardWrite<'_> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut ShardMap {
        &mut self.map
    }
}

impl Drop for ShardWrite<'_> {
    #[inline(always)]
    fn drop(&mut self) {
        self.release(false);
    }
}

impl ShardWrite<'_> {
    /// Let go of the shard as dropping the lock does, but give it straight
    /// to a thread parked waiting for it, if there is one, instead of
    /// leaving it to whoever takes it first. For a thread that takes the
    /// same shard again at once, as active defrag does between its batches
    /// (#240): with a plain unlock it gets the lock back before a waiting
    /// client is woken. With nobody waiting it costs what a plain unlock
    /// does.
    #[inline]
    pub fn unlock_fair(self) {
        std::mem::ManuallyDrop::new(self).release(true);
    }

    #[inline(always)]
    fn release(&mut self, fair: bool) {
        // Before the lock is released. Its line is this thread's already:
        // the lock's word is beside it.
        let ttls = self.map.ttl_len();
        if self.lock.ttls.load(Ordering::Relaxed) != ttls {
            self.lock.ttls.store(ttls, Ordering::Release);
        }
        let keys = self.map.len();
        if self.lock.keys.load(Ordering::Relaxed) != keys {
            self.lock.keys.store(keys, Ordering::Release);
        }
        if self.map.has_to_announce() {
            return self.unlock_and_announce(fair);
        }
        // SAFETY: released once, here; `map` is not used after.
        unsafe { self.unlock(fair) };
    }

    /// # Safety
    /// Once, and `map` is not used after.
    #[inline(always)]
    unsafe fn unlock(&mut self, fair: bool) {
        if fair {
            // SAFETY: the caller's.
            let map = unsafe { std::mem::ManuallyDrop::take(&mut self.map) };
            parking_lot::RwLockWriteGuard::unlock_fair(map);
        } else {
            // SAFETY: the caller's.
            unsafe { std::mem::ManuallyDrop::drop(&mut self.map) };
        }
    }

    /// Let go of the shard, then say what the writes under the lock left
    /// to be said ([`ShardLock::announce`]).
    #[cold]
    #[inline(never)]
    fn unlock_and_announce(&mut self, fair: bool) {
        let left = self.map.take_left();
        // SAFETY: released once, here, from `release`; `map` is not used
        // after.
        unsafe { self.unlock(fair) };
        self.lock.announce(&left);
    }
}

/// Let go of every shard of `held`, then say what the writes under their
/// locks left to be said ([`ShardLock::announce`]): how a writer that holds
/// several shards at once lets go of them.
///
/// Dropped one by one, the first shard let go of announced while the others
/// were still held. Announcing takes the indexes' lock and reads the key's
/// shard, so a writer of several shards waited for the indexes with a shard
/// held, another announcer held the indexes and waited for that shard, and
/// with something waiting to write the indexes between them neither moved.
pub fn unlock_together<'a>(held: impl IntoIterator<Item = ShardWrite<'a>>) {
    let mut left = Vec::new();
    for mut shard in held {
        if shard.map.has_to_announce() {
            left.push((shard.lock, shard.map.take_left()));
        }
    }
    for (lock, left) in left {
        lock.announce(&left);
    }
}

impl ShardLock {
    pub fn new(map: ShardMap) -> Self {
        ShardLock {
            ttls: AtomicUsize::new(map.ttl_len()),
            keys: AtomicUsize::new(map.len()),
            map: RwLock::new(map),
            place: std::sync::OnceLock::new(),
            growth_seen: AtomicU64::new(u64::MAX),
        }
    }

    #[inline(always)]
    pub fn read(&self) -> parking_lot::RwLockReadGuard<'_, ShardMap> {
        self.map.read()
    }

    /// [`ShardLock::read`], or `None` at once while a writer holds or awaits it.
    #[inline(always)]
    pub fn try_read(&self) -> Option<parking_lot::RwLockReadGuard<'_, ShardMap>> {
        self.map.try_read()
    }

    /// What writes under this shard's lock left to be said, said with no
    /// shard held: the keys past their time that they put new values over
    /// are expired, with their events, watches, caches and indexes, and
    /// their `DEL` propagated, all before the write's own
    /// (`expiry::written_over`); and the documents they took out or wrote
    /// over leave their indexes (`vector::documents_left`).
    #[cold]
    #[inline(never)]
    fn announce(&self, left: &[(shard_map::ToSay, Key)]) {
        let Some(&(store, db)) = self.place.get() else {
            return;
        };
        let of = |what: shard_map::ToSay| {
            left.iter()
                .filter(move |(said, _)| *said == what)
                .map(|(_, key)| key)
        };
        if of(shard_map::ToSay::PastItsTime).next().is_some() {
            let keys: Vec<Key> = of(shard_map::ToSay::PastItsTime).cloned().collect();
            crate::expiry::written_over(store, db, &keys);
        }
        if of(shard_map::ToSay::Document).next().is_some() {
            // By what each key holds now: a command that took a document
            // out and put it back under the lock lost nothing.
            let documents = of(shard_map::ToSay::Document).map(|key| key.as_bytes());
            crate::vector::documents_left(store, db, documents, |key| {
                self.map.read().document_at(key)
            });
        }
    }

    /// [`ShardLock::write`], if nobody holds the shard now; `None` at once
    /// if somebody does.
    #[inline(always)]
    pub fn try_write(&self) -> Option<ShardWrite<'_>> {
        let map = self.map.try_write()?;
        Some(ShardWrite {
            map: std::mem::ManuallyDrop::new(map),
            lock: self,
        })
    }

    /// [`ShardLock::write`] for a writer that holds no other shard and
    /// found this one busy: it looks again, for up to [`SPIN_FOR`], before
    /// it sleeps until the shard is let go of.
    ///
    /// A shard is held for a few microseconds at a time. A thread that goes
    /// to sleep on it is woken some tens of microseconds after it is let go
    /// of, and the connections it serves wait with it: `MSET`s of keys in
    /// many shards spent more time asleep than holding them.
    #[cold]
    #[inline(never)]
    pub fn write_after_spinning(&self) -> ShardWrite<'_> {
        let started = std::time::Instant::now();
        loop {
            for _ in 0..32 {
                std::hint::spin_loop();
            }
            if !self.map.is_locked()
                && let Some(guard) = self.try_write()
            {
                return guard;
            }
            if started.elapsed() >= SPIN_FOR {
                return self.write();
            }
        }
    }

    #[inline(always)]
    pub fn write(&self) -> ShardWrite<'_> {
        let map = self.map.write();
        ShardWrite {
            map: std::mem::ManuallyDrop::new(map),
            lock: self,
        }
    }

    /// No key in this shard has a time to live, as of the last write to
    /// it. Costs one load and takes no lock. A writer giving the first one
    /// a time at this moment is not seen, exactly as if this had been asked
    /// a moment earlier.
    #[inline(always)]
    pub fn holds_no_ttl(&self) -> bool {
        self.ttls.load(Ordering::Acquire) == 0
    }

    /// The shard holds no key, as of the last write to it. One load, no
    /// lock: what eviction asks of every shard of every database before it
    /// samples, on every write while memory is full.
    #[inline(always)]
    pub fn holds_no_keys(&self) -> bool {
        self.keys.load(Ordering::Acquire) == 0
    }

    /// How many keys this shard holds, as of the last write to it, read
    /// without the lock.
    #[inline]
    pub fn key_count(&self) -> usize {
        self.keys.load(Ordering::Acquire)
    }

    /// How many of this shard's keys have a time to live, as of the last
    /// write to it, read without the lock.
    #[inline]
    pub fn ttl_count(&self) -> usize {
        self.ttls.load(Ordering::Acquire)
    }

    /// Give the table back the room of keys that have gone (#113).
    ///
    /// A hash table grows as keys come and does not shrink as they go:
    /// after a reshard moved half the keys away, or a big delete, each
    /// shard's table kept the size it had at its largest, and the memory of
    /// every empty slot. Called on each shard about once a second (see
    /// `commands::helpers::shrink_sparse_tables`), as Redis resizes its
    /// tables from its cron.
    ///
    /// A table holding no more than 4/9 of what it has room for is shrunk
    /// to its keys and an eighth more, and so is the list of the keys with
    /// a time to live. Tables grow by doubling, so the smallest one with
    /// that room has room for less than twice it: a table just shrunk, and
    /// one just grown, are never sparse enough to shrink, and a shard does
    /// not go back and forth unless its keys do, by more than an eighth.
    /// The rehash holds the shard's lock no longer than the growth it
    /// undoes did. Returns whether it shrank.
    pub fn shrink_if_sparse(&self) -> bool {
        if !self.read().is_sparse() {
            return false;
        }
        let mut m = self.write();
        if !m.is_sparse() {
            return false;
        }
        let keep = m.len() + m.len() / 8;
        m.shrink_to(keep);
        true
    }

    /// Finish the growth of a table that writes have stopped moving on
    /// (`ShardMap::make_room`): so that it ends, and looks that miss stop
    /// looking in two tables, when the writes to the shard stop. Called on
    /// each shard about once a second, with the shrinking. Returns whether
    /// the table was growing.
    ///
    /// A growth that writes moved on by at least a turn's worth of keys
    /// since the last call, or that began since, is left to them: they
    /// finish it at their pace, and this thread taking the shard's lock
    /// again and again, as a write lets go of it, is what made writes
    /// wait. One that writes moved less than that, a shard written to a
    /// few times a second or not at all, is finished here: left to such
    /// writes, a growth of 230,000 keys would take hours, every look that
    /// misses looking in two tables meanwhile. Taken in turns of
    /// [`GROWTH_BACKGROUND_STEP`] keys, each handed straight to a writer
    /// waiting for the shard, if there is one: the loop would otherwise
    /// take it again before the writer woke up, and a pipeline of writes
    /// waited for the whole growth, 12 ms a shard of 230,000 keys (#752).
    pub fn step_growth(&self) -> bool {
        let left = {
            let map = self.read();
            if !map.is_growing() {
                // The next growth's first look finds it begun since.
                self.growth_seen.store(u64::MAX, Ordering::Relaxed);
                return false;
            }
            map.growth_left() as u64
        };
        let before = self.growth_seen.swap(left, Ordering::Relaxed);
        // `None`: a growth begun since the last look, or more left than
        // then, which only a growth begun since can have.
        let moved = before.checked_sub(left);
        if moved.is_none_or(|moved| moved >= GROWTH_BACKGROUND_STEP as u64) {
            return true;
        }
        loop {
            // Not `write`: moving keys changes no count a writer leaves,
            // and leaves nothing to announce.
            let mut map = self.map.write();
            let done = map.step_growth(GROWTH_BACKGROUND_STEP);
            parking_lot::RwLockWriteGuard::unlock_fair(map);
            if done {
                return true;
            }
        }
    }
}

impl ShardLock {
    /// [`ShardMap::sweep_ttl`] until the sweep is done, `steps` keys for
    /// each hold of the lock, each handed straight to a writer waiting for
    /// the shard, if there is one. The expiry thread took the lock back
    /// before the writer it woke could, again and again: every 20 s, a
    /// pipeline of writes to a shard of 550,000 keys with a time to live
    /// waited for the whole sweep, and a `PING` on another connection up
    /// to 40 ms (#752). Moving keys between the list's parts changes no
    /// count a writer leaves, and leaves nothing to announce.
    pub fn sweep_ttl(&self, now: u64, steps: usize) {
        loop {
            let mut map = self.map.write();
            let done = map.sweep_ttl(now, steps);
            parking_lot::RwLockWriteGuard::unlock_fair(map);
            if done {
                return;
            }
        }
    }
}

/// Keys [`ShardLock::step_growth`] moves for each hold of a shard's lock:
/// tens of microseconds.
const GROWTH_BACKGROUND_STEP: usize = 512;

impl Default for ShardLock {
    fn default() -> Self {
        Self::new(ShardMap::new())
    }
}

/// A key kept outside the keyspace (the keyspace keeps its keys in their
/// entries): any bytes, inline when there are twenty-four or fewer, as
/// nearly every key is, and on the heap only past that. See
/// [`crate::key_bytes`].
pub type Key = crate::key_bytes::KeyBytes;

pub type Shard = Arc<ShardLock>;
pub type Db = Arc<Vec<Shard>>;
pub type Store = Arc<Vec<Db>>;

// Global label index for TimeSeries: "label=value" -> set of ts keys
pub type TsLabelIndex = AHashMap<String, AHashSet<String>>;
pub type SharedTsIndex = Arc<RwLock<TsLabelIndex>>;

pub fn new_ts_index() -> SharedTsIndex {
    Arc::new(RwLock::new(AHashMap::new()))
}

pub fn new_store(dbs: usize) -> Store {
    let num_shards = num_shards();
    // let total_shards = dbs * num_shards;
    // println!("Using {total_shards} shards");

    let dbs = (0..dbs)
        .map(|_| {
            let shards = (0..num_shards)
                .map(|_| Arc::new(ShardLock::default()))
                .collect::<Vec<_>>();
            Arc::new(shards)
        })
        .collect::<Vec<_>>();

    let store = Arc::new(dbs);
    let id = Arc::as_ptr(&store) as *const () as usize;
    for (db, shards) in store.iter().enumerate() {
        for shard in shards.iter() {
            let _ = shard.place.set((id, db));
        }
    }
    store
}

macro_rules! mem_swap_rwlock_maps {
    ($a:expr, $b:expr) => {
        std::mem::swap(&mut *$a.write(), &mut *$b.write());
    };
}

/// What a flush handed back, so the caller can decide whether it is worth
/// asking the allocator to return pages to the OS.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Flushed {
    /// Entries removed: keys.
    pub entries: usize,
    /// Keys removed.
    pub keys: usize,
    /// Bucket slots whose backing allocation was freed. Zero when every shard
    /// took the keep-capacity path.
    pub slots_released: usize,
}

impl std::ops::AddAssign for Flushed {
    fn add_assign(&mut self, rhs: Self) {
        self.entries += rhs.entries;
        self.keys += rhs.keys;
        self.slots_released += rhs.slots_released;
    }
}

/// Bucket-slot capacity at or above which a flush drops a shard's table
/// instead of just emptying it.
///
/// `HashMap::clear()` keeps the bucket array at its high-water capacity. For a
/// large keyspace that is the single biggest thing a flush fails to give back —
/// 1.7M keys leave ~100 MB of empty tables resident, which no `MEMORY PURGE`
/// can reclaim because the process still owns them.
///
/// Dropping unconditionally would be worse for the common case though: the test
/// suite issues `FLUSHALL` before every test and benchmarks flush between runs,
/// where the tables are a few dozen slots, freeing them returns nothing to the
/// OS (the allocation is far below the mmap threshold), and the next fill pays
/// to grow them back from zero. So small tables keep the old behaviour and only
/// tables big enough to matter are released.
const SHARD_RELEASE_MIN_CAPACITY: usize = 128;

/// Entry count at or above which a flush is worth a `malloc_trim`.
///
/// The key strings and values freed by a flush are small allocations that glibc
/// parks in its arena free lists, so they stay resident until something asks for
/// them back. Trimming a nearly-empty heap costs little but is pure overhead in
/// the flush-between-tests loop, hence the floor.
const TRIM_MIN_ENTRIES: usize = 4096;

impl Flushed {
    /// Whether this flush freed enough for a `malloc_trim` to pay for itself.
    pub fn should_trim(&self) -> bool {
        self.slots_released > 0 || self.entries >= TRIM_MIN_ENTRIES
    }
}

/// Empty one shard, releasing its table when the table is large enough to be
/// worth releasing. See [`SHARD_RELEASE_MIN_CAPACITY`].
fn clear_shard_map(map: &mut ShardMap) -> Flushed {
    let entries = map.len();
    let capacity = map.capacity();
    if capacity >= SHARD_RELEASE_MIN_CAPACITY {
        *map = ShardMap::default();
        Flushed {
            entries,
            slots_released: capacity,
            ..Flushed::default()
        }
    } else {
        map.clear();
        Flushed {
            entries,
            ..Flushed::default()
        }
    }
}

/// Empty every shard of one database. Used by `FLUSHDB`.
pub fn clear_db(db: &Db) -> Flushed {
    let mut total = Flushed::default();
    for shard in db.iter() {
        total += clear_shard_map(&mut shard.write());
    }
    total.keys = total.entries;
    total
}

/// The values of one database, taken out of it to be freed elsewhere: what
/// `FLUSHDB ASYNC` and `FLUSHALL ASYNC` hand to the lazyfree thread. A shard
/// keeps a small table, as [`clear_shard_map`] does.
pub fn take_db(db: &Db) -> (Vec<ShardMap>, Flushed) {
    let mut taken = Vec::with_capacity(db.len());
    let mut total = Flushed::default();
    for shard in db.iter() {
        let mut map = shard.write();
        let capacity = map.capacity();
        total.entries += map.len();
        taken.push(if capacity >= SHARD_RELEASE_MIN_CAPACITY {
            total.slots_released += capacity;
            std::mem::take(&mut *map)
        } else {
            std::mem::replace(&mut *map, ShardMap::with_capacity(capacity))
        });
    }
    total.keys = total.entries;
    (taken, total)
}

/// Empty every database. Used by `FLUSHALL` and `CLUSTER RESET HARD`.
pub fn clear_store(store: &Store) -> Flushed {
    let mut total = Flushed::default();
    for db in store.iter() {
        total += clear_db(db);
    }
    total
}

#[inline]
pub fn clear_ts_label_index(ts: &SharedTsIndex) {
    ts.write().clear();
}

/// Rebuild the time-series label index from the series actually stored.
///
/// The index is derived state: it is maintained by `TS.CREATE` / `TS.ALTER`
/// as they run and is not part of a snapshot. Nothing rebuilt it after a
/// snapshot load or a replica full sync, so `TS.MGET` / `TS.MRANGE` /
/// `TS.QUERYINDEX` — everything that selects series by label — matched nothing
/// on a restarted server or a freshly synced replica, while the series
/// themselves were all present.
///
/// An error if a series on disk could not be read: it would be found by none of its
/// labels.
pub fn rebuild_ts_label_index(store: &Store, ts: &SharedTsIndex) -> std::io::Result<()> {
    *ts.write() = ts_labels(store)?;
    Ok(())
}

/// The labels of the series in `store`. Those on disk are read for it: with no lock
/// held, nor writes.
pub fn ts_labels(store: &Store) -> std::io::Result<TsLabelIndex> {
    let mut index = TsLabelIndex::new();
    let mut add = |key: &[u8], series: &crate::types::TsInner| {
        for (label, label_value) in series.labels.iter() {
            index
                .entry(format!("{label}={label_value}"))
                .or_default()
                .insert(crate::key_bytes::text_of(key).into_owned());
        }
    };
    for db in store.iter() {
        for shard in db.iter() {
            for (key, value) in shard.read().iter() {
                if let ValueRef::TimeSeries(series) = value {
                    add(key, &series.read());
                }
            }
        }
    }
    crate::snapshot::on_disk::series_on_disk(store, add)?;
    Ok(index)
}

/// Swap every shard HashMap between `live` and `staging`; layouts must match (same databases / shards).
pub fn swap_kv_with_staging(live: &Store, staging: &Store) {
    assert_eq!(live.len(), staging.len(), "staging store db count mismatch");
    for (db_live, db_staging) in live.iter().zip(staging.iter()) {
        assert_eq!(
            db_live.len(),
            db_staging.len(),
            "staging shard count mismatch"
        );
        for (s_live, s_staging) in db_live.iter().zip(db_staging.iter()) {
            mem_swap_rwlock_maps!(s_live, s_staging);
        }
    }
}

#[cfg(test)]
mod flush_tests {
    use super::*;
    use crate::types::KiviDBValue;

    fn val() -> KiviDBValue {
        KiviDBValue::String(crate::types::SharedBytes::from(&b"v"[..]))
    }

    fn fill(store: &Store, db_index: usize, count: usize) {
        for i in 0..count {
            let key = format!("flush-key-{i:012}");
            get_shard(&store[db_index], &key)
                .write()
                .insert(key.as_str(), val());
        }
    }

    fn total(db: &Db) -> (usize, usize) {
        db.iter().fold((0, 0), |(len, cap), s| {
            let m = s.read();
            (len + m.len(), cap + m.capacity())
        })
    }

    /// A growth in steps that writes stop in the middle of is finished by
    /// the expiry thread's sweep; one that writes move on is left to them
    /// (#752).
    #[test]
    fn a_growth_writes_leave_is_finished_in_the_background() {
        let shard = ShardLock::new(ShardMap::new());
        let mut n = 0;
        while !shard.read().is_growing() {
            shard.write().insert(format!("k{n}").as_str(), val());
            n += 1;
        }
        // The first look: a growth begun since the last.
        assert!(shard.step_growth());
        assert!(shard.read().is_growing());
        // Moved on by a turn's worth of keys since the last look: left to
        // the writes.
        let left = shard.read().growth_left();
        while shard.read().growth_left() + GROWTH_BACKGROUND_STEP > left {
            shard.write().insert(format!("more{n}").as_str(), val());
            n += 1;
        }
        assert!(shard.read().is_growing());
        assert!(shard.step_growth());
        assert!(shard.read().is_growing());
        // A write or two since: too slow, finished here.
        shard.write().insert("one more", val());
        n += 1;
        assert!(shard.step_growth());
        assert!(!shard.read().is_growing());
        assert_eq!(shard.read().len(), n);
        assert!(!shard.step_growth());
        // And one no write moves at all.
        while !shard.read().is_growing() {
            shard.write().insert(format!("more{n}").as_str(), val());
            n += 1;
        }
        assert!(shard.step_growth());
        assert!(shard.read().is_growing());
        assert!(shard.step_growth());
        assert!(!shard.read().is_growing());
        assert_eq!(shard.read().len(), n);
    }

    /// The bug this guards: `clear()` empties a shard but keeps its bucket array
    /// at high-water capacity, so flushing a large keyspace leaves the tables
    /// resident and no `MEMORY PURGE` can get them back.
    #[test]
    fn clear_db_releases_large_shard_tables() {
        let store = new_store(1);
        // Enough keys that every shard lands well above the release floor.
        fill(&store, 0, SHARD_RELEASE_MIN_CAPACITY * num_shards() * 4);

        let (len_before, cap_before) = total(&store[0]);
        assert!(len_before > 0);
        assert!(cap_before >= SHARD_RELEASE_MIN_CAPACITY);

        let flushed = clear_db(&store[0]);

        let (len_after, cap_after) = total(&store[0]);
        assert_eq!(len_after, 0, "flush must remove every key");
        assert_eq!(cap_after, 0, "flush must hand the bucket arrays back");
        assert_eq!(flushed.entries, len_before);
        assert_eq!(flushed.slots_released, cap_before);
        assert!(flushed.should_trim());
    }

    /// The flip side: the suite runs `FLUSHALL` before every test and benchmarks
    /// flush between runs. Those tables are tiny, freeing them returns nothing to
    /// the OS, and dropping them would make the next fill pay to grow from zero.
    #[test]
    fn clear_db_keeps_small_shard_tables() {
        let store = new_store(1);
        fill(&store, 0, 8);

        let (_, cap_before) = total(&store[0]);
        let flushed = clear_db(&store[0]);
        let (len_after, cap_after) = total(&store[0]);

        assert_eq!(len_after, 0, "flush must remove every key");
        assert_eq!(cap_after, cap_before, "small tables keep their capacity");
        assert_eq!(flushed.slots_released, 0);
        assert!(
            !flushed.should_trim(),
            "a handful of keys must not trigger a malloc_trim"
        );
    }

    #[test]
    fn clear_store_empties_every_db_and_its_times_to_live() {
        let store = new_store(4);
        for db in 0..4 {
            fill(&store, db, 64);
            let key = format!("flush-key-{:012}", 7);
            assert!(get_shard(&store[db], &key).write().set_expires(&key, 1));
        }

        let flushed = clear_store(&store);

        assert_eq!(flushed.entries, 4 * 64);
        for db in 0..4 {
            assert_eq!(total(&store[db]).0, 0, "db{db} still has keys");
            assert!(
                store[db]
                    .iter()
                    .all(|s| s.holds_no_ttl() && s.read().ttl_len() == 0),
                "db{db} still has times to live"
            );
        }
    }

    /// `FLUSHDB` is scoped to the selected database.
    #[test]
    fn clear_db_leaves_other_dbs_alone() {
        let store = new_store(2);
        fill(&store, 0, 32);
        fill(&store, 1, 32);

        clear_db(&store[0]);

        assert_eq!(total(&store[0]).0, 0);
        assert_eq!(total(&store[1]).0, 32, "FLUSHDB must not touch other dbs");
    }

    /// A flush big enough to matter is worth a trim even when every individual
    /// table stayed under the release floor.
    #[test]
    fn should_trim_tracks_entry_volume() {
        assert!(!Flushed::default().should_trim());
        assert!(
            !Flushed {
                entries: TRIM_MIN_ENTRIES - 1,
                slots_released: 0,
                ..Flushed::default()
            }
            .should_trim()
        );
        assert!(
            Flushed {
                entries: TRIM_MIN_ENTRIES,
                slots_released: 0,
                ..Flushed::default()
            }
            .should_trim()
        );
        assert!(
            Flushed {
                entries: 1,
                slots_released: 1,
                ..Flushed::default()
            }
            .should_trim()
        );
    }

    /// Flushing must leave the shards usable, not just empty.
    #[test]
    fn store_is_writable_after_flush() {
        let store = new_store(1);
        fill(&store, 0, SHARD_RELEASE_MIN_CAPACITY * num_shards() * 4);
        clear_db(&store[0]);

        fill(&store, 0, 100);
        assert_eq!(total(&store[0]).0, 100);
        let key = "flush-key-000000000042".to_string();
        assert!(get_shard(&store[0], &key).read().contains_key(key.as_str()));
    }
}

#[cfg(test)]
mod staging_swap_tests {
    use super::*;
    use crate::types::KiviDBValue;

    /// Full-resync uses swap so live never serves an empty cleared map while RDB is on the wire.
    #[test]
    fn swap_kv_with_staging_moves_staging_maps_into_live() {
        let live = new_store(1);
        let staging = new_store(1);
        let k = "swap-key";
        let val = KiviDBValue::String(crate::types::SharedBytes::from(&b"from-staging"[..]));
        get_shard(&staging[0], k).write().insert(k, val);
        assert!(get_shard(&live[0], k).read().get(k).is_none());
        swap_kv_with_staging(&live, &staging);
        match get_shard(&live[0], k)
            .read()
            .get(k)
            .expect("key on live after swap")
        {
            ValueRef::String(b) => assert_eq!(&b[..], b"from-staging"),
            _ => panic!("expected string value"),
        }
    }

    #[test]
    fn a_swap_moves_times_to_live_with_their_keys() {
        let live = new_store(1);
        let staging = new_store(1);
        let k = "exp-key";
        let val = KiviDBValue::String(crate::types::SharedBytes::from(&b"v"[..]));
        get_shard(&staging[0], k)
            .write()
            .insert_expiring(k, val, Some(1_234));
        assert!(!get_shard(&staging[0], k).holds_no_ttl());
        swap_kv_with_staging(&live, &staging);
        assert_eq!(get_shard(&live[0], k).read().expires(k), Some(1_234));
        assert!(!get_shard(&live[0], k).holds_no_ttl());
        assert!(get_shard(&staging[0], k).holds_no_ttl());
    }
}

#[cfg(test)]
mod shrink_tests {
    use super::*;
    use crate::types::KiviDBValue;

    fn table(keys: usize) -> ShardLock {
        let mut map = ShardMap::new();
        for i in 0..keys {
            map.insert(
                format!("key-{i}"),
                KiviDBValue::String(crate::types::SharedBytes::from(i.to_string().as_str())),
            );
        }
        ShardLock::new(map)
    }

    fn value(map: &ShardLock, key: &str) -> Option<Vec<u8>> {
        match map.read().get(key) {
            Some(ValueRef::String(b)) => Some(b.to_vec()),
            _ => None,
        }
    }

    #[test]
    fn a_table_keys_have_mostly_left_shrinks_once() {
        let map = table(100_000);
        let grown = map.read().capacity();
        for i in (0..100_000).filter(|i| i % 10 != 0) {
            map.write().remove(&format!("key-{i}"));
        }
        assert!(map.shrink_if_sparse());
        let shrunk = map.read().capacity();
        assert!(shrunk * 4 < grown, "{grown} -> {shrunk}");
        assert!(shrunk >= 10_000 + 10_000 / 8, "no room left: {shrunk}");
        assert_eq!(map.read().len(), 10_000);
        assert_eq!(value(&map, "key-990"), Some(b"990".to_vec()));
        // Not again until more keys go.
        assert!(!map.shrink_if_sparse());
    }

    #[test]
    fn a_list_of_times_to_live_most_have_left_shrinks() {
        let map = table(10_000);
        for i in 0..10_000 {
            map.write().set_expires(&format!("key-{i}"), u64::MAX / 2);
        }
        let grown = {
            let m = map.read();
            assert_eq!(m.ttl_len(), 10_000);
            m.ttl_len()
        };
        for i in (0..10_000).filter(|i| i % 10 != 0) {
            assert!(map.write().persist(&format!("key-{i}")));
        }
        // The table is full; the list is not.
        assert!(map.shrink_if_sparse());
        assert_eq!(map.read().ttl_len(), 1_000);
        assert_eq!(map.read().len(), 10_000);
        assert_eq!(map.read().expires("key-990"), Some(u64::MAX / 2));
        assert_eq!(map.read().expires("key-991"), None);
        assert!(grown > 1_000);
        assert!(!map.shrink_if_sparse());
    }

    #[test]
    fn full_small_and_just_grown_tables_are_left_alone() {
        let map = table(100_000);
        assert!(!map.shrink_if_sparse());
        let small = table(100);
        small.write().clear();
        assert!(!small.shrink_if_sparse());
        // Grown by one key past its room: half empty, but not sparse.
        let map = table(0);
        let mut i = 0u64;
        loop {
            let before = map.read().capacity();
            map.write().insert_str(format!("key-{i}"), b"v");
            i += 1;
            if before >= 4096 && map.read().capacity() > before {
                break;
            }
        }
        assert!(!map.shrink_if_sparse());
    }
}

#[cfg(test)]
mod shard_lock_tests {
    use super::*;
    use crate::types::KiviDBValue;

    fn s() -> KiviDBValue {
        KiviDBValue::String(crate::types::SharedBytes::from(&b"v"[..]))
    }

    /// The count readers see without the lock follows every way a writer
    /// can give a key a time to live or take it away, because it is taken
    /// as the writer lets go.
    #[test]
    fn the_count_follows_what_writers_do() {
        let cell = ShardLock::default();
        assert!(cell.holds_no_ttl());
        assert!(cell.holds_no_keys());
        cell.write().insert_str("k", b"v");
        assert!(!cell.holds_no_keys());
        cell.write().remove("k");
        assert!(cell.holds_no_keys());
        // Times to come: a key past its time is absent to these writes.
        let t = u64::MAX / 2;

        cell.write().insert_expiring("a", s(), Some(t + 5));
        assert!(!cell.holds_no_ttl());

        cell.write().insert_str("b", b"x");
        cell.write().set_expires("b", t + 9);
        assert_eq!(cell.ttl_count(), 2);
        cell.write().remove("a");
        assert!(!cell.holds_no_ttl());
        // An overwrite keeps it; one that says so takes it away.
        cell.write().insert("b", s());
        assert_eq!(cell.read().expires("b"), Some(t + 9));
        cell.write().insert_expiring("b", s(), None);
        assert!(cell.holds_no_ttl());

        cell.write().insert_expiring("c", s(), Some(t + 1));
        assert!(cell.write().persist("c"));
        assert!(cell.holds_no_ttl());
        cell.write().set_expires("c", t + 3);
        cell.write().clear();
        assert!(cell.holds_no_ttl());

        // A write over a key past its time takes the old time away.
        cell.write().insert_expiring("d", s(), Some(1));
        assert_eq!(cell.ttl_count(), 1);
        cell.write().insert("d", s());
        assert!(cell.holds_no_ttl());
        assert_eq!(cell.read().expires("d"), None);
        cell.write().clear();

        // Swapped whole, as SWAPDB and a flush do.
        let other = ShardLock::default();
        other.write().insert_expiring("c", s(), Some(t + 2));
        std::mem::swap(&mut *cell.write(), &mut *other.write());
        assert!(!cell.holds_no_ttl());
        assert!(other.holds_no_ttl());
        assert!(!cell.holds_no_keys());
        assert!(other.holds_no_keys());
        assert_eq!(cell.read().ttl_len(), 1);
    }

    /// A fair unlock leaves the counts as dropping the lock does, on both
    /// ways out (a write over a key past its time takes the second), and
    /// lets go of the lock.
    #[test]
    fn a_fair_unlock_leaves_what_a_drop_does() {
        let cell = ShardLock::default();
        let mut map = cell.write();
        map.insert_expiring("a", s(), Some(u64::MAX / 2));
        map.unlock_fair();
        assert_eq!(cell.ttl_count(), 1);
        assert!(!cell.holds_no_keys());
        assert!(cell.map.try_write().is_some());

        cell.write().insert_expiring("d", s(), Some(1));
        assert_eq!(cell.ttl_count(), 2);
        let mut map = cell.write();
        map.insert("d", s());
        map.unlock_fair();
        assert_eq!(cell.ttl_count(), 1);
        assert_eq!(cell.read().expires("d"), None);
        assert!(cell.map.try_write().is_some());
    }
}

#[cfg(test)]
mod shard_by_slot_tests {
    use super::*;
    use crate::cluster::slot::key_hash_slot;

    /// In cluster mode a key's shard is its slot's: every key of a slot,
    /// hash tags and all, in one shard (#294). Called directly, not through
    /// the switch, which is the whole test process's.
    #[test]
    fn the_keys_of_a_slot_share_a_shard() {
        for shards in [1, 8, 64, 512] {
            for i in 0..2000 {
                let key = format!("key:{i}");
                let slot = key_hash_slot(key.as_bytes());
                assert_eq!(
                    shard_index_by_slot(shards, key.as_bytes()),
                    shard_of_slot(shards, slot)
                );
                let tagged = format!("{{{key}}}:other");
                assert_eq!(key_hash_slot(tagged.as_bytes()), slot);
                assert_eq!(
                    shard_index_by_slot(shards, tagged.as_bytes()),
                    shard_index_by_slot(shards, key.as_bytes())
                );
                assert!(shard_of_slot(shards, slot) < shards);
            }
        }
        // A node's slots are spread over every shard.
        let used: std::collections::HashSet<usize> =
            (0..16384u16).map(|slot| shard_of_slot(64, slot)).collect();
        assert_eq!(used.len(), 64);
    }

    /// A shard is picked in proportion to what it weighs; shards that weigh
    /// nothing never are, and with nothing anywhere, none is.
    #[test]
    fn shards_are_picked_by_weight() {
        // Weights 0, 0, 5, 0, 3.
        let totals = [0, 0, 5, 5, 8];
        let picks: Vec<_> = (0..16)
            .map(|r| pick_weighted(&totals, r).unwrap())
            .collect();
        assert_eq!(picks, [2, 2, 2, 2, 2, 4, 4, 4, 2, 2, 2, 2, 2, 4, 4, 4]);
        assert_eq!(pick_weighted(&[], 7), None);
        assert_eq!(pick_weighted(&[0, 0], 7), None);
    }
}

#[cfg(test)]
mod shard_hash_tests {
    use super::*;

    /// A key's shard is its 64-bit FNV-1a hash's, whatever its length.
    #[test]
    fn a_shard_is_the_keys_fnv_hash() {
        let bytes: Vec<u8> = (0..60u8).map(|i| i.wrapping_mul(37)).collect();
        for len in 0..bytes.len() {
            let hash = bytes[..len]
                .iter()
                .fold(0xcbf29ce484222325u64, |hash, &byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                });
            assert_eq!(
                shard_index_of_bytes(1 << 20, &bytes[..len]),
                hash as usize & 0xfffff
            );
        }
    }
}
