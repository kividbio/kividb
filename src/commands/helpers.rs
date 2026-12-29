use crate::store::Key;
use crate::{
    store::{self, Store},
    types::KiviDBValue,
    vector::IndexStore,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Redis `when` / `SETEX` style upper bound: absolute deadline in milliseconds as `long long`.
pub const REDIS_WHEN_MAX_MS: i128 = 9223372036854775807; // i64::MAX

pub const ERR_VALUE_NOT_INTEGER: &str = "ERR value is not an integer or out of range";
pub const ERR_INVALID_EXPIRE_EXPIRE_CMD: &str = "ERR invalid expire time in 'expire' command";
pub const ERR_INVALID_EXPIRE_SET_CMD: &str = "ERR invalid expire time in 'set' command";
pub const ERR_INVALID_EXPIRE_GETEX_CMD: &str = "ERR invalid expire time in 'getex' command";
pub const ERR_INVALID_EXPIRE_PEXPIRE_CMD: &str = "ERR invalid expire time in 'pexpire' command";
pub const ERR_INVALID_EXPIRE_PEXPIREAT_CMD: &str = "ERR invalid expire time in 'pexpireat' command";
pub const ERR_INVALID_EXPIRE_EXPIREAT_CMD: &str = "ERR invalid expire time in 'expireat' command";
pub const ERR_INVALID_EXPIRE_SETEX_CMD: &str = "ERR invalid expire time in 'setex' command";
pub const ERR_INVALID_EXPIRE_PSETEX_CMD: &str = "ERR invalid expire time in 'psetex' command";
pub const ERR_INVALID_EXPIRE_MSETEX_CMD: &str = "ERR invalid expire time in 'msetex' command";
pub const ERR_INVALID_EXPIRE_INCREX_CMD: &str = "ERR invalid expire time in 'increx' command";

/// How a command gives a key's time: a time to live in seconds (`EX`,
/// `SETEX`, `EXPIRE`) or milliseconds (`PX`, `PSETEX`, `PEXPIRE`), or a Unix
/// time in seconds (`EXAT`, `EXPIREAT`) or milliseconds (`PXAT`,
/// `PEXPIREAT`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimeArg {
    Secs,
    Millis,
    UnixSecs,
    UnixMillis,
}

impl TimeArg {
    /// `EX`, `PX`, `EXAT` or `PXAT`, in any case.
    pub fn of_option(token: &[u8]) -> Option<TimeArg> {
        if token.eq_ignore_ascii_case(b"EX") {
            Some(TimeArg::Secs)
        } else if token.eq_ignore_ascii_case(b"PX") {
            Some(TimeArg::Millis)
        } else if token.eq_ignore_ascii_case(b"EXAT") {
            Some(TimeArg::UnixSecs)
        } else if token.eq_ignore_ascii_case(b"PXAT") {
            Some(TimeArg::UnixMillis)
        } else {
            None
        }
    }
}

/// Whether the running command comes from a master's stream or the AOF
/// being replayed rather than from a client. A time given there is taken as
/// it comes, within what the clock holds: an earlier version wrote, and a
/// master a clock tick ahead may send, one this refuses from a client, and
/// refused there the key or its time to live was lost.
#[inline]
pub fn applying_stream(ctx: &crate::commands::ctx::Ctx) -> bool {
    ctx.apply_replication || crate::expiry::replaying()
}

/// An integer argument of a command that writes, as Redis reads one
/// (`string2ll`): digits with a `-` before them at most, no `+`, no leading
/// zero, no space. From a master's stream or the AOF (`stream`) `+5`, `007`
/// and `-0` are numbers too, so that a record that is there is applied as it
/// is.
#[inline]
pub fn integer_arg(raw: &[u8], stream: bool) -> Option<i64> {
    if stream {
        std::str::from_utf8(raw).ok()?.parse().ok()
    } else {
        crate::commands::login::strict_integer(raw)
    }
}

/// [`integer_arg`] for a number our own records may write past `i64::MAX`
/// (a delivery count, a limit, an entries count): from a stream or the AOF
/// anything from `i64::MIN` to `u64::MAX`; from a client a `long long`.
#[inline]
pub fn integer_arg_wide(raw: &[u8], stream: bool) -> Option<i128> {
    if stream {
        std::str::from_utf8(raw)
            .ok()?
            .parse::<i128>()
            .ok()
            .filter(|n| (i128::from(i64::MIN)..=i128::from(u64::MAX)).contains(n))
    } else {
        crate::commands::login::strict_integer(raw).map(i128::from)
    }
}

/// A database number as Redis's `getIntFromObjectOrReply` reads it: an
/// integer, and one that fits 32 bits. See [`integer_arg`] for `stream`.
#[inline]
pub fn db_index_arg(raw: &[u8], stream: bool) -> Option<i64> {
    integer_arg(raw, stream).filter(|n| i32::try_from(*n).is_ok())
}

/// The deadline, in Unix milliseconds, of the time `n` a command gave a key,
/// checked as Redis's `getExpireMillisecondsOrReply` and
/// `expireGenericCommand` check it: past `i64::MAX` milliseconds,
/// `err_invalid`. With `positive`, a time of zero or less is `err_invalid`
/// too, as for `SET`, `GETEX`, `SETEX`, `PSETEX` and `MSETEX`.
///
/// From a stream ([`applying_stream`]): a deadline past `i64::MAX` ms is
/// taken as `i64::MAX` ms, and a Unix time of 0 as the epoch. 1.2.0 took
/// both, and wrote `SET … PXAT` up to `u64::MAX`.
///
/// Worked out in 128 bits: nothing here can overflow.
pub fn deadline_ms_of(
    n: i128,
    arg: TimeArg,
    err_invalid: &'static str,
    lenient: bool,
    positive: bool,
) -> Result<i128, &'static str> {
    let relative = matches!(arg, TimeArg::Secs | TimeArg::Millis);
    if positive && n <= 0 && !(lenient && !relative && n == 0) {
        return Err(err_invalid);
    }
    let secs = matches!(arg, TimeArg::Secs | TimeArg::UnixSecs);
    if secs && !lenient && (n > (i64::MAX / 1000) as i128 || n < (i64::MIN / 1000) as i128) {
        return Err(err_invalid);
    }
    let ms = if secs { n * 1000 } else { n };
    let when = if relative {
        wall_now_ms_i128() + ms
    } else {
        ms
    };
    if when > REDIS_WHEN_MAX_MS {
        return if lenient {
            Ok(REDIS_WHEN_MAX_MS)
        } else {
            Err(err_invalid)
        };
    }
    if when < i64::MIN as i128 {
        return Err(err_invalid);
    }
    Ok(when)
}

/// A time argument as Redis reads it, a `long long`: anything else is
/// `ERR value is not an integer or out of range`, before any bound is
/// looked at. From a stream, up to `u64::MAX`, which 1.2.0 wrote.
#[inline]
pub fn time_arg_of(arg: &[u8], lenient: bool) -> Result<i128, &'static str> {
    if !lenient && crate::commands::login::strict_integer(arg).is_none() {
        return Err(ERR_VALUE_NOT_INTEGER);
    }
    match parse_bytes_as_i128(arg) {
        Some(n) if i64::try_from(n).is_ok() => Ok(n),
        Some(n) if lenient && (0..=u64::MAX as i128).contains(&n) => Ok(n),
        _ => Err(ERR_VALUE_NOT_INTEGER),
    }
}

/// `when` (Unix ms) as the `SystemTime` a key keeps. Past what the
/// platform's clock holds: `err_invalid`, or, from a stream, the furthest
/// it holds.
#[inline]
fn system_time_of(
    when: i128,
    err_invalid: &'static str,
    lenient: bool,
) -> Result<SystemTime, &'static str> {
    match system_time_from_unix_millis_i128(when) {
        Some(t) => Ok(t),
        None if lenient && when > 0 => Ok(from_unix_ms(when as u64)),
        None => Err(err_invalid),
    }
}

/// The deadline a key is given by `SET`, `GETEX` or `MSETEX` with `EX`,
/// `PX`, `EXAT` or `PXAT`, or by `SETEX` or `PSETEX`, as Redis's
/// `getExpireMillisecondsOrReply`: not an integer, then zero or less or past
/// the latest, refused. See [`deadline_ms_of`] for a stream.
#[inline]
pub fn key_deadline(
    raw: &[u8],
    arg: TimeArg,
    err_invalid: &'static str,
    lenient: bool,
) -> Result<SystemTime, &'static str> {
    let n = time_arg_of(raw, lenient)?;
    let when = deadline_ms_of(n, arg, err_invalid, lenient, true)?;
    system_time_of(when, err_invalid, lenient)
}

/// The time `EXPIRE`, `PEXPIRE`, `EXPIREAT` or `PEXPIREAT` gives, as
/// Redis's `expireGenericCommand` reads it: the number given, and the
/// deadline. Zero or less is taken; the caller deletes the key for it.
#[inline]
pub fn expire_deadline(
    raw: &[u8],
    arg: TimeArg,
    err_invalid: &'static str,
    lenient: bool,
) -> Result<(i128, SystemTime), &'static str> {
    let n = time_arg_of(raw, lenient)?;
    let when = deadline_ms_of(n, arg, err_invalid, lenient, false)?;
    Ok((n, system_time_of(when, err_invalid, lenient)?))
}

/// Optional `[NX | XX | GT | LT]` modifiers on `EXPIRE` / `PEXPIRE` / `EXPIREAT` / `PEXPIREAT`
/// (same semantics as Redis `expireGenericCommand`).
#[derive(Default, Clone, Copy)]
pub struct ExpireModifierFlags {
    pub nx: bool,
    pub xx: bool,
    pub gt: bool,
    pub lt: bool,
}

