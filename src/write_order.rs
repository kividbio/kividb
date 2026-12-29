// src/write_order.rs
//
// Writes to one key reach replicas and the AOF in the order the store took
// them.
//
// A write has two halves: it changes the store under a shard lock, and then,
// with that lock released, hands its payload to the replication hub and the
// AOF. Two connections writing the *same key* at the same moment could do
// those halves crossed over — A changes the store, B changes the store, B
// hands over, A hands over. The master then holds A-then-B and every replica,
// and the AOF, B-then-A. For `SET` the last value differs; for `RPUSH` the
// order of the list; for `APPEND` the string. Nothing ever corrects it.
//
// Measured before this existed: six clients appending to one list, one
// replica, no faults of any kind — about 500 of 18 000 elements out of place
// on the replica, every run.
//
// The write gate (`write_gate`) does not prevent this: it is shared between
// writers, and exists to give a cutter a point with no write in flight.
//
// So a write that somebody is listening to holds a lock on each key it names,
// from before it touches the store until its payload is queued. The locks are
// stripes — a fixed table indexed by a hash of the key — so two writes to the
// same key always meet on the same lock, and writes to different keys almost
// never do. A write that names no key but changes many (`FLUSHALL`), and a
// script, which may touch keys it did not declare, take the write gate
// exclusively instead ([`write_gate::enter_exclusive`]).
//
// It is taken when nobody is listening too — no replica, no backlog, no AOF,
// no backup. There is then no second order to disagree with, but a write
// must still run whole before or after every other write to its keys, and
// not every command does all of its reading and writing under one hold of
// its shard's lock: `PFADD` read the registers under one and wrote them
// back under another, and two of them at once lost elements (#271). Holding
// the order of a key says nothing about propagating the write: whether
// anything is listening decides that, separately (`write_is_observed`).
//
// A few commands need less: they do the whole of their reading and writing
// of their one key under one hold of its shard's lock, so two of them on one
// key already run one before the other (`SADD`, `HSET`, `LPUSH`, `INCR`,
// `PFADD`, ...; see `handler::atomic_under_its_shard`). While nothing is
// listening, such a write takes its key's stripe *shared*
// ([`lock_key_shared`]): beside the others like it, which the shard orders,
// and never beside a write that holds the stripe whole — every other write,
// an expiry, an eviction, the field-expiry sweep. Holding one lock whole for
// the whole of every command on a hot key halved what one key could take
// (`SADD` 645k a second to 339k, 12 threads): the commands queued for it,
// one at a time, where the shard had let them overlap but for the moment
// each changes the value.

use parking_lot::{RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};

/// A power of two. Large enough that unrelated keys rarely share a stripe,
/// and small enough that the table (8 bytes a stripe) stays in the
/// processor's caches between writes of keys far apart: at 65,536 stripes a
/// write of a random key mostly waits for memory to bring it its stripe, 2 %
/// of the `SET`s of 1 KB values a second on one worker.
#[cfg(not(feature = "lua"))]
const STRIPES: usize = 4096;
/// With scripts, the keys of a hash tag have [`TAG_STRIPES`] stripes of
/// their own: a group for each lock of tags. See [`stripe_of`].
#[cfg(feature = "lua")]
const STRIPES: usize = crate::tag_locks::STRIPES * TAG_STRIPES;
/// A power of two. 128 bytes: what a script on one tag touches of the
/// table, however many keys it names.
#[cfg(feature = "lua")]
const TAG_STRIPES: usize = 16;

static STRIPE: [RwLock<()>; STRIPES] = [const { parking_lot::const_rwlock(()) }; STRIPES];

/// [`HELD`]: no guard on this thread.
const FREE: u8 = 0;
/// [`HELD`]: a guard that holds no stripe — of a write that names no key
/// (`FT.ALTER`, `FT.CREATE`), or [`held_exclusively`].
const NO_STRIPE: u8 = 1;
/// [`HELD`]: a guard that holds stripes.
const STRIPES_HELD: u8 = 2;

thread_local! {
    /// Set while this thread holds an [`OrderGuard`], so that a write made
    /// from inside another — a script's `redis.call`, the commands of a
    /// transaction applied as one — does not try to take a stripe its own
    /// thread already holds. One of [`FREE`], [`NO_STRIPE`] and
    /// [`STRIPES_HELD`].
    static HELD: Cell<u8> = const { Cell::new(FREE) };
}

