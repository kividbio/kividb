//! What happens when `maxmemory` is reached: Redis's `maxmemory-policy`.
//!
//! With `noeviction` — the default — a write that would use more memory is
//! refused. With any other policy the server deletes keys to make room for
//! it, choosing much as Redis does: it looks at a few keys picked at random
//! (`maxmemory-samples`), and again at the few it liked least the last
//! time, and deletes the one the policy likes least, until it is under the
//! limit or there is nothing left that the policy lets it delete. Every key
//! is as likely to be picked as any other (see `sample_shard`), and the keys
//! looked at again are read again, as they are now (see `KEPT`).
//!
//! | policy            | among                | deletes the one               |
//! |-------------------|----------------------|-------------------------------|
//! | `allkeys-lru`     | every key            | least recently used           |
//! | `allkeys-lfu`     | every key            | least frequently used         |
//! | `allkeys-lrm`     | every key            | least recently modified (8.6) |
//! | `allkeys-random`  | every key            | whichever comes up            |
//! | `volatile-lru`    | keys with a TTL      | least recently used           |
//! | `volatile-lfu`    | keys with a TTL      | least frequently used         |
//! | `volatile-lrm`    | keys with a TTL      | least recently modified       |
//! | `volatile-random` | keys with a TTL      | whichever comes up            |
//! | `volatile-ttl`    | keys with a TTL      | nearest to expiring           |
//!
//! When a key was last used (or modified), or how often, is kept in the
//! key's own entry, in one 32-bit word of its header, as Redis keeps it in
//! the object's `lru` field: see [`Access`]. It is written while a policy
//! that asks for it is selected, and whatever the policy while
//! `key-access-tracking yes` is set (as in Redis, so that `OBJECT IDLETIME`
//! answers under `noeviction`); by default, with a policy that does not ask
//! for it, a command pays one atomic load for all of this, and each of its lookups one thread-local load. The word
//! is written only when it changes, so a key read again and again within
//! the same second dirties its cache line once.
//!
//! **Where a use is written.** By the lookups the command makes anyway: the
//! dispatcher opens a `store::AccessScope` around the command with the
//! [`stamp`] a use writes, and the lookups that read or write a key write
//! it to the entry they find (see `store::access`). A command that only
//! asks about keys (`OBJECT`, `TYPE`, `TTL`, `EXISTS`, ...) opens one that
//! writes nothing. Two kinds of use are still written after the command, by
//! a second lookup of each key it names ([`used`]): a modification under
//! the LRM policies, which only the command's outcome tells; and the keys a
//! script declares, which its calls need not read.
//!
//! An eviction is a deletion like any other: replicas and the AOF are sent a
//! `DEL`, a `WATCH` on the key is tripped, clients caching it are told, and
//! `evicted` is published to keyspace subscribers.

use crate::commands::ctx::Ctx;
use crate::store::Store;
use rand::Rng;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

// ── The policy ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Policy {
    NoEviction,
    AllKeysLru,
    AllKeysLfu,
    AllKeysLrm,
    AllKeysRandom,
    VolatileLru,
    VolatileLfu,
    VolatileLrm,
    VolatileRandom,
    VolatileTtl,
}

const POLICIES: [(Policy, &str); 10] = [
    (Policy::NoEviction, "noeviction"),
    (Policy::AllKeysLru, "allkeys-lru"),
    (Policy::AllKeysLfu, "allkeys-lfu"),
    (Policy::AllKeysLrm, "allkeys-lrm"),
    (Policy::AllKeysRandom, "allkeys-random"),
    (Policy::VolatileLru, "volatile-lru"),
    (Policy::VolatileLfu, "volatile-lfu"),
    (Policy::VolatileLrm, "volatile-lrm"),
    (Policy::VolatileRandom, "volatile-random"),
    (Policy::VolatileTtl, "volatile-ttl"),
];

/// The names, for an error message.
pub const POLICY_NAMES: &str = "volatile-lru, allkeys-lru, volatile-lfu, allkeys-lfu, \
     volatile-lrm, allkeys-lrm, volatile-random, allkeys-random, volatile-ttl, noeviction";

impl Policy {
    pub fn parse(name: &str) -> Option<Self> {
        POLICIES
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(policy, _)| *policy)
    }

    pub fn name(self) -> &'static str {
        POLICIES[self as usize].1
    }

    /// Only keys with a TTL may go.
    fn volatile(self) -> bool {
        matches!(
            self,
            Policy::VolatileLru
                | Policy::VolatileLfu
                | Policy::VolatileLrm
                | Policy::VolatileRandom
                | Policy::VolatileTtl
        )
    }

    pub fn is_lfu(self) -> bool {
        matches!(self, Policy::AllKeysLfu | Policy::VolatileLfu)
    }

    fn is_lrm(self) -> bool {
        matches!(self, Policy::AllKeysLrm | Policy::VolatileLrm)
    }

    /// It chooses by how keys have been used, so their use is recorded.
    fn records_use(self) -> bool {
        !matches!(
            self,
            Policy::NoEviction
                | Policy::AllKeysRandom
                | Policy::VolatileRandom
                | Policy::VolatileTtl
        )
    }
}

/// What a use of a key writes to its word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Track {
    /// Nothing.
    Off,
    /// The clock, at every use: the LRU policies, and `key-access-tracking`
    /// under a policy that keeps nothing itself.
    Used,
    /// The clock, at every write only: the LRM policies.
    Modified,
    /// The LFU count.
    Frequency,
}

static POLICY: AtomicU8 = AtomicU8::new(Policy::NoEviction as u8);
static RECORDING: AtomicBool = AtomicBool::new(false);
static TRACK: AtomicU8 = AtomicU8::new(Track::Off as u8);
/// `key-access-tracking`: record use whatever the policy.
static TRACK_ALWAYS: AtomicBool = AtomicBool::new(false);
static SAMPLES: AtomicUsize = AtomicUsize::new(5);
static LFU_LOG_FACTOR: AtomicU32 = AtomicU32::new(10);
static LFU_DECAY_MINUTES: AtomicU32 = AtomicU32::new(1);

pub fn policy() -> Policy {
    POLICIES[POLICY.load(Ordering::Relaxed) as usize].0
}

fn track() -> Track {
    match TRACK.load(Ordering::Relaxed) {
        1 => Track::Used,
        2 => Track::Modified,
        3 => Track::Frequency,
        _ => Track::Off,
    }
}

/// Select `policy`. Nothing is cleared: a word written for the other kind
/// of policy (a clock read as a count, or the other way round) carries the
/// other kind's tag, and counts as nothing known until the key is used
/// again (see [`Access`]). That is what clearing the records did, without
/// a pass over every key; Redis reads the other kind's word as its own,
/// and says that "LRU and LFU data will take some time to adjust".
pub fn set_policy(policy: Policy) {
    POLICY.store(policy as u8, Ordering::Relaxed);
    // With values on disk too: which go there goes by their use.
    let recording = policy.records_use() || key_access_tracking() || crate::store::promote::on();
    let track = if !recording {
        Track::Off
    } else if policy.is_lfu() {
        Track::Frequency
    } else if policy.is_lrm() {
        Track::Modified
    } else {
        Track::Used
    };
    TRACK.store(track as u8, Ordering::Relaxed);
    RECORDING.store(recording, Ordering::Relaxed);
}

/// `key-access-tracking`: whether a key's use is recorded under every
/// policy, so that `OBJECT IDLETIME` and `FREQ` report it under
/// `noeviction` too, as Redis does (#21). Off by default: recording costs
/// every command a clock reading (kept for the second it is read in) and a
/// scope for its lookups, and each lookup a store to the key's entry when
/// its word changes: about 50 instructions, 1 to 1.5% of a pipelined `GET`
/// or `SET` (`benchmarks/1.3.0/key-access-tracking`). It costs a key nothing:
/// the word is in every entry anyway. Under an LRU or LFU policy it is recorded either way.
pub fn key_access_tracking() -> bool {
    TRACK_ALWAYS.load(Ordering::Relaxed)
}

pub fn set_key_access_tracking(on: bool) {
    TRACK_ALWAYS.store(on, Ordering::Relaxed);
    set_policy(policy());
}

/// How many keys are looked at to choose one (`maxmemory-samples`).
pub fn samples() -> usize {
    SAMPLES.load(Ordering::Relaxed)
}

pub fn set_samples(n: usize) {
    SAMPLES.store(n.clamp(1, 64), Ordering::Relaxed);
}

pub fn lfu_log_factor() -> u32 {
    LFU_LOG_FACTOR.load(Ordering::Relaxed)
}

pub fn set_lfu_log_factor(n: u32) {
    LFU_LOG_FACTOR.store(n, Ordering::Relaxed);
}

pub fn lfu_decay_time() -> u32 {
    LFU_DECAY_MINUTES.load(Ordering::Relaxed)
}

pub fn set_lfu_decay_time(minutes: u32) {
    LFU_DECAY_MINUTES.store(minutes, Ordering::Relaxed);
}

/// The settings a server starts with.
pub fn configure(config: &crate::config::Config) {
    TRACK_ALWAYS.store(config.key_access_tracking, Ordering::Relaxed);
    set_policy(Policy::parse(&config.maxmemory_policy).unwrap_or(Policy::NoEviction));
    set_samples(config.maxmemory_samples);
    set_lfu_log_factor(config.lfu_log_factor);
    set_lfu_decay_time(config.lfu_decay_time);
}

// ── How keys have been used ───────────────────────────────────────────────────

/// A new key's frequency count, as in Redis (`LFU_INIT_VAL`): above zero, so
/// that it is not the first to go before it has had a chance to be used.
const LFU_INITIAL: u8 = 5;

/// Where [`clock`] starts: far enough above 0 that a key can be older than
/// the server, as `RESTORE ... IDLETIME` makes one (Redis's LRU clock,
/// 24 bits of seconds, holds 194 days).
const CLOCK_BASE: u32 = 1 << 24;

/// A key's access word: the 32 bits its entry's header keeps for this
/// (`store::entry`), as Redis's `robj.lru`. The top two bits say what the
/// rest is:
///
/// ```text
/// 00  nothing recorded (a key made while nothing was, or never used)
/// 01  [`clock`] seconds when last used (LRU), or written (LRM): 30 bits
/// 10  LFU: minutes when last used, 16 bits (wrapping) << 8 | count, 8 bits
/// ```
///
/// The LFU half is Redis's own: a logarithmic count that grows less likely
/// to rise the higher it is (`lfu-log-factor`), and falls by one for every
/// `lfu-decay-time` minutes the key goes unused. A word of the other kind,
/// or none, is read as nothing known: the oldest idle time (the server's
/// age), and a count of [`LFU_INITIAL`].
pub struct Access;