/// Parse trailing tokens from `cmd[start..]` as expire modifiers; errors match Redis strings.
pub fn parse_expire_modifier_flags(
    cmd: &[&[u8]],
    start: usize,
) -> Result<ExpireModifierFlags, String> {
    let mut f = ExpireModifierFlags::default();
    let mut i = start;
    while i < cmd.len() {
        let raw = match parse_utf8(cmd[i]) {
            Some(s) => s,
            None => return Err("ERR syntax error".to_string()),
        };
        let u = raw.to_ascii_uppercase();
        match u.as_str() {
            "NX" => f.nx = true,
            "XX" => f.xx = true,
            "GT" => f.gt = true,
            "LT" => f.lt = true,
            _ => {
                return Err(format!("ERR Unsupported option {}", raw));
            }
        }
        i += 1;
    }
    if (f.lt || f.gt || f.xx) && f.nx {
        return Err(
            "ERR NX and XX, GT or LT options at the same time are not compatible".to_string(),
        );
    }
    if f.gt && f.lt {
        return Err("ERR GT and LT options at the same time are not compatible".to_string());
    }
    Ok(f)
}

/// Redis `expireGenericCommand` conditional checks (absolute `new_abs` vs existing deadline).
pub fn expire_modifier_allows_set(
    flags: &ExpireModifierFlags,
    current: Option<SystemTime>,
    new_abs: SystemTime,
) -> bool {
    if flags.nx && current.is_some() {
        return false;
    }
    if flags.xx && current.is_none() {
        return false;
    }
    // GT: set only if the new absolute deadline is after the current one. A
    // key with no time to live has, for this, an infinite one: nothing is
    // after it.
    if flags.gt && current.is_none_or(|c| new_abs <= c) {
        return false;
    }
    if flags.lt
        && let Some(c) = current
        && new_abs >= c
    {
        return false;
    }
    true
}

/// Wall clock in ms since UNIX epoch, matching [`crate::script_clock::ttl_wall_ms_now`].
#[inline]
pub fn wall_now_ms_i128() -> i128 {
    crate::script_clock::ttl_wall_ms_now() as i128
}

/// Parse a command token as a base-10 `i128` (no leading-only whitespace edge cases in Redis).
#[inline]
pub fn parse_bytes_as_i128(arg: &[u8]) -> Option<i128> {
    let s = std::str::from_utf8(arg).ok()?;
    if s.is_empty() {
        return None;
    }
    s.parse().ok()
}

/// Absolute [`SystemTime`] from signed Unix milliseconds (past → before UNIX_EPOCH).
pub fn system_time_from_unix_millis_i128(ms: i128) -> Option<SystemTime> {
    if ms >= 0 {
        let u = u64::try_from(ms).ok()?;
        UNIX_EPOCH.checked_add(Duration::from_millis(u))
    } else {
        let neg = ms.checked_neg()?;
        let u = u64::try_from(neg).ok()?;
        UNIX_EPOCH.checked_sub(Duration::from_millis(u))
    }
}

/// `PTTL`: what is left of a time to live that ends at `at` (Unix ms), in
/// milliseconds, as Redis's `ttlGenericCommand` has it: the end less now,
/// both whole milliseconds, and 0, never less, for a key still there in the
/// millisecond it ends in.
#[inline]
pub fn ttl_remaining_ms(at: u64) -> i64 {
    i64::try_from(at.saturating_sub(now_ms())).unwrap_or(i64::MAX)
}

/// `TTL` and `EXPIRETIME`: milliseconds to the nearest second, a half up,
/// as Redis's `(ms + 500) / 1000`. `SET k v PX 1499` has a `TTL` of 1, and
/// `PX 1500` one of 2 (#557). In 128 bits, as Redis: the latest deadline,
/// `i64::MAX` ms, is 9223372036854776 s there, where saturating gave one
/// less.
#[inline]
pub fn ms_to_nearest_secs(ms: i64) -> i64 {
    ((ms as i128 + 500) / 1000) as i64
}

#[macro_export]
macro_rules! read_lock {
    ($shard:expr) => {
        $shard.read()
    };
}

#[macro_export]
macro_rules! write_lock {
    ($shard:expr) => {
        $shard.write()
    };
}

/// Most keys one batch deletes from a shard between releases of its locks.
const ACTIVE_EXPIRE_BATCH: usize = 1024;

/// Most keys a sweep of a shard's keys with a time to live looks at under
/// one lock of the shard (`ShardMap::sweep_ttl`): some tens of
/// microseconds.
const TTL_SWEEP_STEPS: usize = 2048;

/// How long one cycle may run: a quarter of the time between cycles, as in
/// Redis. Reads expire keys lazily whatever this does.
const ACTIVE_EXPIRE_BUDGET: Duration = Duration::from_millis(25);

/// A cycle whose time runs out while more than this percentage of the keys
/// it looked at were past their time is behind, and the next starts at once:
/// Redis's `ACTIVE_EXPIRE_CYCLE_ACCEPTABLE_STALE`.
const ACTIVE_EXPIRE_STALE_PERCENT: usize = 10;

/// Where the active expiry cycle has got to. A cycle that runs out of time
/// is taken up from here by the next.
#[derive(Default)]
pub struct ExpireCursor {
    db: usize,
    shard: usize,
    /// This cycle's share of the shards: those whose number is `part` modulo
    /// `parts` (one thread of several, each with its own). `parts` 0 is 1.
    part: usize,
    parts: usize,
}

impl ExpireCursor {
    /// The cursor of expiry thread `part` of `parts`.
    pub fn part(part: usize, parts: usize) -> Self {
        Self {
            part,
            parts,
            ..Self::default()
        }
    }

    fn parts(&self) -> usize {
        self.parts.max(1)
    }

    fn owns(&self, shard: usize) -> bool {
        shard % self.parts() == self.part
    }
}

/// Threads that expire keys, each going through its own share of the
/// shards: a quarter of the cores, at least one. One thread deleted at most
/// about 700,000 keys a second, and a pipelined load of `SET ... EX` on 8
/// vCPUs wrote about 650,000 a second: it fell behind, and memory grew until
/// the server was killed. Each rests 100 ms between cycles when it is not
/// behind, so the threads cost next to nothing when there is little to do.
fn expiry_threads() -> usize {
    crate::cpus::available_parallelism()
        .map(|n| n.get() / 4)
        .unwrap_or(1)
        .max(1)
}

/// Active expiration (Redis `activeExpireCycle`): remove the keys whose time
/// has passed, in every database, without waiting for them to be read.
///
/// It goes round every shard of every database once, and stops when it has,
/// or when its time is up. It returns whether it is behind: its time ran out
/// while more than a tenth of the keys it looked at were past their time
/// ([`ACTIVE_EXPIRE_STALE_PERCENT`]), so the caller should come back at once
/// rather than in 100 ms. Running out of time with few expired keys found is
/// not being behind: the next cycle takes up where this one stopped. In a
/// shard it finds the keys past their time [`ACTIVE_EXPIRE_BATCH`] at a time,
/// each pass over the shard's list of keys with a time to live stopping at
/// its batch's last key, and deletes each batch under one lock of the shard.
///
/// It used to take twenty keys at a time, each time searching the shard from
/// its start: every twenty passed over the same live keys again, so the more
/// keys a shard held the slower it went. Under a steady stream of `SET ...
/// EX`, keys came due faster than that removed them (about 80,000 a second at
/// 17 million keys), and memory grew without end (#87).
///
/// Coming back at once whenever its time ran out, as #87's fix first did,
/// kept it scanning without a pause under steady TTL traffic: a pass over
/// 1.8 million live keys takes more than its 25 ms, and each found only the
/// few that had come due since. That was a whole core of eight, taken from
/// the workers, with its shard locks in their way.
///
/// `target` is where the store's expired keys are told (`expiry::of`),
/// found once by the thread rather than on every cycle.
pub fn active_expire_cycle(
    store: &Store,
    index_store: &IndexStore,
    cursor: &mut ExpireCursor,
    target: Option<&crate::expiry::Target>,
) -> bool {
    let started = std::time::Instant::now();
    let mut tally = CycleTally::default();
    let behind = expire_cycle(store, index_store, cursor, target, &mut tally);
    // For `INFO`: once a cycle, never by a command.
    if tally.ran {
        crate::stats::note_expire_cycle(
            started.elapsed().as_micros() as u64,
            tally.capped,
            tally.seen,
            tally.due,
        );
    }
    behind
}

/// What one [`active_expire_cycle`] did, for `INFO`: whether it looked at
/// any shard, whether its time ran out, the keys it looked at and those
/// past their time.
#[derive(Default)]
struct CycleTally {
    ran: bool,
    capped: bool,
    seen: usize,
    due: usize,
}

fn expire_cycle(
    store: &Store,
    index_store: &IndexStore,
    cursor: &mut ExpireCursor,
    target: Option<&crate::expiry::Target>,
    tally: &mut CycleTally,
) -> bool {
    // A replica expires nothing itself: its master's `DEL`s say what has
    // gone (see `expiry`). Its clients are told a key past its time is not
    // there all the same. Unless its master sends no `DEL`s (before 1.1.3).
    if target.is_some_and(crate::expiry::Target::on_replica) {
        return false;
    }
    // Whom the keys it expires are told to, if anyone.
    let told = target.filter(|target| target.observed());
    // The shards this cycle's part owns.
    let shards: usize = store
        .iter()
        .map(|db| (0..db.len()).filter(|&s| cursor.owns(s)).count())
        .sum();
    if shards == 0 {
        return false;
    }
    tally.ran = true;
    let started = std::time::Instant::now();
    let mut visited = 0usize;
    let behind = stale;
    while visited < shards {
        if cursor.db >= store.len() {
            cursor.db = 0;
        }
        let db_values = &store[cursor.db];
        if cursor.shard >= db_values.len() {
            cursor.db += 1;
            cursor.shard = 0;
            continue;
        }
        if !cursor.owns(cursor.shard) {
            cursor.shard += 1;
            continue;
        }
        let (db, shard) = (cursor.db, cursor.shard);
        if !db_values[shard].holds_no_ttl() {
            let now = now_ms();
            // About every 20 s, the keys that may come due before the next
            // horizon are set apart from those that cannot, so that a pass
            // looks only at those (#618): before, every cycle went over every
            // key with a time to live, due or not.
            if read_lock!(db_values[shard]).ttl_sweep_due(now) {
                db_values[shard].sweep_ttl(now, TTL_SWEEP_STEPS);
            }
            // A batch at a time: a pass stops at the batch's last key, so it
            // copies no more keys than it deletes. Collecting every due key
            // of the shard first copied all of them, again each cycle, when
            // the budget ran out after the first batch: with 49 million keys
            // the thread spent its time copying and deleted 5,000 a second.
            loop {
                let (looked, due) = expire_pass(store, index_store, db, shard, now, told);
                tally.seen += looked;
                tally.due += due;
                if started.elapsed() >= ACTIVE_EXPIRE_BUDGET {
                    // This shard is gone through again next time: what is
                    // left of it, and what has come due since.
                    tally.capped = true;
                    return behind(tally.seen, tally.due);
                }
                if due < ACTIVE_EXPIRE_BATCH {
                    break;
                }
            }
        }
        cursor.shard += 1;
        visited += 1;
        if visited.is_multiple_of(64) && started.elapsed() >= ACTIVE_EXPIRE_BUDGET {
            tally.capped = visited < shards;
            return visited < shards && behind(tally.seen, tally.due);
        }
    }
    false
}