/// Held by a write from before it touches the store until its replication /
/// AOF payload has been queued.
pub struct OrderGuard {
    /// The stripe of a single-key write — nearly all of them — held without
    /// allocating.
    _one: Option<RwLockWriteGuard<'static, ()>>,
    /// Or held shared, by a write that only has to keep the others out
    /// ([`lock_key_shared`]).
    _shared: Option<RwLockReadGuard<'static, ()>>,
    /// The stripes of a write of several keys.
    _stripes: Stripes,
    /// Whether this guard is the one that set [`HELD`].
    outermost: bool,
    /// Tied to the thread that took it.
    _not_send: PhantomData<*const ()>,
}

/// The stripes an [`OrderGuard`] holds for a write of several keys: whole
/// ([`lock_keys`], [`lock_keys_in`]) or shared ([`lock_keys_shared`]). One
/// field for both: a guard of one key, nearly every one, has nothing more to
/// drop than it had.
enum Stripes {
    None,
    Whole(#[allow(dead_code)] Vec<RwLockWriteGuard<'static, ()>>),
    Shared(#[allow(dead_code)] Vec<RwLockReadGuard<'static, ()>>),
}

impl OrderGuard {
    /// A guard that holds no stripe.
    fn holding_none(outermost: bool) -> Self {
        OrderGuard {
            _one: None,
            _shared: None,
            _stripes: Stripes::None,
            outermost,
            _not_send: PhantomData,
        }
    }
}

impl Drop for OrderGuard {
    fn drop(&mut self) {
        if self.outermost {
            HELD.with(|h| h.set(FREE));
        }
    }
}

/// The stripe of `key` in database `db`.
///
/// A command holds a stripe for a moment. A script that runs beside others
/// (`tag_locks`) holds the stripe of every key it was told until it ends, so
/// two scripts on different hash tags with one stripe in common run one
/// after the other, and the thread of the one that waits sleeps meanwhile.
/// The queues of a job system name a dozen keys each: with the keys spread
/// over the whole of 4096 stripes, eight queues have one pair in common on
/// average. So in a build with Lua a key with a tag has its stripe in the
/// group of its tag's lock (`tag_locks::stripe_of`): two tags have a stripe
/// in common only if they have that lock in common, and then their scripts
/// run one after the other whatever is done here. Writes from clients to the
/// keys of one tag wait for each other no more than they do for that lock,
/// which each of them holds as well.
fn stripe_of(db: usize, key: &[u8]) -> usize {
    let hash = xxhash_rust::xxh3::xxh3_64_with_seed(key, db as u64) as usize;
    #[cfg(feature = "lua")]
    if crate::tag_locks::may_carry_tag(key) {
        return stripe_in_group(key, hash);
    }
    hash & (STRIPES - 1)
}

/// [`stripe_of`] a key with a `{`. Out of line: most keys have none.
#[cfg(feature = "lua")]
#[inline(never)]
fn stripe_in_group(key: &[u8], hash: usize) -> usize {
    match crate::tag_locks::tag_of(key) {
        Some(tag) => crate::tag_locks::stripe_of(tag) * TAG_STRIPES + (hash & (TAG_STRIPES - 1)),
        None => hash & (STRIPES - 1),
    }
}

/// Take the order lock of every key in `keys`, in database `db`.
///
/// Stripes are taken in index order, so two writes that share several keys
/// cannot deadlock. Nested on one thread, it takes nothing: the outer write's
/// guard already orders everything this thread does until it is dropped.
pub fn lock_keys<'a>(db: usize, keys: impl Iterator<Item = &'a [u8]>) -> OrderGuard {
    if HELD.with(|h| h.get()) != FREE {
        return nested();
    }
    let mut keys = keys;
    let first = keys.next().map(|key| stripe_of(db, key));
    let held = if first.is_some() {
        STRIPES_HELD
    } else {
        NO_STRIPE
    };
    HELD.with(|h| h.set(held));
    let mut guard = OrderGuard::holding_none(true);
    match (first, keys.next()) {
        (None, _) => {}
        (Some(only), None) => guard._one = Some(STRIPE[only].write()),
        (Some(first), Some(second)) => {
            let mut stripes: Vec<usize> = vec![first, stripe_of(db, second)];
            stripes.extend(keys.map(|key| stripe_of(db, key)));
            stripes.sort_unstable();
            stripes.dedup();
            guard._stripes =
                Stripes::Whole(stripes.into_iter().map(|i| STRIPE[i].write()).collect());
        }
    }
    guard
}

/// The order lock of `key`, in database `db`, held shared: for a write that
/// nothing listens to, by a command that reads and writes its one key under
/// one hold of the key's shard lock, so that two such writes of the key are
/// ordered by the shard already (see the module). It waits for, and keeps
/// out, every write that holds the key's order whole ([`lock_keys`]): one
/// that reads the key under one hold of the shard and writes it under
/// another (`SUNIONSTORE`, `BITFIELD`), one that may empty it (`SREM`), an
/// expiry, an eviction. Nested, it takes nothing, as [`lock_keys`] does.
pub fn lock_key_shared(db: usize, key: &[u8]) -> OrderGuard {
    if HELD.with(|h| h.get()) != FREE {
        return nested();
    }
    HELD.with(|h| h.set(STRIPES_HELD));
    let mut guard = OrderGuard::holding_none(true);
    guard._shared = Some(STRIPE[stripe_of(db, key)].read());
    guard
}

/// [`lock_key_shared`] for a write of several keys that reads and writes all
/// of them under every one of their shards' locks at once (`MSET`,
/// `MSETNX`): two such writes to a key are ordered by its shard, so they
/// run beside each other, and neither runs beside a write that holds a
/// stripe of theirs whole. Stripes are taken in index order, as
/// [`lock_keys`] takes them, so the two cannot deadlock.
///
/// Taking them whole queued every `MSET` behind every other that shared one
/// of its ten stripes, for the whole of the command: with 1,200 clients
/// that wait was longer than the work.
pub fn lock_keys_shared<'a>(db: usize, keys: impl Iterator<Item = &'a [u8]>) -> OrderGuard {
    if HELD.with(|h| h.get()) != FREE {
        return nested();
    }
    let mut stripes: Vec<usize> = keys.map(|key| stripe_of(db, key)).collect();
    stripes.sort_unstable();
    stripes.dedup();
    let held = if stripes.is_empty() {
        NO_STRIPE
    } else {
        STRIPES_HELD
    };
    HELD.with(|h| h.set(held));
    let mut guard = OrderGuard::holding_none(true);
    guard._stripes = Stripes::Shared(stripes.into_iter().map(|i| STRIPE[i].read()).collect());
    guard
}