impl Access {
    const TAG: u32 = 0b11 << 30;
    const CLOCK: u32 = 0b01 << 30;
    const LFU: u32 = 0b10 << 30;
    const PAYLOAD: u32 = !Self::TAG;

    /// The clock in the word, if it holds one.
    #[inline]
    fn clock_of(word: u32) -> Option<u32> {
        (word & Self::TAG == Self::CLOCK).then_some(word & Self::PAYLOAD)
    }

    #[inline]
    fn clock_word(seconds: u32) -> u32 {
        Self::CLOCK | (seconds & Self::PAYLOAD)
    }

    #[inline]
    fn lfu_word(minutes: u32, count: u8) -> u32 {
        Self::LFU | (minutes & 0xffff) << 8 | count as u32
    }

    /// The count in an LFU word, decayed to `minutes` (not written back:
    /// as Redis's `LFUDecrAndReturn`). [`LFU_INITIAL`] for any other word.
    fn frequency(word: u32, minutes: u32, decay: u32) -> u8 {
        if word & Self::TAG != Self::LFU {
            return LFU_INITIAL;
        }
        let count = (word & 0xff) as u8;
        let then = (word >> 8) & 0xffff;
        let now = minutes & 0xffff;
        // The minutes wrap at 2^16 (45 days), as Redis's do.
        let elapsed = if now >= then {
            now - then
        } else {
            0xffff - then + now
        };
        // A period of 0 is no decay at all.
        let periods = elapsed.checked_div(decay).unwrap_or(0);
        count.saturating_sub(periods.min(255) as u8)
    }

    /// The word after a use, at `seconds` on [`clock`]; `roll` is a random
    /// number in [0, 1) for the LFU count's chance to rise.
    ///
    /// A word of 0 is a new entry, and the write that made the key is not a
    /// use of it: the key starts at [`LFU_INITIAL`], as Redis's new objects
    /// do. Counting it would put every new key one above that, level with a
    /// key read once, and a stream of new keys would push out the keys that
    /// are read (hot keys kept 34% against Redis's 96% in a test of that).
    fn after_use(word: u32, track: Track, seconds: u32, roll: impl FnOnce() -> f64) -> u32 {
        match track {
            Track::Off => word,
            Track::Used | Track::Modified => Self::clock_word(seconds),
            Track::Frequency if word == 0 => Self::lfu_word(seconds / 60, LFU_INITIAL),
            Track::Frequency => {
                let minutes = seconds / 60;
                let mut count = Self::frequency(word, minutes, lfu_decay_time());
                if counts(count, roll) {
                    count += 1;
                }
                Self::lfu_word(minutes, count)
            }
        }
    }
}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Seconds since the first call, plus [`CLOCK_BASE`].
fn clock() -> u32 {
    clock_at(Instant::now())
}

thread_local! {
    /// The second [`clock_at`] last answered for on this thread: when it
    /// ends, and what [`clock`] says in it.
    static SECOND: Cell<Option<(Instant, u32)>> = const { Cell::new(None) };
}

/// [`clock`] at `now`. Answered from the second this thread last asked
/// about, and worked out again only when that ends: subtracting two
/// instants was a tenth of what recording a use cost a command.
#[inline]
fn clock_at(now: Instant) -> u32 {
    if let Some((until, seconds)) = SECOND.get()
        && now < until
    {
        return seconds;
    }
    clock_in_a_new_second(now)
}

#[cold]
#[inline(never)]
fn clock_in_a_new_second(now: Instant) -> u32 {
    let start = *START;
    let elapsed = now.saturating_duration_since(start).as_secs();
    let seconds = CLOCK_BASE + elapsed as u32;
    SECOND.set(Some((start + Duration::from_secs(elapsed + 1), seconds)));
    seconds
}

/// What a command that uses keys has its lookups write to them, starting
/// at `now` (`store::AccessScope`): the clock (LRU), or the minute with the
/// stamp's top bit set (LFU, see [`counted`]). 0, nothing, when nothing is
/// recorded, or only modifications are (LRM: see the module).
#[inline(always)]
pub fn stamp(now: Instant) -> u32 {
    // The common case first: one comparison.
    if TRACK.load(Ordering::Relaxed) == Track::Used as u8 {
        return Access::clock_word(clock_at(now));
    }
    stamp_other(now)
}

#[inline(never)]
fn stamp_other(now: Instant) -> u32 {
    match track() {
        Track::Used => Access::clock_word(clock_at(now)),
        Track::Frequency => Access::LFU | ((clock_at(now) / 60) & 0xffff) << 8,
        Track::Off | Track::Modified => 0,
    }
}

/// [`stamp`] for a command that only writes, and whose writes all go
/// through: a modification is a use under the LRM policies too.
#[inline]
pub fn write_stamp(now: Instant) -> u32 {
    match track() {
        Track::Modified => Access::clock_word(clock_at(now)),
        _ => stamp(now),
    }
}

/// The access word `word` after one more use, under the LFU stamp `stamp`
/// (see [`stamp`]).
pub(crate) fn counted(word: u32, stamp: u32) -> u32 {
    let minutes = (stamp >> 8) & 0xffff;
    Access::after_use(word, Track::Frequency, minutes * 60, rand::random::<f64>)
}

/// Whether a command's keys have their use written after it, by [`used`],
/// rather than by its lookups: under the LRM policies, and for a script
/// (`script`).
#[inline]
pub fn used_after(script: bool) -> bool {
    match track() {
        Track::Off => false,
        Track::Modified => true,
        Track::Used | Track::Frequency => script,
    }
}

/// Whether this use is counted: less and less likely as the count grows, so
/// that 255 is reached after about a million uses with the default factor
/// (Redis's `LFULogIncr`). `roll` is drawn only below 255.
fn counts(frequency: u8, roll: impl FnOnce() -> f64) -> bool {
    if frequency == u8::MAX {
        return false;
    }
    let above = frequency.saturating_sub(LFU_INITIAL) as f64;
    let chance = 1.0 / (above * lfu_log_factor() as f64 + 1.0);
    roll() < chance
}

/// Whether commands have to report the keys they use. One atomic load.
#[inline]
pub fn recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

/// `key` was read, or written, by a command whose use is written after it
/// ([`used_after`]): its word is brought up to date, in place, with its
/// shard locked for reading (see `ShardMap::touch`). A key that is not
/// there is left alone. The key is found by its bytes, without asking
/// whether they are UTF-8 (that check was a quarter of this).
pub fn used(store: &Store, db: usize, key: &[u8], wrote: bool) {
    let track = track();
    if track == Track::Off || (track == Track::Modified && !wrote) {
        return;
    }
    let seconds = clock();
    crate::store::get_shard_of_bytes(&store[db], key)
        .read()
        .touch(key, |word| {
            Access::after_use(word, track, seconds, rand::random::<f64>)
        });
}

/// Seconds since a key with the access word `word` was last used (`OBJECT
/// IDLETIME`), as far as is known: since the server started if nothing is.
pub fn idle_seconds(word: u32) -> u64 {
    let now = clock();
    match Access::clock_of(word) {
        Some(then) => now.saturating_sub(then) as u64,
        None => (now - CLOCK_BASE) as u64,
    }
}

/// The low 24 bits of the access word, what Redis shows as `lru` in `DEBUG
/// OBJECT`: seconds under LRU, minutes and count under LFU.
pub fn lru_bits(word: u32) -> u32 {
    word & 0xff_ffff
}

/// The frequency count of a key with the access word `word` (`OBJECT FREQ`).
pub fn frequency(word: u32) -> u8 {
    Access::frequency(word, clock() / 60, lfu_decay_time())
}

/// `RESTORE ... IDLETIME` / `FREQ`: the restored key keeps the standing it
/// had where it was dumped. As in Redis, the frequency is set under an LFU
/// policy and the idle time under any other; without either, the restore
/// is a use like any write.
pub fn restored(store: &Store, db: usize, key: &[u8], idle: Option<u64>, freq: Option<u8>) {
    let track = track();
    if track == Track::Off {
        return;
    }
    let seconds = clock();
    crate::store::get_shard_of_bytes(&store[db], key)
        .read()
        .touch(key, |word| match (track, idle, freq) {
            (Track::Frequency, _, Some(freq)) => Access::lfu_word(seconds / 60, freq),
            (Track::Used | Track::Modified, Some(idle), _) => {
                let idle = idle.min(u64::from(CLOCK_BASE)) as u32;
                Access::clock_word(seconds.saturating_sub(idle))
            }
            _ => Access::after_use(word, track, seconds, rand::random::<f64>),
        });
}

// ── Making room ───────────────────────────────────────────────────────────────

/// Commands that Redis runs however much memory is in use, because they do
/// not add to it (they lack its `denyoom` flag): deletions, expiry, moves.
/// Refusing `DEL` to a server that is out of memory would leave no way out.
pub fn allowed_when_out_of_memory(name: &str) -> bool {
    matches!(
        name,
        "DEL"
            | "UNLINK"
            | "DELEX"
            | "FLUSHDB"
            | "FLUSHALL"
            | "EXPIRE"
            | "PEXPIRE"
            | "EXPIREAT"
            | "PEXPIREAT"
            | "PERSIST"
            | "GETDEL"
            | "RENAME"
            | "RENAMENX"
            | "MOVE"
            // Takes keys away; Redis flags it a write, but not `denyoom`.
            | "MIGRATE"
            | "CF.COMPACT"
            | "CF.DEL"
            | "SWAPDB"
            | "LPOP"
            | "RPOP"
            | "LMPOP"
            | "BLPOP"
            | "BRPOP"
            | "BLMPOP"
            | "LREM"
            | "LTRIM"
            | "SREM"
            | "SPOP"
            | "SEXPIRE"
            | "SPEXPIRE"
            | "SEXPIREAT"
            | "SPEXPIREAT"
            | "SPERSIST"
            | "HDEL"
            | "HGETDEL"
            | "HEXPIRE"
            | "HPEXPIRE"
            | "HEXPIREAT"
            | "HPEXPIREAT"
            | "HPERSIST"
            | "ZREM"
            | "ZPOPMIN"
            | "ZPOPMAX"
            | "BZPOPMIN"
            | "BZPOPMAX"
            | "ZMPOP"
            | "BZMPOP"
            | "ZREMRANGEBYSCORE"
            | "ZREMRANGEBYRANK"
            | "ZREMRANGEBYLEX"
            | "XDEL"
            | "XDELEX"
            | "XTRIM"
            | "XACK"
            | "XACKDEL"
            | "XGROUP"
            | "JSON.DEL"
            | "JSON.FORGET"
            | "JSON.CLEAR"
            | "TS.DEL"
            | "VREM"
            | "FT.DROPINDEX"
            | "FUNCTION"
            | "SCRIPT"
            | "MULTI"
            | "EXEC"
            | "DISCARD"
            | "RESTORE-ASKING"
            // `BLESS CLEAR` runs over the limit, as in Redis; `BLESS SET`
            // refuses itself (`bless_set_refused`).
            | "BLESS"
            // Propagated, so `replication::is_write_command` has it, but it
            // writes nothing (#411).
            | "SELECT"
    )
}