/// One pass over shard `shard` of database `db`: up to
/// [`ACTIVE_EXPIRE_BATCH`] keys past their time at `now` (milliseconds since
/// the Unix epoch), the pass stopping at the last of them, deleted. Returns
/// how many keys it looked at and how many were due.
fn expire_pass(
    store: &Store,
    index_store: &IndexStore,
    db: usize,
    shard: usize,
    now: u64,
    told: Option<&crate::expiry::Target>,
) -> (usize, usize) {
    // Found with the shard locked for reading: what reads it goes on.
    let (due, looked) = read_lock!(store[db][shard]).due(now, ACTIVE_EXPIRE_BATCH);
    if told.is_some() {
        // Each `DEL` is ordered against the writes to its key, which wait
        // on it meanwhile: a few keys at a time, so that a batch does not
        // hold the order of a thousand keys at once.
        for part in due.chunks(TOLD_BATCH) {
            expire_batch(store, index_store, db, shard, part, now, told);
        }
    } else if !due.is_empty() {
        expire_batch(store, index_store, db, shard, &due, now, None);
    }
    (looked, due.len())
}

/// How many keys active expiry deletes under one lock of their shard while
/// their `DEL`s are propagated.
const TOLD_BATCH: usize = 64;

/// Delete every key of `store` whose time to live ended before `before`
/// (milliseconds since the Unix epoch), propagating nothing; returns how
/// many went. What a replica does once, at a partial resync with a master
/// that sends the deletion of every key it expires, for the keys no master
/// will send one of: those that went past their time under a master that
/// sent none (`ReplState::expiry_sweep_owed`, #231). A key whose hash tag a
/// script holds is left, as by the sweep, for that master's deletion.
pub fn expire_keys_due_before(store: &Store, index_store: &IndexStore, before: u64) -> usize {
    let mut deleted = 0;
    for db in 0..store.len() {
        for shard in 0..store[db].len() {
            if store[db][shard].holds_no_ttl() {
                continue;
            }
            loop {
                let (due, _) = read_lock!(store[db][shard]).due(before, ACTIVE_EXPIRE_BATCH);
                let full = due.len() == ACTIVE_EXPIRE_BATCH;
                let gone = expire_batch(store, index_store, db, shard, &due, before, None);
                deleted += gone;
                // A batch of which nothing went (all held) would be found
                // again: go on to the next shard.
                if !full || gone == 0 {
                    break;
                }
            }
        }
    }
    deleted
}

/// Whether more than [`ACTIVE_EXPIRE_STALE_PERCENT`] of the `seen` keys
/// were `due`: a cycle whose time ran out with this true is behind.
fn stale(seen: usize, due: usize) -> bool {
    due > 0 && due * 100 > seen * ACTIVE_EXPIRE_STALE_PERCENT
}

/// Delete the keys of `batch`, all in shard `shard` of database `db`, that
/// are still past their time, under one lock of the shard; returns how many
/// went. A key given a new
/// time meanwhile, or a new value without one, is left alone. With `told`,
/// the `DEL` of each key deleted is propagated, as a write's record is:
/// holding the write gate and the keys' order from before they go.
///
/// Inside the command gate, as a command: not in the middle of a
/// transaction or a script, which is one step, nor of a script that runs
/// beside others under the keys' hash tag (`tag_locks`). Taken there, the
/// key went from under the script, and its `DEL` went ahead of the script's
/// writes. And nothing while a dataset is being loaded (`expiry::Loading`).
///
/// The tags' locks are not waited for (`tag_locks::try_lock_keys`): a key
/// whose tag is held is left for the next cycle. Waiting for one, holding a
/// slot of the write gate, hung the server: a read under the tag that found
/// a key expired waited for the same slot, behind a checkpoint that waited
/// for the sweep.
fn expire_batch(
    store: &Store,
    index_store: &IndexStore,
    db: usize,
    shard: usize,
    batch: &[Key],
    now: u64,
    told: Option<&crate::expiry::Target>,
) -> usize {
    // In the order a command takes them: the command gate, the write gate,
    // the keys' tags' locks, the keys' order.
    let _command = crate::command_gate::enter();
    let _gate = told.map(|_| crate::write_gate::enter());
    let tags = if crate::tag_locks::enabled() {
        crate::tag_locks::try_lock_keys(batch.iter().map(|k| k.as_bytes()))
    } else {
        None
    };
    // The keys of a tag that is held are left for the next cycle.
    let batch: Vec<&Key> = match &tags {
        Some(tags) if tags.left_some() => batch
            .iter()
            .filter(|key| tags.may_take(key.as_bytes()))
            .collect(),
        _ => batch.iter().collect(),
    };
    if batch.is_empty() {
        return 0;
    }
    let ordered = told.map(|_| crate::expiry::order(db, batch.iter().map(|k| k.as_bytes())));
    let unobserved = unobserved_order(told.is_none(), db, batch.iter().map(|k| k.as_bytes()));
    // Writes were paused, for a handoff say, while this waited for the
    // gate: a `DEL` now would come after the cut the handoff took. The
    // keys go once the pause is over.
    if ordered.is_some() && crate::pause::expiry_deferred() {
        return 0;
    }
    // The keys taken are marked leaving until they have left their indexes
    // too (see `vector::mark_leaving`), where the database has one.
    let id = crate::vector::store_id(store);
    let marks = crate::vector::has_index_of(index_store, db);
    let mut gone: Vec<&Key> = Vec::with_capacity(batch.len());
    let mut freed: Vec<store::Taken> = Vec::with_capacity(batch.len());
    {
        let mut values = write_lock!(store[db][shard]);
        // Looked at with the shard locked: a load counted in after this
        // finds the keys gone before it writes to them.
        if !crate::expiry::loading() {
            for key in batch.iter().copied() {
                if let Some(value) = values.remove_if_due(key, now) {
                    // Announced before the shard is let go of (see
                    // `delete_key_if_expired`).
                    crate::keyspace_events::notify_expired(store, db, key);
                    if marks {
                        crate::vector::mark_leaving(id, db, key);
                    }
                    freed.push(value);
                    gone.push(key);
                }
            }
        }
    }
    if let Some(told) = told {
        told.propagate(db, gone.iter().map(|key| key.as_bytes()));
    }
    drop(ordered);
    drop(unobserved);
    // Freed outside the lock.
    drop(freed);
    let count = gone.len();
    for key in gone {
        crate::stats::record_expired();
        crate::stats::EXPIRED_KEYS_ACTIVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::watch::expired(store, db, key);
        crate::tracking::expired(store, key);
        // Out of its indexes when the shard was let go of
        // (`ShardMap::remove`).
        if marks {
            crate::vector::unmark_leaving(id, db, key);
        }
    }
    count
}

/// How often each expiry thread looks for tables to shrink.
const SHRINK_PERIOD: Duration = Duration::from_secs(1);

/// Shrink the tables, and lists of keys with a time to live, of `cursor`'s
/// shards that keys have mostly left ([`store::ShardLock::shrink_if_sparse`],
/// #113), and finish the growth of those growing
/// ([`store::ShardLock::step_growth`], #752).
fn shrink_sparse_tables(store: &Store, cursor: &ExpireCursor) {
    for db in store.iter() {
        for (s, shard) in db.iter().enumerate() {
            if cursor.owns(s) {
                shard.step_growth();
                shard.shrink_if_sparse();
            }
        }
    }
}

/// The order of `keys` (`write_order`), for an expiry that nothing observes
/// (`unobserved`) and so takes neither the write gate nor `expiry::order`:
/// a client's write to one of them holds it from before it reads the key
/// until after it has written it, and the expiry falls before or after the
/// whole of that write (#271). Nothing when this thread is alone, or holds
/// the order already.
pub(crate) fn unobserved_order<'a>(
    unobserved: bool,
    db: usize,
    keys: impl Iterator<Item = &'a [u8]>,
) -> Option<crate::write_order::OrderGuard> {
    (unobserved && !crate::command_gate::alone_on_this_thread())
        .then(|| crate::write_order::lock_keys(db, keys))
}

/// Lazy TTL: delete an expired key before a read and return true if it was removed.
#[inline]
pub fn lazy_expire_key(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    if is_expired(store, db, key) {
        delete_key_if_expired(store, db, key)
    } else {
        false
    }
}

/// What a read does with a key it has found expired: deletes it, as
/// [`delete_key_if_expired`] does, unless writes are paused
/// ([`crate::pause::expiry_deferred`]). Then the key is left where it is, to
/// be deleted, counted and announced once the pause is over, and the read
/// takes it as gone all the same. Returns whether it is to be taken as gone.
///
/// For reads only. A write that goes on to work on the key needs it really
/// gone, and writes are held while writes are paused, so they never meet a
/// key left this way.
#[inline]
pub fn expire_on_read(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    if crate::pause::expiry_deferred() {
        return true;
    }
    delete_key_if_expired(store, db, key)
}

/// [`lazy_expire_key`] for a read: see [`expire_on_read`].
#[inline]
pub fn lazy_expire_on_read(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    is_expired(store, db, key) && expire_on_read(store, db, key)
}