/// [`lock_keys`] for keys of several databases, each `(db, key)`: for a
/// write that puts a key in another database than the one it names it in
/// (`MOVE`, `COPY ... DB`). Its record is then ordered against the writes to
/// the key in either database, the expiry of the key where it went among
/// them: one that took the key there before the `MOVE` was queued sent its
/// `DEL` ahead of the `MOVE`, and the replica, and a replay of the AOF, kept
/// the key there for good.
pub fn lock_keys_in<'a>(keys: impl Iterator<Item = (usize, &'a [u8])>) -> OrderGuard {
    if HELD.with(|h| h.get()) != FREE {
        return nested();
    }
    let mut stripes: Vec<usize> = keys.map(|(db, key)| stripe_of(db, key)).collect();
    stripes.sort_unstable();
    stripes.dedup();
    let held = if stripes.is_empty() {
        NO_STRIPE
    } else {
        STRIPES_HELD
    };
    HELD.with(|h| h.set(held));
    let mut guard = OrderGuard::holding_none(true);
    guard._stripes = Stripes::Whole(stripes.into_iter().map(|i| STRIPE[i].write()).collect());
    guard
}

/// For the thread that puts values on disk (`store::demote`): whether a key may
/// have been written since it asked. A collection changes with its entry staying
/// the same, so only its writers can tell. A flag for each of so many groups of
/// keys: by the key alone and not its database, which `SWAPDB` may change
/// meanwhile. Another key of the group has the same flag, and the value is then
/// left for later.
static WRITTEN: [AtomicBool; WRITTEN_FLAGS] = [const { AtomicBool::new(false) }; WRITTEN_FLAGS];
const WRITTEN_FLAGS: usize = 4096;

/// Which group `key` is in.
pub fn write_group(key: &[u8]) -> usize {
    xxhash_rust::xxh3::xxh3_64(key) as usize & (WRITTEN_FLAGS - 1)
}

fn written_flag(key: &[u8]) -> &'static AtomicBool {
    &WRITTEN[write_group(key)]
}