/// How much a policy wants a key gone: the highest goes.
type Unwanted = u64;

/// How much `policy` wants a key gone whose access word is `word` and whose
/// time to live ends at `expires`; `now` is [`clock`].
#[inline]
fn unwanted(policy: Policy, word: u32, expires: Option<u64>, now: u32, decay: u32) -> Unwanted {
    match policy {
        // Every sampled key is as unwanted as the next, and the sample was
        // random already.
        Policy::AllKeysRandom | Policy::VolatileRandom | Policy::NoEviction => 0,
        Policy::VolatileTtl => u64::MAX - expires.unwrap_or(u64::MAX),
        // A key whose use is not known goes first, as one older than any
        // whose use is.
        Policy::AllKeysLru | Policy::VolatileLru | Policy::AllKeysLrm | Policy::VolatileLrm => {
            Access::clock_of(word).map_or(u64::MAX, |then| now.saturating_sub(then) as u64)
        }
        Policy::AllKeysLfu | Policy::VolatileLfu => {
            (u8::MAX - Access::frequency(word, now / 60, decay)) as u64
        }
    }
}

/// How many random buckets are tried for each key wanted before the next
/// full bucket from a random one is settled for. A table is kept at least
/// 4/9 full (`store::shrink_if_sparse`), but may be sparser until it is
/// shrunk.
const TRIES: usize = 32;

/// Up to `count` keys of `map`, each handed to `found` with its place (a
/// bucket of the table, or of the list of keys with a time to live): of all
/// its keys, or (`volatile`) of those with a time to live. How many it found.
///
/// Each is at a place picked at random, a bucket picked again until it is
/// full, so that every key is as likely to be looked at as any other. The
/// keys of a run of buckets from a random one, as this used to take them,
/// are not: the first key after a run of empty buckets comes first far more
/// often than one after a full bucket, and the same few places are looked
/// at again and again. The policy takes what it does not want from them, a
/// key it wants comes in from the keys after, and in time all a sample of
/// them holds is keys the policy wants, of which one goes. Under
/// `allkeys-lfu`, with a set of keys read again and again and a stream of
/// new keys written once (a test in which Redis 8.10 keeps 96% of the read
/// keys), runs of buckets kept 76% of them, and of the read keys that went,
/// four in five had been read more often than every new key still there.
fn sample_shard<'m>(
    map: &'m crate::store::ShardMap,
    volatile: bool,
    count: usize,
    rng: &mut impl Rng,
    mut found: impl FnMut(usize, crate::store::EntryView<'m>),
) -> usize {
    if volatile {
        // A list without gaps: any place holds a key.
        let keys = map.ttl_len();
        let (count, every) = if keys <= count {
            (keys, true)
        } else {
            (count, false)
        };
        for i in 0..count {
            let place = if every { i } else { rng.gen_range(0..keys) };
            if let Some(e) = map.ttl_entry(place) {
                found(place, e);
            }
        }
        return count;
    }
    let keys = map.len();
    let buckets = map.buckets();
    if keys <= count {
        // All of them.
        let mut n = 0;
        for place in 0..buckets {
            if n == keys {
                break;
            }
            if let Some(e) = map.entry_at(place) {
                found(place, e);
                n += 1;
            }
        }
        return n;
    }
    // A table has a power of two of buckets.
    let mask = buckets.next_power_of_two() - 1;
    'keys: for _ in 0..count {
        for _ in 0..TRIES {
            let place = rng.r#gen::<usize>() & mask;
            if place >= buckets {
                continue;
            }
            if let Some(e) = map.entry_at(place) {
                found(place, e);
                continue 'keys;
            }
        }
        // Very sparse: the next full bucket from a random one.
        let start = rng.gen_range(0..buckets);
        for step in 0..buckets {
            let place = (start + step) % buckets;
            if let Some(e) = map.entry_at(place) {
                found(place, e);
                continue 'keys;
            }
        }
    }
    count
}