/// Background sampler so keys — and hash fields — expire without a read
/// (Redis `active_expire_cycle`). `pubsub` is where their expiry is announced.
pub fn spawn_active_expire_task(
    store: Store,
    index_store: IndexStore,
    pubsub: crate::pubsub::PubSubHub,
    latency: crate::latency::SharedLatencyTracker,
    repl_state: &std::sync::Arc<crate::replication::ReplState>,
    hub_tx: &crate::replication::HubTx,
) {
    crate::keyspace_events::register_hub(&store, &pubsub);
    // Where the keys it expires are told (see `expiry`).
    crate::expiry::register(&store, repl_state, hub_tx);
    crate::vector::register_index_store(&store, &index_store);
    // Whatever the store already holds that has field TTLs. At startup that
    // is nothing yet: the dataset is loaded after this, and rescanned then.
    crate::field_expiry::rescan(&store);
    let parts = expiry_threads();
    for part in 0..parts {
        let (store, index_store) = (store.clone(), index_store.clone());
        // The first thread also reports the latency event and sweeps the
        // hash fields' times.
        let latency = (part == 0).then(|| latency.clone());
        crate::cpus::spawn(move || {
            let mut cursor = ExpireCursor::part(part, parts);
            let target = crate::expiry::of(&store);
            // Every 100 ms, as Redis's `hz 10`; straight after a cycle that
            // is behind (its time ran out while more than a tenth of what it
            // looked at was expired), as Redis goes on while it keeps finding
            // them.
            let mut wait = Duration::from_millis(100);
            let mut shrunk_at = std::time::Instant::now();
            loop {
                // The first thread also finishes the resizes of large sets
                // that their writes left part-way (#764), in the time it
                // would sleep, whatever stops the expiry below: a replica's
                // and a paused server's sets resize too.
                if part == 0 {
                    sleep_finishing_resizes(wait);
                } else {
                    std::thread::sleep(wait);
                }
                // Nothing expires while writes are paused, as in Redis: the
                // keys and fields that come due meanwhile go once the pause
                // is over. Nor while a dataset is being loaded: the load
                // says what is gone, by the `DEL`s in it (`expiry::Loading`).
                // Nor once a shutdown has ended the write stream: the keys
                // that come due go after the restart.
                if !crate::expiry::active() {
                    wait = Duration::from_millis(100);
                    continue;
                }
                if crate::pause::expiry_deferred()
                    || crate::expiry::loading()
                    || target
                        .as_ref()
                        .is_some_and(crate::expiry::Target::stream_closed)
                {
                    continue;
                }
                let started = std::time::Instant::now();
                let behind =
                    active_expire_cycle(&store, &index_store, &mut cursor, target.as_ref());
                wait = Duration::from_millis(if behind { 1 } else { 100 });
                if shrunk_at.elapsed() >= SHRINK_PERIOD {
                    shrink_sparse_tables(&store, &cursor);
                    shrunk_at = std::time::Instant::now();
                }
                let Some(latency) = &latency else {
                    continue;
                };
                // Redis's `expire-cycle` latency event: a cycle that took at
                // least `latency-monitor-threshold` ms (0, the default, is
                // off).
                let threshold = crate::latency::threshold_ms();
                let took = started.elapsed().as_millis() as u64;
                if threshold > 0 && took >= threshold {
                    latency.record("expire-cycle", took.min(u32::MAX as u64) as u32);
                }
                crate::field_expiry::sweep_in_turn(&store, &index_store);
            }
        });
    }
}

/// Of each [`RESIZE_SLICE`] of an expiry thread's sleep, the time it works
/// on the large sets and hashes handed to the background
/// (`member_set::after_write`, `hash_fields::after_write`).
const RESIZE_WORK: Duration = Duration::from_millis(1);
const RESIZE_SLICE: Duration = Duration::from_millis(2);
/// How often an expiry thread with nothing to resize looks again.
const RESIZE_IDLE_SLICE: Duration = Duration::from_millis(10);

/// Sleep for `wait`, working on the large sets' and hashes' resizes
/// meanwhile, if any are waiting: [`RESIZE_WORK`] of every
/// [`RESIZE_SLICE`], a step at a time under each one's lock
/// (`resize_background::step_background`), so that no writer waits on it
/// for longer than a step, and the thread gets back to expiring when it
/// would have.
fn sleep_finishing_resizes(wait: Duration) {
    let until = std::time::Instant::now() + wait;
    loop {
        let now = std::time::Instant::now();
        if now >= until {
            return;
        }
        if !crate::resize_background::background_pending() {
            // In slices, so that a set handed over meanwhile is worked on
            // within one, not after the whole wait.
            std::thread::sleep(RESIZE_IDLE_SLICE.min(until - now));
            continue;
        }
        crate::resize_background::step_background(RESIZE_WORK);
        let now = std::time::Instant::now();
        if now >= until {
            return;
        }
        std::thread::sleep((RESIZE_SLICE - RESIZE_WORK).min(until - now));
    }
}

/// Glob-style match (Redis KEYS / PSUBSCRIBE). Fast path avoids `glob::Pattern` stack use on
/// huge `*?…` patterns; bracket / escape syntax defers to `glob`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    super::glob_redis::matches(pattern.as_bytes(), text.as_bytes())
}

/// [`glob_match`] of bytes: a channel's name need not be UTF-8.
pub fn glob_match_bytes(pattern: &[u8], text: &[u8]) -> bool {
    super::glob_redis::matches(pattern, text)
}

/// How many keys, or elements, a command goes through before it is long
/// enough for [`long_work`] to move it off the runtime: a few milliseconds of
/// work. Below it, what moving costs (a thread handed the runtime's work, tens
/// of microseconds) is more than what it saves.
pub const LONG_WORK: usize = 65_536;

/// Run `f`, a command's work over `units` keys or elements, so that other
/// clients are served meanwhile.
///
/// On the Tokio runtime a command runs on a worker thread, inline. The
/// worker that got the command is, often, the one that was waiting on the
/// sockets for the others: while it runs a long command nothing waits on
/// them, and every connection's next command waits for this one to end,
/// whatever thread would have served it (#754). So past [`LONG_WORK`] the
/// work runs with the worker's other tasks handed to another thread, as
/// `tokio::task::block_in_place` does. On the io_uring runtime, each thread
/// serves its own connections, and only those wait.
#[inline]
pub fn long_work<R>(units: usize, f: impl FnOnce() -> R) -> R {
    if units >= LONG_WORK {
        crate::cluster::migration::off_the_runtime(f)
    } else {
        f()
    }
}

/// How long the Tokio runtime keeps an idle thread of its blocking pool.
///
/// [`long_work`] hands its worker's tasks to a thread of that pool, and the
/// thread the command ran on joins the pool when it ends. With Tokio's
/// default of 10 s, long commands further apart than that made a new thread
/// each time, and every new thread that runs a command takes, for good, a
/// slot of the command gate and of the write gate and a stripe of
/// `memory_use`: past 128 slots every `EXEC` and script takes all 128.
/// Kept for hours, the threads that served long commands serve the next.
pub const RUNTIME_THREAD_KEEP_ALIVE: std::time::Duration =
    std::time::Duration::from_secs(6 * 60 * 60);

/// Have the Tokio runtime being built, of `workers` workers, serve the
/// connections that are ready in turn.
///
/// A worker's queue has 256 places, and what does not fit goes to a queue
/// all workers share, which by default a busy one takes from about once in
/// 30 polls. With 500 busy connections to one worker 300 of them wait there,
/// some 65 ms each, while the other 200 are served every 1.5 ms.
///
/// One worker takes no more ready connections from the kernel at a time than
/// its queue holds: the kernel keeps the others in the order they became
/// ready. 64 at a time always fit, each connection polled twice a turn (once
/// for its requests, once for their replies) and 256 polls or an empty queue
/// between two looks at the sockets.
///
/// Several workers look at the sockets one at a time, and one that took few
/// connections would have the others wait for it. They take as many as
/// there are, and look in the shared queue first, where the longest wait is.
/// Nor do they group their replies ([`crate::server::worker_sleeps`]): a
/// connection that waits to write is one that another worker may take over.
pub fn serve_in_turn(
    runtime: &mut tokio::runtime::Builder,
    workers: usize,
) -> &mut tokio::runtime::Builder {
    if workers == 1 {
        runtime
            .max_io_events_per_tick(64)
            .event_interval(256)
            .on_thread_start(crate::server::works_alone)
            .on_thread_park(crate::server::worker_sleeps)
    } else {
        runtime.global_queue_interval(1)
    }
}

/// How many keys database `db` holds, expired ones not yet removed included:
/// `DBSIZE`. A shard's lock at a time.
pub fn db_len(db: &crate::store::Db) -> usize {
    db.iter().map(|shard| read_lock!(shard).len()).sum()
}

/// The latest deadline a command may give a hash field, in Unix
/// milliseconds: Redis's `HFE_MAX_ABS_TIME_MSEC`, 2^46 - 1 (the year 4199).
pub const MAX_FIELD_DEADLINE_MS: i64 = 0xFFFF_FFFF_FFFF >> 2;

/// The deadline of a hash field given `n`, seconds if `secs` and else
/// milliseconds, after `base_ms` (now, for a time to live; 0 for a Unix
/// time), as Redis's `parseExpireTime` checks it: `None` past
/// [`MAX_FIELD_DEADLINE_MS`]. `n` is not negative.
pub fn field_deadline_ms(n: i64, secs: bool, base_ms: i64) -> Option<i64> {
    let ms = if secs {
        if n > MAX_FIELD_DEADLINE_MS / 1000 {
            return None;
        }
        n * 1000
    } else {
        n
    };
    // Checked: `then_some(ms + base_ms)` added before it compared, and
    // overflowed for a time to live near `i64::MAX` ms.
    ms.checked_add(base_ms)
        .filter(|&at| at <= MAX_FIELD_DEADLINE_MS)
}

/// The deadline of a hash field given a time to live of `n` seconds if
/// `secs` and else milliseconds, from now: the Unix milliseconds it is kept
/// as and sent on as, the same number (#489). `None` past
/// [`MAX_FIELD_DEADLINE_MS`], or for a negative `n`. Checked throughout:
/// `HEXPIRE h 9223372036854775807 FIELDS 1 f` used to panic.
#[inline]
pub fn field_deadline_after(n: i64, secs: bool) -> Option<u64> {
    if n < 0 {
        return None;
    }
    field_deadline_ms(n, secs, now_ms() as i64).map(|at| at as u64)
}

/// Redis's reply to a hash field TTL past [`MAX_FIELD_DEADLINE_MS`].
pub fn invalid_field_expire_time(command: &str) -> Vec<u8> {
    crate::resp::write::resp_error(&format!(
        "ERR invalid expire time in '{}' command",
        command.to_ascii_lowercase()
    ))
}