/// A write to `key` is about to be made, with the key's order held, or the
/// command gate alone. Said only when values may be on disk.
pub fn writes(key: &[u8]) {
    written_flag(key).store(true, Ordering::Relaxed);
}

/// Begin to watch `key`, with its order held whole: [`written`] tells of the
/// writes from here on.
pub fn watch_writes(key: &[u8]) {
    written_flag(key).store(false, Ordering::Relaxed);
}

/// Whether `key` may have been written since [`watch_writes`], with its order held
/// whole: a write that has begun has ended.
pub fn written(key: &[u8]) -> bool {
    written_flag(key).load(Ordering::Relaxed)
}

/// Mark this thread as ordered without taking any stripe — for a write that
/// holds the write gate exclusively, and so has no other write to be ordered
/// against. Writes nested inside it then take nothing either.
pub fn held_exclusively() -> OrderGuard {
    let outermost = HELD.with(|h| {
        let free = h.get() == FREE;
        if free {
            h.set(NO_STRIPE);
        }
        free
    });
    OrderGuard::holding_none(outermost)
}

/// The order of one key, for a walk over many keys (the backfill of a
/// search index) that a command makes one key at a time: each key's write
/// order is held while the walk reads its value and indexes it, so that a
/// write to the key falls before the read, or after the indexing, and then
/// indexes the key itself.
///
/// Unlike [`lock_keys`], it takes the stripe from inside a guard that holds
/// none: the command's own, which names no key (`FT.ALTER`, `FT.CREATE`), or
/// [`held_exclusively`]'s. One stripe taken while none is held cannot
/// deadlock. Inside a guard that holds stripes (a transaction that also
/// writes keys) it takes nothing, as [`lock_keys`] would: the key's stripe
/// may be one of them.
pub fn lock_key_for_walk(db: usize, key: &[u8]) -> OrderGuard {
    match HELD.with(|h| h.get()) {
        FREE => lock_keys(db, std::iter::once(key)),
        NO_STRIPE => {
            let mut guard = OrderGuard::holding_none(false);
            guard._one = Some(STRIPE[stripe_of(db, key)].write());
            guard
        }
        _ => nested(),
    }
}

/// Wait for every write that holds the order of a key now, shared or
/// whole, to let go of it: each stripe taken whole and let go of at once,
/// one after another. For a change after which a write takes its key's
/// order whole where it took it shared before: the first search index
/// (`vector::Indexes::write_to_add`). A write that took a stripe before
/// this got to it has finished when this returns; one that takes it after
/// this let go of it sees what was done before this was called.
///
/// One stripe at a time, never two held: it cannot deadlock with a write
/// of several keys. Not on a thread that holds stripes ([`holds_stripes`]),
/// which would wait for itself, and which the caller asks first: there it
/// takes nothing. Skipping only that thread's own stripes would not do
/// either: a write holding another stripe may be waiting for one of them.
pub fn barrier() {
    if holds_stripes() {
        return;
    }
    for stripe in &STRIPE {
        drop(stripe.write());
    }
}

/// Whether this thread holds stripes, so that [`barrier`] cannot run on
/// it: a write of keys, or a script that runs beside others under its
/// keys' order (`tag_locks`).
pub fn holds_stripes() -> bool {
    HELD.with(|h| h.get()) == STRIPES_HELD
}