/// Up to `count` keys of one database, from a shard picked at random in
/// proportion to its keys (`weights`, the running totals of
/// `store::shard_weights`; evenly when they are empty or weigh nothing) and
/// as many after it as it takes, each handed to `found` with its shard and
/// place: of all its keys, or (`volatile`) of those with a time to live.
/// Shards with none, as far as is known without a lock, are passed over
/// unlocked. Within a shard the keys are sampled evenly ([`sample_shard`]),
/// so a key is as likely to be looked at as any other of the database
/// however unevenly the shards are filled: in cluster mode a busy hash tag
/// fills one shard, and picked evenly that shard came up as often as one of
/// a few keys (#294).
fn sample_db(
    shards: &[crate::store::Shard],
    volatile: bool,
    count: usize,
    weights: &[usize],
    rng: &mut impl Rng,
    mut found: impl FnMut(usize, usize, crate::store::EntryView<'_>),
) {
    if shards.is_empty() {
        return;
    }
    let first = crate::store::pick_weighted(weights, rng.r#gen())
        .filter(|&i| i < shards.len())
        .unwrap_or_else(|| rng.gen_range(0..shards.len()));
    let mut got = 0;
    for step in 0..shards.len() {
        let index = (first + step) % shards.len();
        let shard = &shards[index];
        if (volatile && shard.holds_no_ttl()) || (!volatile && shard.holds_no_keys()) {
            continue;
        }
        let map = shard.read();
        got += sample_shard(&map, volatile, count - got, rng, |place, e| {
            found(index, place, e)
        });
        if got >= count {
            break;
        }
    }
}

/// How many of the keys looked at for one eviction, after the one that goes,
/// a thread keeps for its next: those the policy wanted least.
///
/// A sample is a handful of keys, and the one of them the policy wants
/// least is often a key it wants: when every key sampled is. Looking at more
/// keys makes that rarer, and the keys looked at last time are the cheapest
/// to look at again: their lines were read a moment ago. So each choice is
/// among the keys of a new sample and those kept from the last, each kept
/// key read again where it was found — how long since it was used, or how
/// often, as it is now, not as it was: a kept key that has been used since
/// is only as unwanted as it is now. (Redis keeps a pool of sixteen keys
/// with what they were worth when sampled, and a key used since it was put
/// there still goes first.) With four, the test above keeps as many of
/// its read keys as Redis does.
const KEPT: usize = 4;

/// Where a key looked at for an eviction was found: its database, shard and
/// place (see [`sample_shard`]), which entry it was ([`EntryView::id`]),
/// and how unwanted it was.
///
/// [`EntryView::id`]: crate::store::EntryView::id
#[derive(Clone, Copy, Default)]
struct Spot {
    db: usize,
    shard: usize,
    place: usize,
    id: usize,
    unwanted: Unwanted,
}

/// The keys a thread keeps from one eviction to its next ([`KEPT`]).
#[derive(Clone, Copy, Default)]
struct Kept {
    len: usize,
    spots: [Spot; KEPT],
}

thread_local! {
    static KEPT_SPOTS: std::cell::Cell<Kept> = std::cell::Cell::new(Kept::default());
}

/// The most unwanted keys of a choice, most unwanted first, each entry once:
/// the one to go, and the [`KEPT`] after it. The key of the first is a
/// copy, made when it came first (the shard is not held after).
struct Choice {
    top: [Spot; KEPT + 1],
    len: usize,
    key: Option<crate::store::Key>,
}

impl Choice {
    fn new() -> Self {
        Choice {
            top: [Spot::default(); KEPT + 1],
            len: 0,
            key: None,
        }
    }

    /// `spot`, whose key is `key`. Among keys as unwanted, the one offered
    /// first stays first.
    #[inline]
    fn offer(&mut self, spot: Spot, key: &[u8]) {
        let top = &self.top[..self.len];
        if top.iter().any(|s| s.id == spot.id) {
            // Sampled twice, or kept and sampled again.
            return;
        }
        let at = top
            .iter()
            .position(|s| spot.unwanted > s.unwanted)
            .unwrap_or(self.len);
        if at > KEPT {
            return;
        }
        if at == 0 {
            self.key = Some(crate::store::Key::from(key));
        }
        // Those after it move down one, the last falling off a full list.
        let len = (self.len + 1).min(KEPT + 1);
        self.top.copy_within(at..len - 1, at + 1);
        self.top[at] = spot;
        self.len = len;
    }

    /// The key to delete, the database it is in and which entry it was
    /// ([`Spot::id`]); the keys after it are kept for the thread's next
    /// choice.
    fn decide(self) -> Option<(usize, crate::store::Key, usize)> {
        let mut kept = Kept::default();
        if self.len > 1 {
            kept.len = self.len - 1;
            kept.spots[..kept.len].copy_from_slice(&self.top[1..self.len]);
        }
        KEPT_SPOTS.with(|k| k.set(kept));
        let (db, id) = (self.top[0].db, self.top[0].id);
        self.key.map(|key| (db, key, id))
    }
}

/// What [`choose`] found.
enum Chosen {
    /// The key to delete, the database it is in, and which entry it was
    /// (`EntryView::id`).
    Key(usize, crate::store::Key, usize),
    /// Keys, every one of them kept out of eviction (`BLESS`).
    OnlyBlessed,
    /// No key.
    Nothing,
}

/// How many choices in a row may find only keys kept out of eviction before
/// eviction gives up, as Redis's `EVICTION_MAX_BLESSED_ONLY_ROUNDS`: a
/// sample of them may be bad luck while other keys are left.
const BLESSED_ONLY_ROUNDS: u32 = 8;

/// Memory use may go this far past the limit, a quarter of it, when what
/// holds the memory is keys kept out of eviction, as in Redis 8.12
/// (`EVICTION_OVERUSE_DIVISOR`): writes are let through until then, and
/// refused past it.
fn blessed_overuse(limit: usize) -> usize {
    limit.saturating_add(limit / 4)
}

/// With values going to disk, a key whose value is there goes after every other:
/// deleting it gives next to nothing back.
fn unwanted_in_tier(e: &crate::store::EntryView<'_>, unwanted: Unwanted) -> Unwanted {
    match e.value() {
        crate::store::ValueRef::OnDisk(_) => 0,
        _ => unwanted.saturating_add(1),
    }
}

/// The key to delete next: the least wanted of a sample from each database
/// in `dbs`, and of the keys kept from this thread's last choice. A key kept
/// out of eviction (`BLESS`) is never one of them.
fn choose(
    ctx: &Ctx,
    policy: Policy,
    dbs: &[usize],
    weights: &[Vec<usize>],
    rng: &mut impl Rng,
) -> Chosen {
    let now = clock();
    let decay = lfu_decay_time();
    let volatile = policy.volatile();
    let random = matches!(policy, Policy::AllKeysRandom | Policy::VolatileRandom);
    // Whether any key is kept out of eviction: if none is, no key sampled
    // is asked.
    let blessed = crate::store::any_blessed();
    // A key sampled and passed over for its mark.
    let mut passed_over = false;
    // Under a random policy any key will do: one is enough, and nothing is
    // worth keeping. With keys kept out of eviction, the first of a sample
    // that is not, as Redis tries up to `maxmemory-samples` random keys.
    let tiered = crate::store::promote::on();
    let count = if random && !blessed && !tiered {
        1
    } else {
        samples()
    };
    let mut choice = Choice::new();
    if !random {
        let kept = KEPT_SPOTS.with(|k| k.take());
        for spot in &kept.spots[..kept.len] {
            // Where it was, if it is still there (the same entry: a key
            // deleted and written again is a new entry, and a new key). A
            // place in a database that has gone from the sample is passed
            // over, as are those of another store's.
            if !dbs.contains(&spot.db) {
                continue;
            }
            let Some(shard) = ctx.store.get(spot.db).and_then(|db| db.get(spot.shard)) else {
                continue;
            };
            let map = shard.read();
            let entry = if volatile {
                map.ttl_entry(spot.place)
            } else {
                map.entry_at(spot.place)
            };
            if let Some(e) = entry.filter(|e| e.id() == spot.id) {
                // Kept out of eviction since it was kept here.
                if blessed && e.blessed() {
                    continue;
                }
                let mut unwanted = unwanted(policy, e.access(), e.expires(), now, decay);
                if tiered {
                    unwanted = unwanted_in_tier(&e, unwanted);
                }
                choice.offer(Spot { unwanted, ..*spot }, e.key());
            }
        }
    }
    for &db in dbs {
        let weights = weights.get(db).map_or(&[][..], Vec::as_slice);
        sample_db(
            &ctx.store[db],
            volatile,
            count,
            weights,
            rng,
            |shard, place, e| {
                if blessed && e.blessed() {
                    passed_over = true;
                    return;
                }
                let mut unwanted = unwanted(policy, e.access(), e.expires(), now, decay);
                if tiered {
                    unwanted = unwanted_in_tier(&e, unwanted);
                }
                let spot = Spot {
                    db,
                    shard,
                    place,
                    id: e.id(),
                    unwanted,
                };
                choice.offer(spot, e.key());
            },
        );
    }
    match choice.decide() {
        Some((db, key, id)) => Chosen::Key(db, key, id),
        None if passed_over => Chosen::OnlyBlessed,
        None => Chosen::Nothing,
    }
}

/// Up to `n` of the least used keys whose entries `fits`, each with its
/// database: for values to go to disk (`store::demote`). One goes for every
/// [`samples`] found that fit, as eviction takes the best of a sample: with
/// most values on disk already few of those sampled fit, and to take all that do
/// would take the used ones with them. So more are sampled then, up to a
/// point, and fewer go.
///
/// By the policy's own measure if it has one of use, and otherwise by when each
/// was last used: under `noeviction`, `volatile-ttl` and the random policies
/// too, as a value that goes to disk is not gone, but is slower to use. Under the
/// LRM policies a key that is only read counts as unused, as it does there.
pub fn coldest(
    store: &crate::store::Store,
    n: usize,
    fits: impl Fn(&crate::store::EntryView<'_>) -> bool,
) -> Vec<(usize, crate::store::EntryRef)> {
    let policy = match policy() {
        Policy::AllKeysLfu | Policy::VolatileLfu => Policy::AllKeysLfu,
        Policy::AllKeysLrm | Policy::VolatileLrm => Policy::AllKeysLrm,
        _ => Policy::AllKeysLru,
    };
    let (now, decay) = (clock(), lfu_decay_time());
    let mut rng = rand::thread_rng();
    let mut spots: Vec<Spot> = Vec::new();
    let mut weights = Vec::new();
    for (db, shards) in store.iter().enumerate() {
        crate::store::shard_weights(shards, false, &mut weights);
        if weights.last().is_none_or(|&keys| keys == 0) {
            continue;
        }
        // For each database, so that those after it are looked at too. Four
        // times what it takes when every key fits.
        let enough = spots.len() + n * samples();
        for _ in 0..n * 4 {
            if spots.len() >= enough {
                break;
            }
            let found = |shard, place, e: crate::store::EntryView<'_>| {
                if fits(&e) {
                    spots.push(Spot {
                        db,
                        shard,
                        place,
                        id: e.id(),
                        unwanted: unwanted(policy, e.access(), e.expires(), now, decay),
                    });
                }
            };
            sample_db(shards, false, samples(), &weights, &mut rng, found);
        }
    }
    // Each once: a key may have been sampled more than once.
    spots.sort_unstable_by_key(|spot| (spot.id, spot.db, spot.shard));
    spots.dedup_by_key(|spot| (spot.id, spot.db, spot.shard));
    spots.sort_by_key(|spot| std::cmp::Reverse(spot.unwanted));
    spots.truncate(n.min(spots.len().div_ceil(samples())));
    let still = |spot: &Spot| {
        let map = store[spot.db][spot.shard].read();
        let entry = map.entry_at(spot.place).filter(|e| e.id() == spot.id);
        // Another entry may have come to its place since.
        let entry = entry.filter(|e| fits(e))?;
        Some((spot.db, entry.hold()))
    };
    spots.iter().filter_map(still).collect()
}

/// The databases worth sampling, as a thread last found them: those with
/// keys (or, under a volatile policy, keys with a time to live).
///
/// Found without a lock, by asking each shard; but asked of every shard of
/// every database on every evicting write, that was a load from each of
/// 16 x 128 lines of memory (the shards are apart), nearly all of them the
/// empty databases'. A thread asks again once its answer is
/// [`Dbs::TRUSTED`] old, or when none of the databases it knows of has a
/// key to give.
#[derive(Default)]
struct Dbs {
    store: usize,
    volatile: bool,
    found: Option<Instant>,
    list: Vec<usize>,
    /// For each database, the running totals of its shards' keys (or keys
    /// with a time to live), as found with the list: what a shard weighs
    /// when one is picked to sample (`store::pick_weighted`).
    weights: Vec<Vec<usize>>,
}

impl Dbs {
    const TRUSTED: std::time::Duration = std::time::Duration::from_millis(10);

    /// The list, found again if it is not to be trusted (`fresh`: it is not).
    fn get(&mut self, ctx: &Ctx, volatile: bool, fresh: bool) -> (&[usize], &[Vec<usize>]) {
        let store = Arc::as_ptr(ctx.store) as *const () as usize;
        let now = Instant::now();
        if fresh
            || self.store != store
            || self.volatile != volatile
            || self
                .found
                .is_none_or(|found| now.saturating_duration_since(found) >= Self::TRUSTED)
        {
            self.store = store;
            self.volatile = volatile;
            self.found = Some(now);
            self.list.clear();
            self.weights.resize_with(ctx.store.len(), Vec::new);
            for (db, weights) in self.weights.iter_mut().enumerate() {
                crate::store::shard_weights(&ctx.store[db], volatile, weights);
                if weights.last().is_some_and(|&total| total > 0) {
                    self.list.push(db);
                }
            }
        }
        (&self.list, &self.weights)
    }
}

thread_local! {
    static DBS: std::cell::RefCell<Dbs> = std::cell::RefCell::new(Dbs::default());
}

/// Bytes, at least, that evictions under way are freeing: collections
/// gone from the keyspace and not yet freed (see [`evict`]). A list of
/// millions of elements takes a while to free, element by element, on the
/// thread that evicted it; meanwhile the keyspace may hold nothing more to
/// evict, while memory use still counts all of it.
static FREEING_BYTES: AtomicUsize = AtomicUsize::new(0);

/// A collection below this ([`freeing_at_least`]) is freed in no time, and
/// not counted in [`FREEING_BYTES`]: nor is a string, whose bytes are one
/// allocation.
const FREEING_COUNTED: usize = 64 << 10;

/// About how much freeing `value` gives back, at least: a floor of what
/// each element of a collection takes (no element of any of them takes
/// less), or what is known exactly (a stream's entries, a sketch's bytes).
/// 0 for a string. Too low is safe: a write is let through only on what
/// is known to be on its way back ([`room_on_its_way`]).
fn freeing_at_least(value: crate::store::ValueRef<'_>) -> usize {
    use crate::store::ValueRef as V;
    // A block of its own, and a slot in its collection.
    const ELEMENT: usize = 32;
    match value {
        V::String(_) => 0,
        // Chunks of packed elements are a few allocations, of sizes known
        // exactly, and so are a plain list's deque and blocks.
        V::List(list) => list.read().freeing_at_least(),
        // An array or a block of members (#297), or of a hash's fields, is
        // one allocation, of a size known exactly.
        V::Hash(hash) => hash.read().freeing_at_least(ELEMENT),
        V::HashEx(hash) => hash.read().fields.freeing_at_least(ELEMENT),
        // Exact in every form: a large set's table counts what it holds
        // (#764), and a member of up to seven bytes takes no block at all.
        V::Set(set) => set.read().freeing_at_least(ELEMENT),
        V::SetEx(set) => set.read().members.freeing_at_least(ELEMENT),
        V::SortedSet(zset) => zset.read().freeing_at_least(ELEMENT),
        // The graph too: its slots, nodes and links.
        V::VectorSet(set) => {
            let set = set.read();
            set.entries.len() * ELEMENT + set.graph.get().map_or(0, |g| g.bytes(0))
        }
        // A packed array is one buffer, of a size known exactly.
        V::Json(json) => match &*json.read() {
            crate::json_tree::Value::Array(items) => match items.packed() {
                Some(packed) => packed.buffer_bytes(),
                None => items.len() * ELEMENT,
            },
            crate::json_tree::Value::Object(fields) => fields.len() * ELEMENT,
            _ => 0,
        },
        V::Stream(stream) => stream.read().entries.heap_bytes(),
        // A timestamp and a value apiece.
        V::TimeSeries(series) => series.read().samples.len() * 16,
        V::Array(array) => array.read().count() as usize * ELEMENT,
        V::Sketch(sketch) => sketch.read().memory_bytes(),
        V::OnDisk(_) => 0,
    }
}

/// A collection being freed, its bytes counted in [`FREEING_BYTES`] while
/// this lives.
struct Freeing(usize);

impl Freeing {
    fn start(bytes: usize) -> Option<Self> {
        (bytes >= FREEING_COUNTED).then(|| {
            FREEING_BYTES.fetch_add(bytes, Ordering::AcqRel);
            Freeing(bytes)
        })
    }
}

impl Drop for Freeing {
    fn drop(&mut self) {
        FREEING_BYTES.fetch_sub(self.0, Ordering::AcqRel);
    }
}

/// Nothing is left to evict: whether the write is let through all the
/// same, because what evictions under way are freeing brings memory use
/// under `limit` by itself (#520). What is being freed is read first and
/// memory use after it: an eviction lets go of its count only once its
/// memory is freed, so the two read in this order never miss bytes that
/// have been freed and taken off the count of what is being freed.
///
/// Only under an `allkeys-*` policy, where what the write adds can itself
/// be evicted: under a `volatile-*` one, nothing left to evict means no key
/// with a time to live, and a key written without one could never be.
///
/// How far over the limit that lets memory go is bounded, and does not add
/// up: a write is let through only while memory use, with every write let
/// through before it, is no more than the limit and the bytes on their way
/// back. So at most the collections being freed at that moment, and what
/// the writes checked at that same moment (one per thread) add; once they
/// are freed, at most those writes and the reckoned bytes not yet freed
/// when they were let in, until the next write evicts them. Nothing waits.
///
/// Redis has no such case: it frees an evicted key on the thread that
/// evicts, before the next command. With `lazyfree-lazy-eviction`, when
/// nothing is left to evict it waits a little for its background frees and
/// then refuses the write; it lets a write through without making room
/// (`EVICT_RUNNING`) only when keys are left to evict and it ran out of
/// time evicting them.
fn room_on_its_way(policy: Policy, limit: usize) -> bool {
    if policy.volatile() {
        return false;
    }
    let freeing = FREEING_BYTES.load(Ordering::Acquire);
    crate::memory_use::counted().saturating_sub(freeing) <= limit
}

/// Delete `key` to make room, with everything a deletion entails. Returns
/// about how much memory that gives back (see `store::Taken::footprint`),
/// or None if the key was not taken: gone already, or not as it was
/// chosen. Eviction removes a key only if it is still the entry it chose
/// (`id`), unmarked (`BLESS`), and under a volatile policy (`volatile`)
/// still has a TTL.
/// `hooks`: the test hooks `KIVIDB_TEST_FAILPOINTS` names ([`test_hooks`]).
fn evict(
    ctx: &mut Ctx,
    db: usize,
    key: &[u8],
    id: usize,
    volatile: bool,
    ordered: bool,
    hooks: u8,
) -> Option<usize> {
    if hooks & CHOSEN_SLOWLY != 0 {
        // Chosen, not yet taken: a test's other clients change the key
        // meanwhile. The worker's other tasks go to another thread: with
        // the other workers asleep, this one's was the thread that waits on
        // the sockets for all of them (see `helpers::long_work`).
        crate::cluster::migration::test_sleep(std::time::Duration::from_secs(8));
    }
    // Not a key a script that runs beside others holds, or has its turn
    // for: left as if gone, and another chosen. Its turn held until it has
    // gone, its `DEL` with it, so that no such script starts on it meanwhile.
    let _held = crate::tag_locks::try_hold_for_eviction(key)?;
    // Ordered against other writes to the key, like any write (#271). See
    // `write_order`.
    let _order = (ordered && !crate::command_gate::alone_on_this_thread())
        .then(|| crate::write_order::lock_keys(db, std::iter::once(key)));

    // Taken out of its shard, and what freeing it gives back counted as on
    // its way back until it is freed (see `room_on_its_way`), under one hold
    // of the shard: a write on another thread that finds the keyspace
    // without the key finds its bytes counted. A string kept in the entry
    // goes with it. A document left its indexes when the shard was let go
    // of (`ShardMap::remove`).
    let (taken, freeing) =
        crate::commands::helpers::take_chosen_entry(ctx.store, db, key, id, volatile, |taken| {
            // Runs under the shard's write lock: for a vector set,
            // `freeing_at_least` takes its graph's locks.
            if taken.is_inline() {
                None
            } else {
                Freeing::start(freeing_at_least(taken.value()))
            }
        })?;
    if hooks & TAKEN_SLOWLY != 0 {
        // Out of its shard, not yet freed: a test's other clients write
        // meanwhile.
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let given = taken.footprint();
    if hooks & FREES_SLOWLY != 0 {
        // A large value, slow to free: a test's other clients write
        // meanwhile.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    drop(taken);
    drop(freeing);
    crate::vector::maybe_request_compaction(ctx.index_store, ctx.compaction_tx, key);
    crate::stats::record_evicted();
    crate::stats::record_rdb_change();
    crate::keyspace_events::notify(
        ctx.pubsub,
        db,
        crate::keyspace_events::KS_EVICTED,
        "evicted",
        key,
    );
    ctx.watch_registry.notify(db, key);
    crate::commands::handler::invalidate_tracked_key(ctx, key, false);

    ctx.repl_state.note_local_write();
    if crate::replication::write_is_observed(ctx) {
        // In the key's database, whichever the client has selected.
        let selected = *ctx.selected_db;
        *ctx.selected_db = db;
        crate::replication::replicate_one_write(ctx, &[b"DEL".to_vec(), key.to_vec()]);
        *ctx.selected_db = selected;
    }
    Some(given)
}

/// Delete keys until memory use is at most `limit`. False if the policy has
/// nothing more to delete and it is still over, unless what evictions under
/// way are freeing brings it under ([`room_on_its_way`]): the write is
/// refused.
///
/// Memory use is what `maxmemory` is measured against: what is allocated,
/// less what deleting keys would not give back (`memory_use::counted`), such
/// as what a snapshot being written still holds of keys written over,
/// deleted or evicted since it began (#284).
///
/// Called with the write gate held and before the command has locked its
/// own keys' order.
pub fn make_room(ctx: &mut Ctx, limit: usize, ordered: bool) -> bool {
    QUEUES_BEHIND.with(|behind| behind.set(false));
    // A replica leaves eviction to its master, whose deletes it applies, as
    // Redis's replicas do (`replica-ignore-maxmemory yes`): whatever asks
    // for room here (a command, `CONFIG SET maxmemory`, an `EXEC`), and
    // whatever its limit and policy. Promoted, it evicts at its next
    // command, as any master.
    if ctx.repl_state.is_slave() {
        return true;
    }
    let policy = policy();
    let used = crate::memory_use::counted();
    if used <= limit {
        return true;
    }
    if policy == Policy::NoEviction {
        return false;
    }
    // More is on its way to the AOF and the replication hub than is left
    // uncounted (`memory_use::in_flight_cap`): evicting would add a `DEL`
    // to it for each key. The write is refused until they catch up.
    if crate::memory_use::in_flight_over_cap() > 0 {
        QUEUES_BEHIND.with(|behind| behind.set(true));
        return false;
    }
    if stalled(used) {
        return false;
    }
    // Taken out for the while, and put back: nothing here makes room again.
    let mut dbs = DBS.with(|d| std::mem::take(&mut *d.borrow_mut()));
    let done = make_room_in(ctx, policy, limit, ordered, &mut dbs);
    DBS.with(|d| *d.borrow_mut() = dbs);
    done
}

thread_local! {
    /// Whether this thread's last [`make_room`] made none because more is
    /// on its way to the AOF and the replication hub than its cap (see
    /// [`refused`]).
    static QUEUES_BEHIND: Cell<bool> = const { Cell::new(false) };
}

/// A write is refused with OOM, [`make_room`] having made no room for it
/// under `limit`: logged, at most once a minute, with what refused it. When
/// more is on its way to the AOF and the replication hub than is left out
/// of what `maxmemory` is measured against (`memory_use::in_flight_cap`),
/// that is what the line names, with the figures, and the refusal is
/// counted in `oom_refused_queues_behind` (`INFO stats`) too: keys may be
/// left to evict, and evicting them would not bring memory use down.
#[cold]
#[inline(never)]
pub fn refused(limit: usize) {
    if QUEUES_BEHIND.with(Cell::get) {
        crate::stats::OOM_REFUSED_QUEUES_BEHIND.fetch_add(1, Ordering::Relaxed);
        // The figures the refusal went by, as last reckoned
        // (`memory_use::reckon_in_flight_over_cap`).
        let over = crate::memory_use::in_flight_over_cap();
        log_throttled!(
            60,
            crate::loglevel::WARN,
            "maxmemory ({limit} bytes) reached with {over} bytes on their way to the AOF and \
             the replicas past the {} bytes of them left out of what maxmemory is measured \
             against: write commands are refused with OOM until the AOF and replication \
             catch up (oom_refused_queues_behind in INFO stats)",
            crate::memory_use::in_flight_left_out_at_most()
        );
    } else {
        log_throttled!(
            60,
            crate::loglevel::WARN,
            "maxmemory ({limit} bytes) reached and nothing more can be evicted under \
             maxmemory-policy {}: write commands are refused with OOM. Raise maxmemory, \
             use an evicting policy such as allkeys-lru, or delete data",
            policy().name()
        );
    }
}

/// A write in a script is refused with OOM, memory having been over
/// `limit` when the script started ([`oom_at_start`]): logged and counted
/// as [`refused`] does. Whether more is on its way to the AOF and the
/// replication hub than its cap is asked again here, as [`make_room`] asks
/// it before anything else, rather than taken from the last `make_room` on
/// this thread, which may have been for an earlier command.
#[cold]
#[inline(never)]
pub fn refused_in_script(limit: usize) {
    QUEUES_BEHIND.with(|behind| behind.set(crate::memory_use::in_flight_over_cap() > 0));
    refused(limit);
}

/// Memory use when deleting keys last stopped giving memory back (see
/// [`make_room_in`]), or 0.
static STALLED_AT: AtomicUsize = AtomicUsize::new(0);

/// Whether deleting keys has stopped giving memory back, and memory use is
/// no lower since: deleting more would only lose keys, so the write is
/// refused. Over once memory use is lower, or the limit is changed.
fn stalled(used: usize) -> bool {
    let at = STALLED_AT.load(Ordering::Relaxed);
    if at == 0 {
        return false;
    }
    if used >= at {
        return true;
    }
    STALLED_AT.store(0, Ordering::Relaxed);
    false
}

thread_local! {
    /// Whether memory was over the limit, room made, when the `EXEC` this
    /// thread runs started: what the scripts inside it are held to (Redis's
    /// `pre_command_oom_state`). Set as it makes room ([`exec_starts`]),
    /// cleared when it ends ([`ExecRoom`]).
    static EXEC_OOM: Cell<bool> = const { Cell::new(false) };
}

/// Whether `cmd`, queued in a transaction, keeps the transaction from
/// running with memory over the limit, as Redis's `denyoom` does: a write
/// that may add to memory, a library of functions loaded, or a script whose
/// flags say it may write (`lua::script_denies_oom`).
pub fn denied_when_out_of_memory(name: &str, cmd: &[&[u8]]) -> bool {
    // A library of functions is memory too (`FUNCTION LOAD`, `RESTORE`:
    // `denyoom` in Redis), as `handler::run_command` takes it.
    if name == "FUNCTION" {
        return cmd.get(1).is_some_and(|sub| {
            sub.eq_ignore_ascii_case(b"LOAD") || sub.eq_ignore_ascii_case(b"RESTORE")
        });
    }
    // `BLESS SET` is `denyoom` in Redis; `CLEAR`, `GET` and `SCAN` are not.
    if name == "BLESS" {
        return cmd
            .get(1)
            .is_some_and(|sub| sub.eq_ignore_ascii_case(b"SET"));
    }
    if crate::replication::command_mutates_for_replication(name, cmd) {
        return !allowed_when_out_of_memory(name);
    }
    #[cfg(feature = "lua")]
    {
        crate::commands::script_denies_oom(name, cmd)
    }
    #[cfg(not(feature = "lua"))]
    {
        false
    }
}

/// Whether memory was over the limit when the script now starting on this
/// thread started, room made: what its writes are held to (Redis's
/// `pre_command_oom_state`). Inside an `EXEC`, what memory was when the
/// `EXEC` started. As in Redis, memory is looked at once: a script that
/// started under the limit may write past it, and its writes go through
/// (the next command makes room); one that started over it has its writes
/// refused until its first is let through (`handler::run_from_script`).
/// Never for what a master sends, the AOF replayed, or on a replica, nor
/// while writes are paused.
#[cfg(feature = "lua")]
pub fn oom_at_start(ctx: &Ctx) -> bool {
    if crate::lazyfree::in_exec() {
        return EXEC_OOM.with(Cell::get);
    }
    ROOM_NOT_MADE.with(|not_made| not_made.replace(false))
        && !ctx.apply_replication
        && !ctx.repl_state.is_slave()
        && !crate::pause::expiry_deferred()
        && crate::commands::handler::check_memory_limit()
        && over_after_room()
}

thread_local! {
    /// Room was asked for before the command now running on this thread,
    /// memory over the limit, and none could be made ([`room_asked`]).
    static ROOM_NOT_MADE: Cell<bool> = const { Cell::new(false) };
}

/// Room was asked for before a command (`handler::run_command`), memory
/// being over the limit, and `made` says whether it was made: what a
/// script that command starts is held to ([`oom_at_start`]). Each time
/// room is asked for, the last word: a command that found memory under
/// the limit makes no room, and its script starts under it.
#[inline]
pub fn room_asked(made: bool) {
    ROOM_NOT_MADE.with(|not_made| not_made.set(!made));
}

/// Whether a `BLESS SET` that would mark a key is refused for memory, as
/// Redis's `denyoom` refuses it; `BLESS CLEAR`, `GET` and `SCAN` run
/// however much memory is in use ([`allowed_when_out_of_memory`] has
/// `BLESS`, and `handler::run_command` makes room for it all the same).
/// Refused, and counted as a refusal, when room could not be made before
/// the command and memory is still over the limit; inside an `EXEC`, when
/// it was over as the `EXEC` started; from a script, when the script's
/// writes are refused. Never for what a master sends, the AOF replayed, on
/// a replica, or while writes are paused.
pub fn bless_set_refused(ctx: &Ctx) -> bool {
    #[cfg(feature = "lua")]
    if crate::commands::script_refuses_writes() {
        refused_in_script(crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed));
        return true;
    }
    if ctx.apply_replication
        || ctx.repl_state.is_slave()
        || crate::pause::expiry_deferred()
        || !crate::commands::handler::check_memory_limit()
    {
        return false;
    }
    let over = if crate::lazyfree::in_exec() {
        EXEC_OOM.with(Cell::get)
    } else {
        ROOM_NOT_MADE.with(Cell::get) && over_after_room()
    };
    if over {
        refused(crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed));
    }
    over
}

/// Whether memory is over the limit as [`make_room`] judges it, read
/// afresh: room could not be made before the script's command, and
/// whether memory is still over now is what the script is held to.
#[cold]
#[inline(never)]
fn over_after_room() -> bool {
    let limit = crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed);
    limit != 0 && crate::memory_use::counted() > limit && !room_on_its_way(policy(), limit)
}

/// An `EXEC` running its commands, room made before them, as Redis makes
/// it before the `EXEC`; nothing is evicted or refused for memory for any
/// of them (`handler::run_command`, inside it).
pub struct ExecRoom(());

/// An `EXEC` is about to run its commands: room is made now, if memory is
/// over the limit (`make`, which says whether it was made). `Err` with the
/// refusal if it could not be, and a command queued may add to memory
/// ([`denied_when_out_of_memory`]): the transaction is discarded, as Redis
/// refuses such an `EXEC`.
#[inline]
pub fn exec_starts(
    queue: &[Vec<Vec<u8>>],
    make: impl FnOnce() -> bool,
) -> Result<ExecRoom, Vec<u8>> {
    let limit = crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed);
    // Not while writes are paused, as for any command (#424): nothing is
    // evicted, and nothing refused for memory, then.
    if limit != 0
        && !crate::pause::expiry_deferred()
        && crate::commands::handler::check_memory_limit()
    {
        return exec_room_over_limit(queue, make);
    }
    Ok(ExecRoom(()))
}