/// `t` as a key's entry keeps a time to live: whole milliseconds since the
/// Unix epoch, a time before it as the epoch itself.
#[inline]
pub fn unix_ms(t: SystemTime) -> u64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis().min(u64::MAX as u128) as u64,
        Err(_) => 0,
    }
}

/// The time a key's entry keeps, as a `SystemTime`. One past what the
/// platform's clock can hold is taken as the end of year 9999, which every
/// platform's can (Windows' cannot hold `i64::MAX` milliseconds).
#[inline]
pub fn from_unix_ms(ms: u64) -> SystemTime {
    UNIX_EPOCH
        .checked_add(Duration::from_millis(ms))
        .unwrap_or_else(|| UNIX_EPOCH + Duration::from_secs(253_402_300_799))
}

/// Now, as times to live are kept: the script's clock inside a script.
/// The same number as `unix_ms(script_clock::wall_system_time_now())`,
/// without the round trip through a `SystemTime` and two 128-bit divisions.
#[inline]
pub fn now_ms() -> u64 {
    crate::script_clock::wall_ms_now()
}

/// Whether the time to live that ends at `at` has: past it, not at it. A
/// key lives through the millisecond it ends in, as in Redis, so never for
/// less than it was given. Never while this thread is loading a dataset or
/// applying its master's stream (`expiry::held`).
#[inline(always)]
pub fn is_past(at: u64) -> bool {
    now_ms() > at && !crate::expiry::held()
}

pub fn is_expired(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    let shard = store::get_shard(&store[db], key);
    // Usually: nothing in this shard expires, and no lock is needed to know.
    if shard.holds_no_ttl() {
        return false;
    }
    read_lock!(shard).expires(key).is_some_and(is_past)
}

/// When `key`'s time to live ends, if it has one.
pub fn get_expiry(
    store: &Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
) -> Option<SystemTime> {
    let shard = store::get_shard(&store[db], key);
    if shard.holds_no_ttl() {
        return None;
    }
    read_lock!(shard).expires(key).map(from_unix_ms)
}