/// The guard of a write made from inside another: it takes nothing.
fn nested() -> OrderGuard {
    OrderGuard::holding_none(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn two_writes_to_one_key_take_turns() {
        let guard = lock_keys(0, [b"k".as_slice()].into_iter());
        let entered = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&entered);
        let other = crate::cpus::spawn(move || {
            let _guard = lock_keys(0, [b"other".as_slice(), b"k".as_slice()].into_iter());
            flag.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!entered.load(Ordering::SeqCst), "the second write got in");
        drop(guard);
        other.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));
    }

    #[test]
    fn shared_holds_of_one_key_overlap() {
        overlap(
            || lock_key_shared(0, b"s"),
            || drop(lock_key_shared(0, b"s")),
        );
    }

    /// `beside`, on a thread of its own, gets what it takes while `hold`'s
    /// guard is held. A `barrier` of another test queued on the stripe keeps
    /// new shared holds out until the guard is let go of, and would wait for
    /// it for ever if this joined the thread first: then the guard is let
    /// go of, and it is tried again.
    fn overlap(hold: impl Fn() -> OrderGuard, beside: fn()) {
        for _ in 0..100 {
            let held = hold();
            let (got, get) = std::sync::mpsc::channel();
            let other = crate::cpus::spawn(move || {
                beside();
                let _ = got.send(());
            });
            let overlapped = get.recv_timeout(Duration::from_millis(500)).is_ok();
            drop(held);
            other.join().unwrap();
            if overlapped {
                return;
            }
        }
        panic!("the second shared hold never got in beside the first");
    }

    #[test]
    fn a_shared_hold_and_a_whole_one_take_turns() {
        // The whole hold waits for the shared one.
        let shared = lock_key_shared(0, b"t");
        let entered = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&entered);
        let whole = crate::cpus::spawn(move || {
            let _guard = lock_keys(0, [b"t".as_slice()].into_iter());
            flag.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!entered.load(Ordering::SeqCst), "the whole hold got in");
        drop(shared);
        whole.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));

        // And the shared one for the whole one.
        let whole = lock_keys(0, [b"u".as_slice(), b"t".as_slice()].into_iter());
        let entered = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&entered);
        let shared = crate::cpus::spawn(move || {
            let _guard = lock_key_shared(0, b"t");
            flag.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!entered.load(Ordering::SeqCst), "the shared hold got in");
        drop(whole);
        shared.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));
    }

    /// Two writes of several keys that hold their keys' order shared run
    /// beside each other, and a write that holds one of those keys whole
    /// waits for both; nested, they take nothing.
    #[test]
    fn shared_holds_of_several_keys_overlap_and_keep_a_whole_one_out() {
        let keys = [b"ms:a".as_slice(), b"ms:b".as_slice(), b"ms:c".as_slice()];
        overlap(
            || lock_keys_shared(0, keys.into_iter()),
            || {
                drop(lock_keys_shared(
                    0,
                    [b"ms:c".as_slice(), b"ms:a".as_slice()].into_iter(),
                ))
            },
        );
        let first = lock_keys_shared(0, keys.into_iter());
        let entered = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&entered);
        let whole = crate::cpus::spawn(move || {
            let _guard = lock_keys(0, [b"ms:b".as_slice()].into_iter());
            flag.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!entered.load(Ordering::SeqCst), "the whole hold got in");
        let inner = lock_keys(0, [b"ms:a".as_slice()].into_iter());
        drop(inner);
        assert_eq!(HELD.with(|h| h.get()), STRIPES_HELD);
        drop(first);
        assert_eq!(HELD.with(|h| h.get()), FREE);
        whole.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));
    }

    #[test]
    fn a_shared_hold_nested_in_a_whole_one_takes_nothing() {
        let outer = lock_keys(0, [b"v".as_slice()].into_iter());
        // On this thread: it would wait for itself if it took the stripe.
        let inner = lock_key_shared(0, b"v");
        drop(inner);
        assert_eq!(HELD.with(|h| h.get()), STRIPES_HELD);
        drop(outer);
        assert_eq!(HELD.with(|h| h.get()), FREE);
        let shared = lock_key_shared(0, b"v");
        assert_eq!(HELD.with(|h| h.get()), STRIPES_HELD);
        let inner = lock_keys(0, [b"v".as_slice()].into_iter());
        drop(inner);
        // Nor does a walk's hold: the key's stripe may be the one held.
        drop(lock_key_for_walk(0, b"v"));
        drop(shared);
        assert_eq!(HELD.with(|h| h.get()), FREE);
    }

    #[test]
    fn a_write_to_a_key_in_two_databases_orders_both() {
        let guard = lock_keys_in([(0, b"m".as_slice()), (3, b"m".as_slice())].into_iter());
        let entered = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&entered);
        // An expiry of the key in database 3.
        let other = crate::cpus::spawn(move || {
            let _guard = lock_keys(3, [b"m".as_slice()].into_iter());
            flag.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!entered.load(Ordering::SeqCst), "the expiry got in");
        drop(guard);
        other.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));
    }

    #[test]
    fn writes_to_different_keys_do_not_wait() {
        // Different stripes, by construction of the names.
        let (a, b) = (b"order:a".as_slice(), b"order:b".as_slice());
        assert_ne!(stripe_of(0, a), stripe_of(0, b));
        let _guard = lock_keys(0, [a].into_iter());
        crate::cpus::spawn(move || {
            let _guard = lock_keys(0, [b].into_iter());
        })
        .join()
        .unwrap();
    }

    /// Two hash tags have a stripe in common only if they have the lock of
    /// tags in common: scripts on tags with locks of their own run beside
    /// each other, however many keys they name.
    #[cfg(feature = "lua")]
    #[test]
    fn tags_with_locks_of_their_own_share_no_stripe() {
        let mut lock_of = std::collections::HashMap::new();
        for tag in 0..500 {
            let name = format!("p{tag}");
            let lock = crate::tag_locks::stripe_of(name.as_bytes());
            for key in 0..100 {
                let key = format!("bull:{{{name}}}:{key}");
                let stripe = stripe_of(tag % 3, key.as_bytes());
                assert!(stripe < STRIPES);
                let first = *lock_of.entry(stripe).or_insert(lock);
                assert_eq!(first, lock, "{key} shares a stripe with another lock's tag");
            }
        }
    }

    /// The keys BullMQ's scripts name for eight queues, each queue under a
    /// hash tag of its own: no two queues have a stripe in common, so their
    /// scripts run beside each other.
    #[cfg(feature = "lua")]
    #[test]
    fn queues_under_different_tags_share_no_stripe() {
        let mut queue_of = std::collections::HashMap::new();
        for queue in 0..8 {
            for part in [
                "wait",
                "paused",
                "meta",
                "id",
                "completed",
                "failed",
                "delayed",
                "prioritized",
                "active",
                "stalled",
                "events",
                "marker",
                "pc",
                "limiter",
                "metrics:completed",
            ] {
                let key = format!("bull:{{p{queue}}}:{part}");
                let first = *queue_of
                    .entry(stripe_of(0, key.as_bytes()))
                    .or_insert(queue);
                assert_eq!(first, queue, "{key} shares a stripe with queue p{first}");
            }
        }
    }

    #[test]
    fn nested_and_repeated_keys_do_not_deadlock() {
        let outer = lock_keys(
            0,
            [b"n".as_slice(), b"n".as_slice(), b"m".as_slice()].into_iter(),
        );
        // The same key again, from inside: nothing is taken.
        let inner = lock_keys(0, [b"n".as_slice()].into_iter());
        drop(inner);
        // The outer guard is still the one in charge.
        assert_eq!(HELD.with(|h| h.get()), STRIPES_HELD);
        drop(outer);
        assert_eq!(HELD.with(|h| h.get()), FREE);

        let exclusive = held_exclusively();
        let inner = lock_keys(0, [b"n".as_slice()].into_iter());
        drop(inner);
        assert_eq!(HELD.with(|h| h.get()), NO_STRIPE);
        drop(exclusive);
        assert_eq!(HELD.with(|h| h.get()), FREE);
    }

    #[test]
    fn a_walk_inside_a_command_that_names_no_key_orders_each_key() {
        // The guard of `FT.ALTER`: no key, no stripe.
        let command = lock_keys(0, std::iter::empty());
        let walking = lock_key_for_walk(0, b"doc:1");
        let entered = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&entered);
        // An `HSET` of the key the walk is at.
        let write = crate::cpus::spawn(move || {
            let _guard = lock_keys(0, [b"doc:1".as_slice()].into_iter());
            flag.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!entered.load(Ordering::SeqCst), "the write got in");
        drop(walking);
        write.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));
        // The command's guard is still the one in charge.
        assert_eq!(HELD.with(|h| h.get()), NO_STRIPE);
        drop(command);
        assert_eq!(HELD.with(|h| h.get()), FREE);

        // Inside a guard with stripes it takes nothing: no deadlock on a
        // stripe this thread holds.
        let outer = lock_keys(0, [b"doc:1".as_slice()].into_iter());
        drop(lock_key_for_walk(0, b"doc:1"));
        drop(outer);
        // With nothing held, it is an ordinary guard.
        drop(lock_key_for_walk(0, b"doc:1"));
        assert_eq!(HELD.with(|h| h.get()), FREE);
    }

    #[test]
    fn opposite_key_orders_do_not_deadlock() {
        let threads: Vec<_> = (0..8)
            .map(|t| {
                crate::cpus::spawn(move || {
                    for i in 0..2000 {
                        let keys: [&[u8]; 3] = if (t + i) % 2 == 0 {
                            [b"x", b"y", b"z"]
                        } else {
                            [b"z", b"y", b"x"]
                        };
                        let _guard = lock_keys(0, keys.into_iter());
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
    }
}