/// Before an `EXEC` takes its gates: whether it is to wait for values to go to
/// disk, being one that [`exec_starts`] would refuse if no room were made.
pub fn exec_waits_for_room(
    repl_state: &crate::replication::ReplState,
    queue: &[Vec<Vec<u8>>],
) -> bool {
    crate::store::demote::makes_room()
        && crate::store::demote::short_of(0)
        && !repl_state.is_slave()
        && !crate::pause::expiry_deferred()
        && queue.iter().any(|queued| {
            let cmd: Vec<&[u8]> = queued.iter().map(Vec::as_slice).collect();
            let name =
                String::from_utf8_lossy(cmd.first().unwrap_or(&&b""[..])).to_ascii_uppercase();
            denied_when_out_of_memory(&name, &cmd)
        })
}

#[cold]
#[inline(never)]
fn exec_room_over_limit(
    queue: &[Vec<Vec<u8>>],
    make: impl FnOnce() -> bool,
) -> Result<ExecRoom, Vec<u8>> {
    let made = make();
    if !made
        && queue.iter().any(|queued| {
            let Some(cmd0) = queued.first() else {
                return false;
            };
            let parts: Vec<&[u8]> = queued.iter().map(Vec::as_slice).collect();
            denied_when_out_of_memory(&String::from_utf8_lossy(cmd0).to_ascii_uppercase(), &parts)
        })
    {
        // Refused: what kept the room from being made, logged and counted
        // (`make` ran `make_room` on this thread just now).
        refused(crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed));
        return Err(crate::resp::write::resp_error(
            "EXECABORT Transaction discarded because of: OOM command not allowed when used \
             memory > 'maxmemory'.",
        ));
    }
    EXEC_OOM.with(|oom| oom.set(!made));
    Ok(ExecRoom(()))
}