// parse a command argument as utf8 - used everywhere
pub fn parse_utf8(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

/// Write a value, the key's time to live taken away in the same step.
pub fn store_value(
    store: &Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    value: KiviDBValue,
) {
    let shard = store::get_shard(&store[db], key);
    let replaced = write_lock!(shard).insert_expiring(key, value, None);
    // Freed with the shard unlocked.
    drop(replaced);
}

/// Write a value with the time to live that ends at `expires_at`, or none,
/// in one step.
pub fn store_value_expiring(
    store: &Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    value: KiviDBValue,
    expires_at: Option<SystemTime>,
) {
    let shard = store::get_shard(&store[db], key);
    let replaced = write_lock!(shard).insert_expiring(key, value, expires_at.map(unix_ms));
    drop(replaced);
}

/// Give `key` the time to live that ends at `expires_at`. A key that is not
/// there is given none: a time to live is the key's. Returns whether it was
/// given it. A key found past its time is taken as gone, and is deleted
/// ([`expire_if_past`]).
pub fn set_expiry(
    store: &Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    expires_at: SystemTime,
) -> bool {
    let shard = store::get_shard(&store[db], key);
    let set = write_lock!(shard).set_expires(key, unix_ms(expires_at));
    if !set {
        expire_if_past(store, db, key);
    }
    set
}

/// Take `key`'s time to live away. Returns whether it had one. A key found
/// past its time is taken as gone, and is deleted ([`expire_if_past`]).
pub fn clear_expiry(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    let shard = store::get_shard(&store[db], key);
    if shard.holds_no_ttl() {
        // Nothing to take away, and nothing to lock for that; but the key
        // is still used, if this command's use is being written.
        if store::AccessScope::active() {
            read_lock!(shard).contains_key(key);
        }
        return false;
    }
    let cleared = write_lock!(shard).persist(key);
    if !cleared {
        expire_if_past(store, db, key);
    }
    cleared
}

/// After a write to `key`'s time to live that found the key past its time
/// and left it alone (`PERSIST`, `EXPIRE`, `GETEX`): the key is deleted,
/// and its deletion sent, as a read that finds it so deletes it
/// ([`delete_key_if_expired`]). Left for the sweep, the key was still there
/// on a replica, and the write that had changed nothing on the master was
/// sent, and took the key's time away there (#628). Usually the write found
/// the key so before it ran, and it is gone already
/// (`handler::expire_named_keys_first`); this is for one whose time ran out
/// while it ran.
#[cold]
fn expire_if_past(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) {
    if is_expired(store, db, key) {
        delete_key_if_expired(store, db, key);
    }
}

pub fn delete_key(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    take_key(store, db, key).is_some()
}

/// [`delete_key`] for eviction, handing back the key's entry, for eviction
/// to say about how much memory it took (`store::Taken::footprint`) and
/// then free it, or leave it to a snapshot that still holds it, with the
/// shard unlocked; and what `held` made of the entry while the shard was
/// still held, before any other thread could find the key gone. `key` is
/// taken only if it is still the entry eviction chose (`id`), not kept out
/// of eviction, and under a `volatile-*` policy (`volatile`) still has a
/// time to live (`ShardMap::remove_chosen`). None if it is gone or is not.
pub fn take_chosen_entry<R>(
    store: &Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
    id: usize,
    volatile: bool,
    held: impl FnOnce(&store::Taken) -> R,
) -> Option<(store::Taken, R)> {
    let value_shard = store::get_shard(&store[db], key);
    let mut map = write_lock!(value_shard);
    let taken = map.remove_chosen(key, id, volatile)?;
    let made = held(&taken);
    Some((taken, made))
}

/// [`delete_key`], handing back the value, for `UNLINK` to free: after the
/// shard lock is released, and in the background if it is large.
pub fn take_key(
    store: &Store,
    db: usize,
    key: &(impl AsRef<[u8]> + ?Sized),
) -> Option<KiviDBValue> {
    let value_shard = store::get_shard(&store[db], key);
    let removed = write_lock!(value_shard).remove(key);
    // To be freed: what a snapshot still holds of the key is not to be
    // evicted for (#284).
    removed.map(store::Taken::into_value_to_free)
}

/// [`delete_key`] plus `expired_keys` stat — use only after an `is_expired`
/// check (lazy TTL). A key given a new time meanwhile is left alone.
///
/// On a master something reads the write stream of, the key's `DEL` is
/// propagated, ordered as a write to the key is. A replica deletes nothing:
/// it answers whether the key is past its time, and leaves it for its
/// master's `DEL` (see `expiry`). Unless that master sends none (before
/// 1.1.3): then the replica deletes the key, and tells no one.
#[inline]
pub fn delete_key_if_expired(store: &Store, db: usize, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    // Loading, or applying the master's stream: a key's time does not make
    // it gone. The `DEL` that follows does.
    if crate::expiry::held() {
        return false;
    }
    let shard = store::get_shard(&store[db], key);
    let target = crate::expiry::of(store);
    if target
        .as_ref()
        .is_some_and(crate::expiry::Target::on_replica)
    {
        return read_lock!(shard).expires(key).is_some_and(is_past);
    }
    let told = target.filter(crate::expiry::Target::observed);
    // Its indexes, if its database has one: the key is marked leaving from
    // when it is gone from the store until it is gone from them too (see
    // `vector::mark_leaving`).
    let id = crate::vector::store_id(store);
    let indexes = crate::vector::indexes_of(id, db);
    let ordered = told
        .as_ref()
        .map(|_| crate::expiry::order(db, std::iter::once(key.as_ref())));
    // Unobserved, the key's order all the same: a write that read the key
    // before it was due must not write its old value back after it is gone
    // (#271).
    let unobserved = unobserved_order(told.is_none(), db, std::iter::once(key.as_ref()));
    // `expired` is announced before the shard is let go of: a command that
    // then finds the key gone, and writes it anew, announces its own event
    // after it, as in Redis. Announced once the lock was let go of, the
    // `expired` of a key the sweep took could come after the `incrby` of an
    // INCR that came in between and made the key again.
    let removed = {
        let mut map = write_lock!(shard);
        let removed = map.remove_if_due(key, now_ms());
        if removed.is_some() {
            crate::keyspace_events::notify_expired(store, db, key);
            if indexes.is_some() {
                crate::vector::mark_leaving(id, db, key);
            }
        }
        removed
    };
    let gone = removed.is_some();
    if gone && let Some(told) = &told {
        told.propagate(db, [key.as_ref()]);
    }
    drop(ordered);
    drop(unobserved);
    drop(removed);
    if gone {
        crate::stats::record_expired();
        crate::watch::expired(store, db, key);
        crate::tracking::expired(store, key);
        // Out of its indexes too, when the shard was let go of
        // (`ShardMap::remove`): it used to stay in the graph, and be found
        // by a KNN query, until something else deleted it.
        if indexes.is_some() {
            crate::vector::unmark_leaving(id, db, key);
        }
    }
    gone
}

/// Format a score for RESP output.
/// Redis returns "1" not "1.0", but "1.5" not "1.50000000001".
/// A score that is a whole number of fewer than nine digits, as that
/// number: `3` for `3.0`. Most scores are (a rank, a count, a timestamp in
/// seconds is not, quite), and they are written as their digits and nothing
/// else. Finding that out the long way cost a formatted float and five
/// strings for every score in every reply.
///
/// Not zero: minus zero is a score too, and is written `-0`.
#[inline]
pub fn whole_score(score: f64) -> Option<i64> {
    if score != 0.0 && score.abs() < 1e8 && score.fract() == 0.0 {
        Some(score as i64)
    } else {
        None
    }
}

pub fn format_score(score: f64) -> String {
    if let Some(whole) = whole_score(score) {
        return whole.to_string();
    }
    // Redis writes every whole number up to 2^62 as an integer, all its
    // digits: `100000000` and `10000000000000000`, not `1e+8` and `1e+16`.
    if score != 0.0 && score.abs() <= 4_611_686_018_427_387_904.0 && score.fract() == 0.0 {
        return (score as i64).to_string();
    }
    if score == f64::INFINITY {
        return "inf".to_string();
    }
    if score == f64::NEG_INFINITY {
        return "-inf".to_string();
    }
    if score == 0.0 {
        return if score.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    // The shortest digits that read back as the same double, laid out as
    // Redis lays them out (its `fpconv_dtoa`): plain decimal for ordinary
    // magnitudes, `d.ddde+XX` beyond them — 1.7976931348623157e+308, not
    // three hundred digits.
    let scientific = format!("{:e}", score.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let count = digits.len() as i32;
    // The number is `digits` × 10^k.
    let k = exponent - (count - 1);
    let body = if k >= 0 && exponent.abs() < count + 7 {
        format!("{digits}{}", "0".repeat(k as usize))
    } else if k < 0 && (k > -7 || exponent.abs() < 4) {
        let point = count + k;
        if point <= 0 {
            format!("0.{}{digits}", "0".repeat((-point) as usize))
        } else {
            format!(
                "{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        }
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        if count > 1 {
            format!("{}.{}e{sign}{}", &digits[..1], &digits[1..], exponent.abs())
        } else {
            format!("{digits}e{sign}{}", exponent.abs())
        }
    };
    if score < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

#[cfg(test)]
mod score_format_tests {
    use super::format_score;

    #[test]
    fn scores_are_written_as_redis_writes_them() {
        for (score, text) in [
            (0.0, "0"),
            (1.0, "1"),
            (-1.0, "-1"),
            (1.5, "1.5"),
            (-2.25, "-2.25"),
            (10.0, "10"),
            (100000.0, "100000"),
            (0.1, "0.1"),
            (0.001, "0.001"),
            (3.0e-5, "0.00003"),
            (1.0e-7, "1e-7"),
            (1.0e21, "1e+21"),
            (123456789012345680.0, "123456789012345680"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (-1.7976931348623157e308, "-1.7976931348623157e+308"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            // Whole numbers up to 2^62 are written as integers. What Redis
            // 8.10.2 replies to ZSCORE for each (#472).
            (-0.0, "-0"),
            (100_000_000.0, "100000000"),
            (1e16, "10000000000000000"),
            (1e18, "1000000000000000000"),
            (-1e18, "-1000000000000000000"),
            (4_611_686_018_427_387_904.0, "4611686018427387904"),
            (18_446_744_073_709_551_616.0, "18446744073709552000"),
            (123_456_789.123_456_78, "1.2345678912345678e+8"),
            (1.5e-7, "1.5e-7"),
            (0.000_001, "0.000001"),
            (1e300, "1e+300"),
        ] {
            assert_eq!(format_score(score), text, "{score:e}");
        }
    }
}

/// The arguments the multi-key pops share (`LMPOP`, `ZMPOP` and their
/// blocking forms): `numkeys key [key ...] <first | second> [COUNT count]`,
/// with `numkeys` at `cmd[at]`. Returns how many keys there are, whether the
/// second of `words` was given, and the count.
pub fn parse_mpop(
    cmd: &[&[u8]],
    at: usize,
    words: [&str; 2],
    stream: bool,
) -> Result<(usize, bool, usize), Vec<u8>> {
    use crate::resp::write::resp_error;
    let num_keys =
        cmd.get(at)
            .and_then(|raw| integer_arg(raw, stream))
            .filter(|n| *n > 0)
            .ok_or_else(|| resp_error("ERR numkeys should be greater than 0"))? as usize;
    let which = at + 1 + num_keys;
    let Some(word) = cmd.get(which) else {
        return Err(resp_error("ERR syntax error"));
    };
    let second = if word.eq_ignore_ascii_case(words[0].as_bytes()) {
        false
    } else if word.eq_ignore_ascii_case(words[1].as_bytes()) {
        true
    } else {
        return Err(resp_error("ERR syntax error"));
    };
    let count = match &cmd[which + 1..] {
        [] => 1,
        [option, n] if option.eq_ignore_ascii_case(b"COUNT") => integer_arg(n, stream)
            .filter(|n| *n > 0)
            .ok_or_else(|| resp_error("ERR count should be greater than 0"))?
            as usize,
        _ => return Err(resp_error("ERR syntax error")),
    };
    Ok((num_keys, second, count))
}

// ── Scanning ──────────────────────────────────────────────────────────────────
//
// SCAN, SSCAN, HSCAN and ZSCAN promise one thing: an element that is in the
// collection from the first call of a scan to the last is returned by one of
// them, whatever is added or removed in between.
//
// The cursor used to be a count of elements already returned, into an order
// — the hash map's own, or a sort done afresh on each call — that every
// insertion and removal shifts: delete a few elements behind the cursor and
// the scan steps over as many in front of it. (And the sort made each call
// of SSCAN and HSCAN cost a sort of the whole collection.)
//
// Here every element has a *position*: a hash of it, the same every time. A
// scan goes through the positions in order, and its cursor is the position
// to go on from. Adding and removing elements moves nothing: an element is
// where its hash puts it. One pass over the collection finds the next page.

/// Positions are 48 bits, so that a cursor has room above them for which
/// part of the keyspace it is in.
const SCAN_POSITION_BITS: u32 = 48;

/// Where `element` comes in the order a scan goes through its collection in.
pub fn scan_position(element: &[u8]) -> u64 {
    static HASHER: std::sync::LazyLock<ahash::RandomState> = std::sync::LazyLock::new(|| {
        ahash::RandomState::with_seeds(0x6b69_7669, 0x7363_616e, 0x636f_6e73, 0x6973_7465)
    });
    HASHER.hash_one(element) >> (64 - SCAN_POSITION_BITS)
}

/// `elements` as they come, each one's first cache line at `addr` asked for
/// `SCAN_AHEAD` elements before it is handed out.
///
/// A scan reads every element of a large collection on every page to find
/// its position, and the elements are each in an allocation of their own:
/// one cache miss after another, nearly all of a page's time. Asked for
/// ahead, the misses overlap.
pub fn prefetched<I: Iterator>(
    elements: I,
    addr: impl Fn(&I::Item) -> *const u8,
) -> impl Iterator<Item = I::Item> {
    const SCAN_AHEAD: usize = 16;
    let mut ahead = std::collections::VecDeque::with_capacity(SCAN_AHEAD);
    let mut elements = elements.fuse();
    std::iter::from_fn(move || {
        while ahead.len() < SCAN_AHEAD {
            let Some(element) = elements.next() else {
                break;
            };
            prefetch_line(addr(&element));
            ahead.push_back(element);
        }
        ahead.pop_front()
    })
}

/// Ask for the cache line at `at`. A hint: nothing is read.
#[inline(always)]
pub fn prefetch_line(at: *const u8) {
    #[cfg(all(target_arch = "x86_64", not(miri)))]
    // SAFETY: a prefetch reads nothing and faults on nothing.
    unsafe {
        std::arch::x86_64::_mm_prefetch(at as *const i8, std::arch::x86_64::_MM_HINT_T0)
    };
    #[cfg(all(target_arch = "aarch64", not(miri)))]
    // SAFETY: as above.
    unsafe {
        std::arch::asm!(
            "prfm pldl1keep, [{0}]",
            in(reg) at,
            options(nostack, readonly, preserves_flags)
        )
    };
    #[cfg(any(miri, not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
    let _ = at;
}

/// The next page of a scan of a collection of `len` elements: the elements
/// from `cursor` on, as many as `count` asks for, and the cursor to go on
/// from — zero when that was the last page.
///
/// `count` is a hint, as in Redis. A page holds at least `len / pages`
/// elements whatever it says, so that a scan is over in `pages` calls: each
/// call is a pass over the collection, and `COUNT 10` on a million elements
/// would otherwise be a hundred thousand of them.
pub fn scan_page<T>(
    elements: impl Iterator<Item = (u64, T)>,
    cursor: u64,
    count: usize,
    len: usize,
    pages: usize,
) -> (Vec<T>, u64) {
    let want = count.max(len / pages.max(1)).max(1);
    // Only the lowest `want + 1` positions from `cursor` on decide the page,
    // so only about twice that many elements are kept: when the room fills,
    // it is cut back to the lowest `want + 1` and what lies past them is
    // dropped. Collecting every element ahead of the cursor instead made each
    // call write a vector the size of the collection: once a set's member
    // became the three-way `Member` of the packed sets (#872), three times
    // the bytes of the reference it was, a scan of a 200,000-member set took
    // four and a half times as long.
    let mut room = want.saturating_mul(2).max(64);
    let mut ahead: Vec<(u64, T)> = Vec::with_capacity(room.min(len));
    // Every position past `limit` lies past the page.
    let mut limit = u64::MAX;
    let mut dropped = false;
    for (position, element) in elements {
        if position < cursor {
            continue;
        }
        if position > limit {
            dropped = true;
            continue;
        }
        ahead.push((position, element));
        if ahead.len() >= room {
            // The page ends at or before the `want`-th lowest position seen so
            // far (counting from 0), and takes whatever is at that position
            // only when it takes nothing else: so nothing past it is wanted,
            // now or after any element still to come.
            ahead.select_nth_unstable_by_key(want, |(position, _)| *position);
            limit = ahead[want].0;
            let before = ahead.len();
            ahead.retain(|(position, _)| *position <= limit);
            dropped |= ahead.len() < before;
            // (Many elements at one position, a hash collision, could keep it
            // full: room to go on.)
            room = room.max(ahead.len().saturating_mul(2));
        }
    }
    if ahead.len() <= want && !dropped {
        return (ahead.into_iter().map(|(_, element)| element).collect(), 0);
    }
    // The page ends before the position of the first element left out: so
    // that elements at one position are never split between two pages.
    ahead.select_nth_unstable_by_key(want, |(position, _)| *position);
    let mut boundary = ahead[want].0;
    if ahead[..want]
        .iter()
        .all(|(position, _)| *position == boundary)
    {
        // (Every one of them at a single position: take that position whole.)
        boundary += 1;
    }
    // What was dropped lies past `limit`, so past the page.
    let more = dropped || ahead.iter().any(|(position, _)| *position >= boundary);
    (
        ahead
            .into_iter()
            .filter(|(position, _)| *position < boundary)
            .map(|(_, element)| element)
            .collect(),
        if more { boundary } else { 0 },
    )
}

/// `[MATCH pattern] [COUNT count]` and whatever else a scan command takes.
#[derive(Default)]
pub struct ScanOptions {
    pub pattern: Option<Vec<u8>>,
    pub count: usize,
    /// `SCAN … TYPE type`, in lower case.
    pub of_type: Option<String>,
    /// `HSCAN … NOVALUES`
    pub no_values: bool,
    /// `ZSCAN … NOSCORES`
    pub no_scores: bool,
}

/// The cursor of a scan command, at `cmd[at]`.
///
/// Redis reads the cursor first, then looks the key up (a missing key is an
/// empty scan, a key of another type is `WRONGTYPE`), and only then reads the
/// options: so the `*SCAN` commands that take a key call this, look the key
/// up, and call `scan_options` once the key is a collection of theirs.
pub fn scan_cursor(cmd: &[&[u8]], at: usize) -> Result<u64, Vec<u8>> {
    cmd.get(at)
        .and_then(|raw| cursor_of(raw))
        .ok_or_else(|| crate::resp::write::resp_error("ERR invalid cursor"))
}

/// A cursor as Redis's `string2ull` reads one: an integer in its strict form
/// that is not negative, or else what `strtoull` takes: leading white space,
/// a sign that may be `+` or `-`, digits, and nothing after them. A `-` takes
/// the number the other way round in 64 bits, as `strtoull` does; one past 64
/// bits is no cursor.
fn cursor_of(raw: &[u8]) -> Option<u64> {
    if let Some(n) = crate::commands::login::strict_integer(raw) {
        return u64::try_from(n).ok();
    }
    let mut at = 0;
    while raw
        .get(at)
        .is_some_and(|b| matches!(b, b' ' | b'\t'..=b'\r'))
    {
        at += 1;
    }
    let negative = raw.get(at) == Some(&b'-');
    if matches!(raw.get(at), Some(b'-' | b'+')) {
        at += 1;
    }
    let digits = &raw[at..];
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let magnitude: u64 = std::str::from_utf8(digits).ok()?.parse().ok()?;
    Some(if negative {
        magnitude.wrapping_neg()
    } else {
        magnitude
    })
}

/// A `COUNT` as Redis reads a 64-bit integer: no sign but `-`, no spaces, no
/// leading zeros, no `-0`.
fn count_integer(raw: &[u8]) -> Option<i64> {
    let digits = raw.strip_prefix(b"-").unwrap_or(raw);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if digits[0] == b'0' && (digits.len() > 1 || raw.len() > 1) {
        return None;
    }
    std::str::from_utf8(raw).ok()?.parse().ok()
}

/// `[MATCH pattern] [COUNT count]` and whatever else a scan command takes,
/// from `cmd[from..]`, read in order as Redis does: the first fault is the
/// one reported. `extra` names the options this command takes besides
/// `MATCH` and `COUNT`.
pub fn scan_options(cmd: &[&[u8]], from: usize, extra: &[&str]) -> Result<ScanOptions, Vec<u8>> {
    use crate::resp::write::resp_error;
    let syntax = || resp_error("ERR syntax error");
    let mut options = ScanOptions {
        count: 10,
        ..Default::default()
    };
    let mut i = from;
    while i < cmd.len() {
        let word = String::from_utf8_lossy(cmd[i]).to_ascii_uppercase();
        let value = cmd.get(i + 1);
        match (word.as_str(), value) {
            ("MATCH", Some(pattern)) => {
                options.pattern = Some(pattern.to_vec());
                i += 2;
            }
            ("COUNT", Some(count)) => {
                options.count = match count_integer(count) {
                    Some(n) if n >= 1 => n as usize,
                    Some(_) => return Err(syntax()),
                    None => return Err(resp_error("ERR value is not an integer or out of range")),
                };
                i += 2;
            }
            ("TYPE", Some(of_type)) if extra.contains(&"TYPE") => {
                options.of_type = Some(String::from_utf8_lossy(of_type).to_ascii_lowercase());
                i += 2;
            }
            ("NOVALUES", _) if extra.contains(&"NOVALUES") => {
                options.no_values = true;
                i += 1;
            }
            ("NOVALUES", _) => {
                return Err(resp_error("ERR NOVALUES option can only be used in HSCAN"));
            }
            ("NOSCORES", _) if extra.contains(&"NOSCORES") => {
                options.no_scores = true;
                i += 1;
            }
            _ => return Err(syntax()),
        }
    }
    Ok(options)
}

/// The cursor and the options of a scan command, from `cmd[at..]`.
pub fn scan_arguments(
    cmd: &[&[u8]],
    at: usize,
    extra: &[&str],
) -> Result<(u64, ScanOptions), Vec<u8>> {
    let cursor = scan_cursor(cmd, at)?;
    Ok((cursor, scan_options(cmd, at + 1, extra)?))
}

#[cfg(test)]
mod scan_tests {
    use super::{scan_page, scan_position};

    /// A whole scan of `set`, with `change` run on it after each page.
    fn scan(
        set: &mut std::collections::BTreeSet<u32>,
        count: usize,
        mut change: impl FnMut(&mut std::collections::BTreeSet<u32>, usize),
    ) -> Vec<u32> {
        let mut seen = Vec::new();
        let mut cursor = 0;
        let mut calls = 0;
        loop {
            let (page, next) = scan_page(
                set.iter().map(|n| (scan_position(&n.to_le_bytes()), *n)),
                cursor,
                count,
                set.len(),
                1024,
            );
            seen.extend(page);
            calls += 1;
            change(set, calls);
            if next == 0 {
                return seen;
            }
            assert!(next > cursor, "a scan goes forward");
            cursor = next;
        }
    }

    #[test]
    fn everything_is_returned_once_when_nothing_changes() {
        let mut set: std::collections::BTreeSet<u32> = (0..5000).collect();
        let mut seen = scan(&mut set, 10, |_, _| {});
        assert_eq!(seen.len(), 5000);
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 5000);
    }

    #[test]
    fn what_stays_is_returned_whatever_else_comes_and_goes() {
        // 0..100 stay; the rest are removed part of the way through, and
        // others added: the collection shrinks and grows under the scan.
        let mut set: std::collections::BTreeSet<u32> = (0..1100).collect();
        let seen = scan(&mut set, 10, |set, calls| {
            if calls == 3 {
                set.retain(|n| *n < 100);
            }
            if calls == 5 {
                set.extend(5000..7000);
            }
            if calls == 9 {
                set.retain(|n| *n < 100 || *n % 2 == 0);
            }
        });
        for n in 0..100 {
            assert!(
                seen.contains(&n),
                "{n} was there throughout and was not returned"
            );
        }
    }

    /// The page as it was found before the room was bounded: every element
    /// from `cursor` on collected, then the `want`-th lowest position chosen.
    fn page_by_collecting_all(
        elements: &[(u64, u32)],
        cursor: u64,
        want: usize,
    ) -> (Vec<u32>, u64) {
        let mut ahead: Vec<(u64, u32)> = elements
            .iter()
            .copied()
            .filter(|(p, _)| *p >= cursor)
            .collect();
        if ahead.len() <= want {
            let mut all: Vec<u32> = ahead.into_iter().map(|(_, e)| e).collect();
            all.sort_unstable();
            return (all, 0);
        }
        ahead.sort_unstable();
        let mut boundary = ahead[want].0;
        if ahead[..want].iter().all(|(p, _)| *p == boundary) {
            boundary += 1;
        }
        let more = ahead.iter().any(|(p, _)| *p >= boundary);
        let mut page: Vec<u32> = ahead
            .into_iter()
            .filter(|(p, _)| *p < boundary)
            .map(|(_, e)| e)
            .collect();
        page.sort_unstable();
        (page, if more { boundary } else { 0 })
    }

    #[test]
    fn a_bounded_room_finds_the_same_pages() {
        // Positions drawn from a small range, so that many elements share
        // one (collisions), and from the full range; pages small and large
        // against the room's floor of 64.
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for (n, spread) in [
            (0usize, 1u64 << 48),
            (1, 1 << 48),
            (500, 7),
            (500, 40),
            (3000, 1 << 48),
            (5000, 300),
            (20_000, 1 << 48),
        ] {
            let elements: Vec<(u64, u32)> = (0..n as u32).map(|e| (next() % spread, e)).collect();
            for count in [1usize, 10, 31, 64, 100, 1000, 100_000] {
                let mut cursor = 0;
                loop {
                    let (mut page, more) =
                        scan_page(elements.iter().copied(), cursor, count, n, 1024);
                    page.sort_unstable();
                    let want = count.max(n / 1024).max(1);
                    let expected = page_by_collecting_all(&elements, cursor, want);
                    assert_eq!(
                        (page, more),
                        expected,
                        "n {n} spread {spread} count {count} cursor {cursor}"
                    );
                    if more == 0 {
                        break;
                    }
                    cursor = more;
                }
            }
        }
    }

    #[test]
    fn a_page_is_not_smaller_than_a_scan_in_a_thousand_calls_needs() {
        let set: Vec<u32> = (0..100_000).collect();
        let (page, next) = scan_page(
            set.iter().map(|n| (scan_position(&n.to_le_bytes()), *n)),
            0,
            10,
            set.len(),
            1024,
        );
        assert!(page.len() >= 97 && next != 0);
        // A small collection comes in one page.
        let (page, next) = scan_page([(5u64, 'a'), (9, 'b')].into_iter(), 0, 10, 2, 1024);
        assert_eq!((page, next), (vec!['a', 'b'], 0));
    }
}

#[cfg(test)]
mod whole_score_tests {
    use super::{format_score, whole_score};

    #[test]
    fn a_whole_score_is_written_as_its_digits_and_the_rest_as_before() {
        for (score, text) in [
            (3.0, "3"),
            (-12.0, "-12"),
            (1.0, "1"),
            (99_999_999.0, "99999999"),
            (-99_999_999.0, "-99999999"),
            // Past eight digits it is the long way round, to the same digits.
            (100_000_000.0, "100000000"),
            (10_000_000.0, "10000000"),
            (123_456_789.0, "123456789"),
            (0.0, "0"),
            (-0.0, "-0"),
            (1.5, "1.5"),
            (-0.25, "-0.25"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
        ] {
            assert_eq!(format_score(score), text, "{score:?}");
        }
        assert_eq!(whole_score(42.0), Some(42));
        assert_eq!(whole_score(0.0), None);
        assert_eq!(whole_score(-0.0), None);
        assert_eq!(whole_score(0.5), None);
        assert_eq!(whole_score(1e8), None);
        assert_eq!(whole_score(f64::NAN), None);
        assert_eq!(whole_score(f64::INFINITY), None);
    }
}

#[cfg(test)]
mod active_expiry_tests {
    use super::*;
    use crate::shared_bytes::SharedBytes;

    fn put(store: &Store, key: &(impl AsRef<[u8]> + ?Sized), at: SystemTime) {
        store_value(
            store,
            0,
            key,
            KiviDBValue::String(SharedBytes::from(&b"v"[..])),
        );
        set_expiry(store, 0, key, at);
    }

    fn keys(store: &Store) -> usize {
        store[0].iter().map(|s| s.read().len()).sum()
    }

    fn times(store: &Store) -> usize {
        store[0].iter().map(|s| s.read().ttl_len()).sum()
    }

    /// A time to live set on, or taken from, a key past its time that the
    /// sweep has not taken out yet: the key is gone, so neither is done,
    /// and it is deleted then and there (#628). It was left in place, and
    /// `EXPIRE` answered 1 for a time it had not set.
    #[test]
    fn a_time_to_live_set_or_taken_away_finds_a_key_past_its_time_gone() {
        let store = store::new_store(1);
        let past = SystemTime::now() - Duration::from_secs(5);
        let later = SystemTime::now() + Duration::from_secs(3600);
        put(&store, "persisted", past);
        put(&store, "expired", past);
        put(&store, "live", later);
        assert_eq!(keys(&store), 3);
        assert!(!clear_expiry(&store, 0, "persisted"));
        assert!(!set_expiry(&store, 0, "expired", later));
        assert_eq!(keys(&store), 1, "both deleted");
        assert_eq!(times(&store), 1);
        // A live key is given its time, or has it taken away, as before.
        assert!(set_expiry(
            &store,
            0,
            "live",
            later + Duration::from_secs(1)
        ));
        assert!(clear_expiry(&store, 0, "live"));
        assert_eq!((keys(&store), times(&store)), (1, 0));
        // A key that is not there: nothing, and nothing deleted.
        assert!(!set_expiry(&store, 0, "missing", later));
        assert!(!clear_expiry(&store, 0, "missing"));
        assert_eq!(keys(&store), 1);
    }

    /// Times as entries keep them come back as they went in, and one past
    /// what the clock can hold does not panic (it did on Windows).
    #[test]
    fn unix_milliseconds_go_both_ways() {
        let t = UNIX_EPOCH + Duration::from_millis(1_700_000_000_123);
        assert_eq!(from_unix_ms(unix_ms(t)), t);
        assert_eq!(unix_ms(UNIX_EPOCH - Duration::from_secs(1)), 0);
        assert!(from_unix_ms(u64::MAX) > t);
    }

    /// Every key past its time goes, in as few cycles as the budget allows;
    /// a key with time left, or none, stays.
    #[test]
    fn a_cycle_removes_every_expired_key_and_no_other() {
        let store = store::new_store(1);
        let index: IndexStore = Default::default();
        let past = SystemTime::now() - Duration::from_secs(5);
        let future = SystemTime::now() + Duration::from_secs(3600);
        for i in 0..20_000 {
            put(&store, &format!("gone:{i}"), past);
            put(&store, &format!("kept:{i}"), future);
        }
        store_value(
            &store,
            0,
            "forever",
            KiviDBValue::String(SharedBytes::from(&b"v"[..])),
        );
        assert_eq!(times(&store), 40_000);
        let before = crate::stats::EXPIRED_KEYS_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);

        let mut cursor = ExpireCursor::default();
        let mut cycles = 0;
        while keys(&store) > 20_001 {
            active_expire_cycle(&store, &index, &mut cursor, None);
            cycles += 1;
            assert!(cycles < 1000, "the cycle never caught up");
        }
        assert_eq!(keys(&store), 20_001);
        assert_eq!(times(&store), 20_000);
        assert!(
            store[0]
                .iter()
                .all(|s| s.read().keys().all(|k| !k.starts_with(b"gone:")))
        );
        let after = crate::stats::EXPIRED_KEYS_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
        assert!(after - before >= 20_000);
    }

    /// Keys that are not text expire as any other: the cycle stopped on the
    /// first one, with the key taken from the store and nothing said of it,
    /// when it made a `&str` of each (#437).
    #[test]
    fn keys_that_are_not_text_expire() {
        let store = store::new_store(1);
        let index: IndexStore = Default::default();
        let past = SystemTime::now() - Duration::from_secs(5);
        let names: [&[u8]; 3] = [b"\xff\x00k", b"\xfe", b"text"];
        for key in names {
            put(&store, key, past);
        }
        let now = now_ms();
        for key in names {
            let shard = store::shard_index(store[0].len(), key);
            expire_batch(&store, &index, 0, shard, &[Key::new(key)], now, None);
        }
        assert_eq!(keys(&store), 0);
        assert_eq!(times(&store), 0);
    }

    /// A key whose time was put back after the cycle found it due is kept,
    /// and so is one given a new value without a time.
    #[test]
    fn a_key_given_a_new_time_is_kept() {
        // Not stopped by a load another test runs (`expiry::LOADING`).
        let _u = crate::expiry::Undisturbed::here();
        let store = store::new_store(1);
        let index: IndexStore = Default::default();
        let past = SystemTime::now() - Duration::from_secs(5);
        put(&store, "k", past);
        put(&store, "j", past);
        let now = now_ms();
        let due = |key: &str| {
            let shard = store::shard_index(store[0].len(), key);
            assert!(
                read_lock!(store[0][shard])
                    .due(now, 10)
                    .0
                    .iter()
                    .any(|k| k == key)
            );
            shard
        };
        let shard = due("k");
        // A key past its time takes a new one only with a new value.
        put(&store, "k", SystemTime::now() + Duration::from_secs(60));
        expire_batch(&store, &index, 0, shard, &[Key::from("k")], now, None);
        let shard = due("j");
        store_value(
            &store,
            0,
            "j",
            KiviDBValue::String(SharedBytes::from(&b"w"[..])),
        );
        expire_batch(&store, &index, 0, shard, &[Key::from("j")], now, None);
        assert_eq!(keys(&store), 2);
        assert_eq!(times(&store), 1);
    }

    /// Behind only when more than a tenth of what was seen was due: the few
    /// keys that come due between passes under steady TTL traffic do not
    /// keep the thread from resting.
    #[test]
    fn behind_takes_more_than_a_tenth_due() {
        assert!(!stale(1_800_000, 9_000));
        assert!(!stale(1_000, 100));
        assert!(stale(1_000, 101));
        assert!(stale(40_000, 20_000));
        assert!(!stale(0, 0));
    }

    /// A cycle that goes round every shard within its time is not behind,
    /// whatever it removed, and keeps what is live.
    #[test]
    fn a_full_round_is_not_behind() {
        // Not stopped by a load another test runs (`expiry::LOADING`).
        let _u = crate::expiry::Undisturbed::here();
        let store = store::new_store(1);
        let index: IndexStore = Default::default();
        let past = SystemTime::now() - Duration::from_secs(5);
        let future = SystemTime::now() + Duration::from_secs(3600);
        for i in 0..2_000 {
            put(&store, &format!("kept:{i}"), future);
        }
        put(&store, "gone", past);
        let mut cursor = ExpireCursor::default();
        assert!(!active_expire_cycle(&store, &index, &mut cursor, None));
        assert_eq!(keys(&store), 2_000);
    }

    /// A shard with three batches' worth due: a pass takes one batch and
    /// stops there, so it copies no more keys than it deletes (it used to copy
    /// every due key of the shard, then run out of time after one batch).
    #[test]
    fn a_pass_takes_one_batch_and_stops() {
        // Not stopped by a load another test runs (`expiry::LOADING`).
        let _u = crate::expiry::Undisturbed::here();
        let store = store::new_store(1);
        let index: IndexStore = Default::default();
        let past = SystemTime::now() - Duration::from_secs(5);
        let shards = store[0].len();
        // Long keys, as UUIDs are: past a key's inline length.
        let mut n = 0;
        let mut i = 0;
        while n < 3 * ACTIVE_EXPIRE_BATCH {
            let key = format!("gone:{i:0>40}");
            i += 1;
            if store::shard_index(shards, &key) == 0 {
                put(&store, &key, past);
                n += 1;
            }
        }
        let (looked, due) = expire_pass(&store, &index, 0, 0, now_ms(), None);
        assert_eq!(due, ACTIVE_EXPIRE_BATCH);
        assert_eq!(
            looked, ACTIVE_EXPIRE_BATCH,
            "it went past the batch's last key"
        );
        assert_eq!(keys(&store), n - ACTIVE_EXPIRE_BATCH);

        let mut cursor = ExpireCursor::default();
        let mut cycles = 0;
        while keys(&store) > 0 {
            active_expire_cycle(&store, &index, &mut cursor, None);
            cycles += 1;
            assert!(cycles < 1000, "never emptied");
        }
    }

    /// Two parts between them go through every shard, each only its own.
    #[test]
    fn parts_share_the_shards() {
        // Not stopped by a load another test runs (`expiry::LOADING`).
        let _u = crate::expiry::Undisturbed::here();
        let store = store::new_store(1);
        let index: IndexStore = Default::default();
        let past = SystemTime::now() - Duration::from_secs(5);
        for i in 0..5_000 {
            put(&store, &format!("gone:{i}"), past);
        }
        let mut even = ExpireCursor::part(0, 2);
        while active_expire_cycle(&store, &index, &mut even, None) {}
        let shards = store[0].len();
        for (s, cell) in store[0].iter().enumerate() {
            let left = cell.read().ttl_len();
            if s % 2 == 0 {
                assert_eq!(left, 0, "shard {s} is part 0's");
            }
        }
        let odd_left: usize = (1..shards)
            .step_by(2)
            .map(|s| store[0][s].read().ttl_len())
            .sum();
        assert!(odd_left > 0, "part 0 went through part 1's shards");
        let mut odd = ExpireCursor::part(1, 2);
        while active_expire_cycle(&store, &index, &mut odd, None) {}
        assert_eq!(times(&store), 0);
        assert_eq!(keys(&store), 0);
    }
}