impl Drop for ExecRoom {
    fn drop(&mut self) {
        EXEC_OOM.with(|oom| oom.set(false));
    }
}

/// `maxmemory` changed: whatever made deleting keys no use is looked at
/// again.
pub fn limit_changed() {
    STALLED_AT.store(0, Ordering::Relaxed);
    // The cap on what is in flight moves with the limit.
    crate::memory_use::reckon_in_flight_over_cap();
}

/// Whether keys that took `given` bytes have been evicted to no effect:
/// twice what memory use was over the limit by (`over`), and a megabyte
/// more, memory use (`used`) no lower than when it began (`began`), and
/// less than a quarter of it given back by the evicting itself (`freed`:
/// what this thread's own share of memory use came down by meanwhile, what
/// it freed and what it counted as held by a snapshot, `None` if it has no
/// count of its own).
///
/// Memory use alone does not say: other threads' writes add to it while
/// this one evicts (each makes room before it writes, and many write at
/// once), and so does what stops being left out of it, such as a queue
/// for a replica let go of. It can stay as high while every key evicted
/// here is freed, and a write was refused with keys to spare (#520). What
/// does say is a key deleted and its memory still allocated and counted:
/// held by something eviction does not know of. Deleting more of those
/// would empty the keyspace for nothing (#284).
/// `freed` is asked last, and only if the rest says so: it reads this
/// thread's counters, on every pass of an eviction at the limit.
fn fruitless(
    given: usize,
    over: usize,
    used: usize,
    began: usize,
    freed: impl FnOnce() -> Option<isize>,
) -> bool {
    given > over.saturating_mul(2).saturating_add(1 << 20)
        && used >= began
        && freed().is_none_or(|freed| freed < (given / 4) as isize)
}

/// What this thread has added to memory use, if it has a count of its
/// own: see [`fruitless`].
fn mine() -> Option<isize> {
    crate::memory_use::counted_by_this_thread()
}

/// `KIVIDB_TEST_FAILPOINTS` names `eviction-others-allocate`: as each key is
/// evicted, other threads are taken to allocate twice what it took, 8 MB
/// at most in all. Writers that outpace one thread's evicting for a while,
/// for a test to see that eviction goes on (#520).
fn others_allocate(given: usize) {
    static SO_FAR: AtomicUsize = AtomicUsize::new(0);
    const AT_MOST: usize = 8 << 20;
    let more = given.saturating_mul(2);
    if SO_FAR.fetch_add(more, Ordering::Relaxed) < AT_MOST {
        crate::memory_use::note_by_another_thread(more as isize);
    }
}

/// [`test_hooks`]: `eviction-others-allocate` ([`others_allocate`]).
const OTHERS_ALLOCATE: u8 = 1;
/// [`test_hooks`]: `eviction-frees-slowly` (see [`evict`]).
const FREES_SLOWLY: u8 = 2;
/// [`test_hooks`]: `eviction-taken-slowly` (see [`evict`]).
const TAKEN_SLOWLY: u8 = 4;
/// [`test_hooks`]: `eviction-chosen-slowly` (see [`evict`]).
const CHOSEN_SLOWLY: u8 = 8;

/// The test hooks `KIVIDB_TEST_FAILPOINTS` names, looked up once: a load on
/// every eviction after that.
fn test_hooks() -> u8 {
    static HOOKS: AtomicU8 = AtomicU8::new(u8::MAX);
    let hooks = HOOKS.load(Ordering::Relaxed);
    if hooks != u8::MAX {
        return hooks;
    }
    let hooks = if crate::aof::injected("eviction-others-allocate") {
        OTHERS_ALLOCATE
    } else {
        0
    } | if crate::aof::injected("eviction-frees-slowly") {
        FREES_SLOWLY
    } else {
        0
    } | if crate::aof::injected("eviction-taken-slowly") {
        TAKEN_SLOWLY
    } else {
        0
    } | if crate::aof::injected("eviction-chosen-slowly") {
        CHOSEN_SLOWLY
    } else {
        0
    };
    HOOKS.store(hooks, Ordering::Relaxed);
    hooks
}

fn make_room_in(ctx: &mut Ctx, policy: Policy, limit: usize, ordered: bool, dbs: &mut Dbs) -> bool {
    let volatile = policy.volatile();
    let mut fresh = false;
    let mut rng = rand::thread_rng();
    // A key that could not be deleted — it went between being chosen and
    // being deleted — is no reason to stop, but nothing but those is.
    let mut misses = 0;
    let mut looked_again = false;
    // Nor is an eviction that gives nothing back, now and then; but keys
    // that took far more than memory use was over by, evicted with memory
    // use no lower and their memory still allocated, are memory that
    // evicting keys does not give back: the keyspace was emptied that way
    // (#284). Rather than lose every key, stop, and refuse writes while
    // memory use stays that high. Whether it was given back is told by
    // this thread's own count, which other threads' writes do not move (see
    // `fruitless`).
    let began = crate::memory_use::counted();
    let began_here = mine();
    let over = began.saturating_sub(limit);
    let mut given = 0usize;
    let hooks = test_hooks();
    let others_allocating = hooks & OTHERS_ALLOCATE != 0;
    // Choices in a row that found only keys kept out of eviction.
    let mut only_blessed = 0;
    loop {
        let used = crate::memory_use::counted();
        if used <= limit {
            return true;
        }
        let freed = || {
            began_here
                .zip(mine())
                .map(|(then, now)| then.wrapping_sub(now))
        };
        if fruitless(given, over, used, began, freed) {
            STALLED_AT.store(used, Ordering::Relaxed);
            log_throttled!(
                60,
                crate::loglevel::WARN,
                "maxmemory: keys taking {given} bytes were evicted and memory use did not go \
                 down ({used} bytes counted against maxmemory {limit}, {} not counted): \
                 evicting stops, and writes are refused with OOM until memory use comes down",
                crate::memory_use::not_counted()
            );
            return false;
        }
        let (list, weights) = dbs.get(ctx, volatile, fresh);
        let (db, key, id) = match choose(ctx, policy, list, weights, &mut rng) {
            Chosen::Key(db, key, id) => (db, key, id),
            Chosen::OnlyBlessed => {
                only_blessed += 1;
                if only_blessed < BLESSED_ONLY_ROUNDS {
                    continue;
                }
                // What holds the memory is keys kept out of eviction: the
                // write goes through while memory use is no more than a
                // quarter over the limit, as in Redis 8.12, and room is made
                // at later writes if keys that can go come.
                return room_on_its_way(policy, limit) || used <= blessed_overuse(limit);
            }
            Chosen::Nothing => {
                if fresh {
                    // Nothing left to evict: refused, unless what is being
                    // freed makes the room (#520).
                    return room_on_its_way(policy, limit);
                }
                // Nothing where there were keys: ask again where they are.
                fresh = true;
                continue;
            }
        };
        fresh = false;
        only_blessed = 0;
        match evict(ctx, db, &key, id, volatile, ordered, hooks) {
            Some(size) => {
                misses = 0;
                given = given.saturating_add(size);
                if others_allocating {
                    others_allocate(size);
                }
            }
            None => {
                misses += 1;
                if misses > 64 {
                    // Gone before this thread could evict them: evicted or
                    // deleted by others. Once more, from where the keys
                    // are now; then as when nothing is left.
                    if looked_again {
                        return room_on_its_way(policy, limit);
                    }
                    looked_again = true;
                    misses = 0;
                    fresh = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// What freeing a list gives back, at least, is no more than freeing it
    /// gives back: a plain list's elements of every small size, empty ones
    /// included, and one of empty elements only.
    #[test]
    fn a_plain_list_frees_at_least_what_it_is_reckoned_at() {
        use crate::list_values::{Block, ListValues};
        let mut elements: Vec<Vec<u8>> = vec![vec![b'x'; 2_048]];
        for len in [0, 0, 1, 7, 8, 9, 16, 64, 1_025, 9_000] {
            elements.push(vec![b'e'; len]);
        }
        let list: ListValues = elements.iter().map(Vec::as_slice).collect();
        let mut empties: ListValues = [&[b'x'; 2_048][..]].into_iter().collect();
        for _ in 0..100 {
            empties.push_back(b"");
        }
        let _ = empties.pop_front_with(|_| ());
        for list in [list, empties] {
            assert!(!list.is_packed());
            let value = crate::types::KiviDBValue::List(Arc::new(parking_lot::RwLock::new(list)));
            let floor = freeing_at_least(crate::store::ValueRef::from(&value));
            assert!(floor >= 100 * std::mem::size_of::<Block>());
            let Some(before) = crate::memory_use::allocated_by_this_thread() else {
                return;
            };
            drop(value);
            let freed = before - crate::memory_use::allocated_by_this_thread().unwrap();
            assert!(floor as isize <= freed, "{floor} reckoned, {freed} freed");
        }
    }

    /// Eviction stops only once keys well past what memory use was over by
    /// have gone with memory use no lower and their memory not given back:
    /// not for a deletion or two that give nothing back, nor while memory
    /// use comes down, nor while what is evicted is freed (#520).
    #[test]
    fn eviction_stops_when_it_gives_nothing_back() {
        const MB: usize = 1 << 20;
        const KB: usize = 1 << 10;
        // Nothing freed here.
        let stops = |given, over, used, began| fruitless(given, over, used, began, || Some(0));
        // 8 KB over; 1.1 MB of keys evicted, memory use as it was.
        assert!(stops(MB + 17 * KB, 8 * KB, 100 * MB, 100 * MB));
        assert!(!stops(MB, 8 * KB, 100 * MB, 100 * MB));
        // Lower than when it began: the evictions are working.
        assert!(!stops(50 * MB, 8 * KB, 100 * MB - 1, 100 * MB));
        // Far over: twice that is evicted first.
        assert!(!stops(40 * MB, 20 * MB, 120 * MB, 120 * MB));
        assert!(stops(42 * MB, 20 * MB, 121 * MB, 120 * MB));
        // No count of its own: memory use alone says.
        assert!(fruitless(MB + 17 * KB, 8 * KB, 100 * MB, 100 * MB, || None));
    }

    /// What was evicted was freed, here: other threads' writes kept memory
    /// use as high (#520), and eviction goes on. Freed in part (a value
    /// something else still has a handle on), it goes on while a quarter of
    /// it is; and stops once less is.
    #[test]
    fn eviction_goes_on_while_what_it_evicts_is_freed() {
        const MB: usize = 1 << 20;
        const GIVEN: usize = 2 * MB;
        // 2 MB evicted, 8 KB over, memory use 1 MB higher than it began,
        // and `freed` of it freed here.
        let stops = |freed: isize| fruitless(GIVEN, 8 << 10, 101 * MB, 100 * MB, || Some(freed));
        assert!(!stops(GIVEN as isize));
        assert!(!stops(GIVEN as isize / 4));
        assert!(stops(GIVEN as isize / 4 - 1));
        // This thread allocated meanwhile more than it freed.
        assert!(stops(-(MB as isize)));
    }

    #[test]
    fn policies_by_name() {
        for (policy, name) in POLICIES {
            assert_eq!(Policy::parse(name), Some(policy));
            assert_eq!(policy.name(), name);
        }
        assert_eq!(Policy::parse("ALLKEYS-LRU"), Some(Policy::AllKeysLru));
        assert_eq!(Policy::parse("lru"), None);
        assert!(Policy::VolatileTtl.volatile() && !Policy::VolatileTtl.records_use());
        assert!(Policy::AllKeysLrm.records_use() && !Policy::AllKeysLrm.volatile());
    }

    #[test]
    fn frequency_decays_by_the_minute() {
        let word = Access::lfu_word(0, 12);
        // Ten minutes on, with one count a minute (the default).
        assert_eq!(Access::frequency(word, 10, 1), 2);
        assert_eq!(Access::frequency(word, 100, 1), 0);
        assert_eq!(Access::frequency(word, 0, 1), 12);
        // Every two minutes; and never.
        assert_eq!(Access::frequency(word, 10, 2), 7);
        assert_eq!(Access::frequency(word, 10_000, 0), 12);
        // The minutes wrap at 2^16, as Redis's do.
        let late = Access::lfu_word(0xfffe, 12);
        assert_eq!(Access::frequency(late, 0x1_0003, 1), 8);
    }

    /// A clock word and a count are told apart, and neither is read as the
    /// other: after a switch from LRU to LFU, or back, a key's word means
    /// nothing until the key is used again.
    #[test]
    fn a_word_says_what_it_holds() {
        let clock = Access::clock_word(CLOCK_BASE + 100);
        assert_eq!(Access::clock_of(clock), Some(CLOCK_BASE + 100));
        assert_eq!(Access::frequency(clock, 1, 1), LFU_INITIAL);
        let lfu = Access::lfu_word(1, 200);
        assert_eq!(Access::clock_of(lfu), None);
        assert_eq!(Access::frequency(lfu, 1, 1), 200);
        assert_eq!(Access::clock_of(0), None);
        assert_eq!(Access::frequency(0, 1, 1), LFU_INITIAL);
    }

    #[test]
    fn a_use_writes_what_the_policy_keeps() {
        let now = CLOCK_BASE + 7_200;
        let never = || -> f64 { panic!("no roll wanted") };
        assert_eq!(Access::after_use(42, Track::Off, now, never), 42);
        for track in [Track::Used, Track::Modified] {
            let word = Access::after_use(0, track, now, never);
            assert_eq!(Access::clock_of(word), Some(now));
            // Used again in the same second: the very same word, which is
            // what lets a read leave the line alone.
            assert_eq!(Access::after_use(word, track, now, never), word);
        }
        // The write that makes a key is no use of it: a new entry (a word
        // of 0) starts at the initial count, as Redis's new keys do.
        let new = Access::after_use(0, Track::Frequency, now, never);
        assert_eq!(Access::frequency(new, now / 60, 1), LFU_INITIAL);
        // Its first use always counts (the chance is 1 at the initial
        // count); so does a key's first use after a switch from LRU.
        let first = Access::after_use(new, Track::Frequency, now, || 0.99);
        assert_eq!(Access::frequency(first, now / 60, 1), LFU_INITIAL + 1);
        let clock = Access::clock_word(now);
        let first = Access::after_use(clock, Track::Frequency, now, || 0.99);
        assert_eq!(Access::frequency(first, now / 60, 1), LFU_INITIAL + 1);
        // Higher up, a use counts only on a lucky roll.
        let high = Access::lfu_word(now / 60, 100);
        assert_eq!(Access::after_use(high, Track::Frequency, now, || 0.5), high);
        assert_eq!(
            Access::frequency(
                Access::after_use(high, Track::Frequency, now, || 0.0),
                now / 60,
                1
            ),
            101
        );
        // 255 is the ceiling, and no roll is drawn for it.
        let top = Access::lfu_word(now / 60, 255);
        assert_eq!(Access::after_use(top, Track::Frequency, now, never), top);
    }

    /// A key sampled, with its expiry time when it was sampled from the keys
    /// with one, and its access word.
    type Sampled = (String, Option<u64>, u32);

    fn sample(
        shards: &[crate::store::Shard],
        volatile: bool,
        count: usize,
        rng: &mut impl Rng,
    ) -> Vec<Sampled> {
        let mut found = Vec::new();
        sample_db(shards, volatile, count, &[], rng, |_, _, e| {
            let expires = if volatile { e.expires() } else { None };
            found.push((
                crate::key_bytes::text_of(e.key()).into_owned(),
                expires,
                e.access(),
            ))
        });
        found
    }

    /// Shards filled unevenly, as one busy hash tag fills one in cluster
    /// mode: picked in proportion to their keys, a key of the full shard is
    /// as likely to be looked at as a key of the others (#294). (Picked
    /// evenly, the full shard's 7,000 keys came up an eighth of the time.)
    #[test]
    fn a_full_shard_is_sampled_as_often_as_its_keys_say() {
        let shards: Vec<crate::store::Shard> = (0..8)
            .map(|_| Arc::new(crate::store::ShardLock::default()))
            .collect();
        for i in 0..7_000 {
            shards[0].write().insert_str(format!("big{i}"), b"v");
        }
        for i in 0..1_000 {
            shards[1 + i % 7].write().insert_str(format!("k{i}"), b"v");
        }
        let mut weights = Vec::new();
        crate::store::shard_weights(&shards, false, &mut weights);
        assert_eq!(weights.last(), Some(&8_000));
        let mut rng = rand::thread_rng();
        let (mut big, mut all) = (0u32, 0u32);
        for _ in 0..20_000 {
            sample_db(&shards, false, 5, &weights, &mut rng, |shard, _, _| {
                all += 1;
                big += u32::from(shard == 0);
            });
        }
        // 7/8 of the keys; about 0.002 either way.
        let share = f64::from(big) / f64::from(all);
        assert!((0.85..0.90).contains(&share), "{share}");
    }

    /// Every key is as likely to be sampled as any other, wherever it is in
    /// its table: a key after a run of empty buckets no more than one after
    /// a full bucket. (Taken as a run of buckets from a random one, the key
    /// after the longest run of empty ones came up many times as often as
    /// the average key, and the keys in a run of full ones hardly at all.)
    #[test]
    fn every_key_is_as_likely_to_be_sampled() {
        let shard = crate::store::ShardLock::default();
        {
            let mut map = shard.write();
            for i in 0..3_000 {
                map.insert_str(format!("k{i}"), b"v");
            }
            // Gaps here and there: a third of the keys stay.
            for i in (0..3_000).filter(|i| i % 3 != 0) {
                map.remove(&format!("k{i}"));
            }
        }
        let map = shard.read();
        assert_eq!(map.len(), 1_000);
        let mut times = std::collections::HashMap::<String, u32>::new();
        let mut rng = rand::thread_rng();
        // 200 times each, on average.
        for _ in 0..40_000 {
            let n = sample_shard(&map, false, 5, &mut rng, |_, e| {
                *times
                    .entry(crate::key_bytes::text_of(e.key()).into_owned())
                    .or_default() += 1;
            });
            assert_eq!(n, 5);
        }
        assert_eq!(times.len(), 1_000);
        let least = *times.values().min().unwrap();
        let most = *times.values().max().unwrap();
        // Seven standard deviations either side (about 14 each).
        assert!(
            least >= 100 && most <= 300,
            "keys sampled from {least} to {most} times"
        );
    }

    /// Of the keys looked at for an eviction, the most unwanted goes, and
    /// the next most unwanted are kept for the next choice, each entry once;
    /// among keys as unwanted, the one looked at first.
    #[test]
    fn the_most_unwanted_goes_and_the_next_are_kept() {
        let spot = |id: usize, unwanted: Unwanted| Spot {
            db: 3,
            shard: 1,
            place: id * 10,
            id,
            unwanted,
        };
        let mut c = Choice::new();
        for (id, unwanted) in [
            (1, 10),
            (2, 30),
            (3, 20),
            (2, 30),
            (4, 5),
            (5, 25),
            (6, 1),
            (7, 40),
            (8, 20),
        ] {
            c.offer(spot(id, unwanted), format!("k{id}").as_bytes());
        }
        let ids = |s: &[Spot]| s.iter().map(|s| s.id).collect::<Vec<_>>();
        // 2 is there once; 8 is as unwanted as 3, and came after it.
        assert_eq!(ids(&c.top[..c.len]), [7, 2, 5, 3, 8]);
        assert_eq!(
            c.decide()
                .map(|(db, key, _)| (db, crate::key_bytes::text_of(&key).into_owned())),
            Some((3, "k7".to_string()))
        );
        let kept = KEPT_SPOTS.with(|k| k.get());
        assert_eq!(ids(&kept.spots[..kept.len]), [2, 5, 3, 8]);
        assert_eq!(kept.spots[0].place, 20);
        // Nothing looked at: nothing goes, and nothing is kept.
        assert!(Choice::new().decide().is_none());
        assert_eq!(KEPT_SPOTS.with(|k| k.get()).len, 0);
    }

    #[test]
    fn a_sample_is_no_more_than_was_asked_for_and_finds_what_there_is() {
        let shards: Vec<crate::store::Shard> = (0..8)
            .map(|_| Arc::new(crate::store::ShardLock::default()))
            .collect();
        let one = || crate::types::KiviDBValue::String(crate::types::SharedBytes::from("1"));
        let mut rng = rand::thread_rng();
        let keys = |found: Vec<Sampled>| -> Vec<String> {
            found.into_iter().map(|(key, _, _)| key).collect()
        };
        assert!(sample(&shards, false, 5, &mut rng).is_empty());
        assert!(sample(&shards, true, 5, &mut rng).is_empty());

        // One key, in one shard of eight: it is found wherever the walk starts.
        shards[3].write().insert("only", one());
        for _ in 0..50 {
            assert_eq!(keys(sample(&shards, false, 5, &mut rng)), ["only"]);
        }
        // Without a time to live it is no volatile policy's.
        assert!(sample(&shards, true, 5, &mut rng).is_empty());
        shards[3].write().set_expires("only", 1_234);
        for _ in 0..50 {
            assert_eq!(
                sample(&shards, true, 5, &mut rng),
                [("only".to_string(), Some(1_234), 0)]
            );
        }
        for i in 0..100 {
            shards[i % 8].write().insert(format!("k{i}"), one());
        }
        let found = sample(&shards, false, 5, &mut rng);
        assert_eq!(found.len(), 5, "{found:?}");
    }

    /// The volatile sample is from the keys with a time to live alone, as
    /// many as asked for, and spread over them rather than a run of them.
    #[test]
    fn a_volatile_sample_is_of_keys_with_a_time_to_live() {
        let shards: Vec<crate::store::Shard> = (0..2)
            .map(|_| Arc::new(crate::store::ShardLock::default()))
            .collect();
        for i in 0..1_000u64 {
            let mut map = shards[(i % 2) as usize].write();
            map.insert_str(format!("k{i}"), b"v");
            if i % 4 == 0 {
                map.set_expires(&format!("k{i}"), 10_000 + i);
            }
        }
        let mut rng = rand::thread_rng();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let found = sample(&shards, true, 5, &mut rng);
            assert_eq!(found.len(), 5);
            for (key, at, _) in found {
                let i: u64 = key[1..].parse().unwrap();
                assert_eq!(i % 4, 0, "{key} has no time to live");
                assert_eq!(at, Some(10_000 + i));
                seen.insert(i);
            }
        }
        // 1,000 picks of 250 keys: nearly all of them seen.
        assert!(seen.len() > 200, "{} of 250", seen.len());
    }
}
