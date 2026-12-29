// src/stats.rs
//
// The counters of INFO stats. Those counted on every command (commands,
// keyspace hits and misses, reads and writes) are kept per thread, where the
// thread that counts writes and no other thread does, and added up when INFO
// reads them (see `PerThread`): no cache line is shared between threads on
// the hot path.
use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use parking_lot::Mutex;

/// A count kept where each thread counts, and added up when it is read.
///
/// No other thread writes a thread's counter, so counting costs a load and a
/// store, with no shared cache line. These used to be kept in a thread-local
/// batch and added to a shared total every 128th time: a server that had run
/// a few commands reported none (#136).
pub struct PerThread {
    threads: parking_lot::Mutex<Vec<std::sync::Arc<Slot>>>,
    /// The total at the last `CONFIG RESETSTAT`.
    base: AtomicU64,
}

/// One thread's count, alone on its cache line: two threads' counts side by
/// side would have their writes contend as one shared counter's do.
#[repr(align(64))]
#[derive(Default)]
pub struct Slot(AtomicU64);

impl Slot {
    #[cfg(all(feature = "lua", target_os = "linux"))]
    pub fn count(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

impl PerThread {
    pub const fn new() -> Self {
        PerThread {
            threads: parking_lot::const_mutex(Vec::new()),
            base: AtomicU64::new(0),
        }
    }

    /// A counter for the calling thread. It stays counted after the thread
    /// ends.
    fn register(&self) -> std::sync::Arc<Slot> {
        let mine = std::sync::Arc::new(Slot::default());
        self.threads.lock().push(std::sync::Arc::clone(&mine));
        mine
    }

    fn sum(&self) -> u64 {
        self.threads
            .lock()
            .iter()
            .map(|counter| counter.0.load(Ordering::Relaxed))
            .sum()
    }

    /// The count since the server started, or since `CONFIG RESETSTAT`.
    pub fn total(&self) -> u64 {
        self.sum().saturating_sub(self.base.load(Ordering::Relaxed))
    }

    /// `CONFIG RESETSTAT`: count from 0 again.
    pub fn reset(&self) {
        self.base.store(self.sum(), Ordering::Relaxed);
    }
}

impl Default for PerThread {
    fn default() -> Self {
        Self::new()
    }
}

pub static TOTAL_COMMANDS_PROCESSED: PerThread = PerThread::new();
pub static TOTAL_CONNECTIONS_RECEIVED: AtomicU64 = AtomicU64::new(0);
pub static KEYSPACE_HITS: PerThread = PerThread::new();
pub static KEYSPACE_MISSES: PerThread = PerThread::new();
/// Reads from client connections — `total_reads_processed`.
pub static TOTAL_READS_PROCESSED: PerThread = PerThread::new();
/// Writes to client connections — `total_writes_processed`.
pub static TOTAL_WRITES_PROCESSED: PerThread = PerThread::new();
pub static EXPIRED_KEYS: AtomicU64 = AtomicU64::new(0);
/// Hash fields removed because their TTL ran out — `expired_subkeys`.
pub static EXPIRED_SUBKEYS: AtomicU64 = AtomicU64::new(0);
/// Of `expired_keys`, those the background cycle took (Redis 8.10's
/// `expired_keys_active`), not a read that found them past their time.
pub static EXPIRED_KEYS_ACTIVE: AtomicU64 = AtomicU64::new(0);
/// Scripts sent only with `EVAL` that the script cache let go to stay
/// within its limit — `evicted_scripts` (#155).
pub static EVICTED_SCRIPTS: AtomicU64 = AtomicU64::new(0);
/// Keys deleted to get under `maxmemory` — `evicted_keys`.
pub static EVICTED_KEYS: AtomicU64 = AtomicU64::new(0);
/// Writes refused with OOM while more was on its way to the AOF and the
/// replication hub than its cap (`eviction::refused`) —
/// `oom_refused_queues_behind`. Also in `errorstat_OOM`.
pub static OOM_REFUSED_QUEUES_BEHIND: AtomicU64 = AtomicU64::new(0);
pub static TOTAL_NET_INPUT_BYTES: AtomicU64 = AtomicU64::new(0);
pub static TOTAL_NET_OUTPUT_BYTES: AtomicU64 = AtomicU64::new(0);
pub static TOTAL_ERROR_REPLIES: AtomicU64 = AtomicU64::new(0);
pub static REJECTED_CONNECTIONS: AtomicU64 = AtomicU64::new(0);
/// Debug builds only, for tests: batches of replies the io_uring loop's
/// first send (`server_uring::send_now`) took only part of, and none of
/// (`WouldBlock`), before it went on to read while it wrote the rest.
/// `INFO stats` shows them as `debug_sends_short` and `debug_sends_none`.
#[cfg(debug_assertions)]
pub static DEBUG_SENDS_SHORT: AtomicU64 = AtomicU64::new(0);
#[cfg(debug_assertions)]
pub static DEBUG_SENDS_NONE: AtomicU64 = AtomicU64::new(0);
/// Clients closed for `client-output-buffer-limit`: `INFO`'s
/// `client_output_buffer_limit_disconnections`.
pub static OUTPUT_BUFFER_LIMIT_DISCONNECTIONS: AtomicU64 = AtomicU64::new(0);
/// Published messages discarded in `pubsub-backpressure drop` mode: `INFO`'s
/// `pubsub_dropped_messages`.
pub static PUBSUB_DROPPED_MESSAGES: AtomicU64 = AtomicU64::new(0);
/// Clients closed for holding more unread request bytes than
/// `client-query-buffer-limit` allows: `INFO`'s
/// `client_query_buffer_limit_disconnections`.
pub static QUERY_BUFFER_LIMIT_DISCONNECTIONS: AtomicU64 = AtomicU64::new(0);
/// Refusals counted for `INFO`'s `acl_access_denied_auth`, `_cmd`, `_key`
/// and `_channel`: bumped only where a refusal is logged (`AclLog::record`).
pub static ACL_DENIED_AUTH: AtomicU64 = AtomicU64::new(0);
pub static ACL_DENIED_CMD: AtomicU64 = AtomicU64::new(0);
pub static ACL_DENIED_KEY: AtomicU64 = AtomicU64::new(0);
pub static ACL_DENIED_CHANNEL: AtomicU64 = AtomicU64::new(0);
/// Bytes received from the master over the replication link (a full-sync
/// payload and the stream after it), and bytes sent to replicas over their
/// links (the same): `INFO`'s `total_net_repl_input_bytes` and
/// `total_net_repl_output_bytes`.
pub static TOTAL_NET_REPL_INPUT_BYTES: AtomicU64 = AtomicU64::new(0);
pub static TOTAL_NET_REPL_OUTPUT_BYTES: AtomicU64 = AtomicU64::new(0);
/// What the active-expire threads have done, written once a cycle (never by
/// a command): microseconds spent in cycles, cycles that ran out of time,
/// and the moving average of the share of sampled keys found past their
/// time, as the bits of an `f64` percentage. `INFO`'s
/// `expire_cycle_cpu_milliseconds`, `expired_time_cap_reached_count` and
/// `expired_stale_perc`.
pub static EXPIRE_CYCLE_MICROS: AtomicU64 = AtomicU64::new(0);
pub static EXPIRE_TIME_CAP_REACHED: AtomicU64 = AtomicU64::new(0);
static EXPIRED_STALE_PERC_BITS: AtomicU64 = AtomicU64::new(0);

/// Fold one cycle's sample (`seen` keys looked at, `due` of them past their
/// time) into the moving average, weighing the new cycle 5% as Redis does.
pub fn note_expire_cycle(micros: u64, capped: bool, seen: usize, due: usize) {
    EXPIRE_CYCLE_MICROS.fetch_add(micros, Ordering::Relaxed);
    if capped {
        EXPIRE_TIME_CAP_REACHED.fetch_add(1, Ordering::Relaxed);
    }
    if seen > 0 {
        let now = due as f64 * 100.0 / seen as f64;
        let before = f64::from_bits(EXPIRED_STALE_PERC_BITS.load(Ordering::Relaxed));
        let after = now * 0.05 + before * 0.95;
        EXPIRED_STALE_PERC_BITS.store(after.to_bits(), Ordering::Relaxed);
    }
}

/// The moving average of the percentage of sampled keys past their time.
pub fn expired_stale_perc() -> f64 {
    f64::from_bits(EXPIRED_STALE_PERC_BITS.load(Ordering::Relaxed))
}

/// Clear what [`note_expire_cycle`] kept (`CONFIG RESETSTAT`).
pub fn reset_expire_cycle_stats() {
    EXPIRE_CYCLE_MICROS.store(0, Ordering::Relaxed);
    EXPIRE_TIME_CAP_REACHED.store(0, Ordering::Relaxed);
    EXPIRED_STALE_PERC_BITS.store(0, Ordering::Relaxed);
}

/// When the `BGSAVE` running now began, in milliseconds on the Unix clock;
/// 0 when none is: `rdb_current_bgsave_time_sec`.
pub static BGSAVE_STARTED_MS: AtomicU64 = AtomicU64::new(0);
/// Changes to the dataset since it was last saved, a counter to each thread
/// that has made one. See [`record_rdb_change`].
static RDB_CHANGES: parking_lot::Mutex<Vec<std::sync::Arc<AtomicU64>>> =
    parking_lot::Mutex::new(Vec::new());
/// Saves of the dataset completed since the server started — `rdb_saves` in
/// `INFO persistence`. `LASTSAVE` counts in seconds, so two saves within one
/// second look like one; this does not.
pub static RDB_SAVES: AtomicU64 = AtomicU64::new(0);
/// When the dataset was last written to disk whole, in Unix seconds:
/// `LASTSAVE` and `rdb_last_save_time` (#149). A `SAVE` or `BGSAVE`, the
/// save at shutdown, a replica's after a full sync, and a checkpoint of the
/// AOF (`BGREWRITEAOF`, an automatic rewrite, `CONFIG SET appendonly yes`),
/// which writes `dump.kdb` too. Until the first, the server's start, as in
/// Redis.
static LAST_SAVE: AtomicI64 = AtomicI64::new(0);

/// How long the last `BGSAVE` took, in seconds; -1 before the first —
/// `rdb_last_bgsave_time_sec`.
pub static LAST_BGSAVE_SECS: AtomicI64 = AtomicI64::new(-1);

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// The dataset has been written to disk whole, or the server has started.
pub fn record_save() {
    LAST_SAVE.store(unix_now(), Ordering::Relaxed);
}

/// See [`LAST_SAVE`].
pub fn last_save() -> i64 {
    LAST_SAVE.load(Ordering::Relaxed)
}

/// A `BGSAVE` is running.
pub static BGSAVE_IN_PROGRESS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Whether the last `BGSAVE` to finish succeeded.
pub static LAST_BGSAVE_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static BLOCKED_CLIENTS: AtomicI64 = AtomicI64::new(0);

/// INFO `errorstat_<prefix>` counters — keyed by first Redis error token (`ERR`, `OOM`, …).
pub static ERROR_REPLY_BY_CATEGORY: LazyLock<Mutex<BTreeMap<String, u64>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

#[inline]
pub fn error_category_from_message(msg: &str) -> String {
    let t = msg.trim();
    if t.is_empty() {
        return "ERR".into();
    }
    let first = t.split_whitespace().next().unwrap();
    if first.eq_ignore_ascii_case("ERR") {
        return "ERR".into();
    }
    first.to_string()
}

/// One client error reply: bumps [`TOTAL_ERROR_REPLIES`] and per-category INFO stats.
#[inline]
pub fn record_error_reply_stats(msg: &str) {
    // Direct atomic increment so `CONFIG RESETSTAT` does not fight thread-local error batches.
    TOTAL_ERROR_REPLIES.fetch_add(1, Ordering::Relaxed);
    let cat = error_category_from_message(msg);
    if crate::store::promote::on() {
        ERRORS_HERE.with_borrow_mut(|here| {
            // More than any command makes: a thread that never clears them.
            if here.len() < 1024 {
                here.push(cat.clone());
            }
        });
    }
    let mut g = ERROR_REPLY_BY_CATEGORY.lock();
    *g.entry(cat).or_insert(0) += 1;
}

thread_local! {
    /// The errors this thread has counted since [`errors_from_here`], when
    /// values may be on disk: a command that is dropped and run again made
    /// none (`store::promote`).
    static ERRORS_HERE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Remember the errors counted from here on, for [`take_back_errors`].
pub fn errors_from_here() {
    ERRORS_HERE.with_borrow_mut(Vec::clear);
}

/// The errors counted since [`errors_from_here`] were in answers that are
/// not sent.
pub fn take_back_errors() {
    let mut g = ERROR_REPLY_BY_CATEGORY.lock();
    for cat in ERRORS_HERE.take() {
        // Not there after a `CONFIG RESETSTAT` meanwhile.
        if let Some(n) = g.get_mut(&cat) {
            *n -= 1;
            if *n == 0 {
                g.remove(&cat);
            }
            // Never below nought: the total is reset before the categories.
            let mut total = TOTAL_ERROR_REPLIES.load(Ordering::Relaxed);
            while total > 0 {
                match TOTAL_ERROR_REPLIES.compare_exchange_weak(
                    total,
                    total - 1,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => break,
                    Err(now) => total = now,
                }
            }
        }
    }
}

#[inline]
pub fn reset_error_reply_stats() {
    ERROR_REPLY_BY_CATEGORY.lock().clear();
}

pub fn format_info_errorstats() -> String {
    let g = ERROR_REPLY_BY_CATEGORY.lock();
    let mut out = String::from("# Errorstats\r\n");
    for (k, n) in g.iter() {
        out.push_str(&format!("errorstat_{k}:count={n}\r\n"));
    }
    out.push_str("\r\n");
    out
}

thread_local! {
    static TL_COMMANDS: std::sync::Arc<Slot> = TOTAL_COMMANDS_PROCESSED.register();
    static TL_HITS: std::sync::Arc<Slot> = KEYSPACE_HITS.register();
    static TL_MISSES: std::sync::Arc<Slot> = KEYSPACE_MISSES.register();
    static TL_READS: std::sync::Arc<Slot> = TOTAL_READS_PROCESSED.register();
    static TL_WRITES: std::sync::Arc<Slot> = TOTAL_WRITES_PROCESSED.register();
    static TL_RDB_CHANGES: std::sync::Arc<AtomicU64> = {
        let mine = std::sync::Arc::new(AtomicU64::new(0));
        RDB_CHANGES.lock().push(std::sync::Arc::clone(&mine));
        mine
    };
}

macro_rules! tl_bump {
    ($tl:ident) => {{
        $tl.with(|mine| {
            mine.0
                .store(mine.0.load(Ordering::Relaxed) + 1, Ordering::Relaxed)
        });
    }};
}

/// How scripts were run (`lua-parallel-scripts`, #871): beside other
/// commands under their tags' locks, or alone, and why; and, of those, how
/// many were handed to the script-runner thread or offloaded to the blocking
/// pool. Counted where that is decided, and nowhere else: a command that is
/// not a script counts nothing, and a build without Lua has none of this.
/// `INFO stats`, from 0 again at `CONFIG RESETSTAT`.
#[cfg(feature = "lua")]
pub mod scripts {
    use super::{PerThread, Slot};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Why a script ran alone: the first that applies, in this order.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Alone {
        /// `lua-parallel-scripts no`.
        ParallelOff = 0,
        /// Inside `MULTI`/`EXEC` (or another script): that holds the gate
        /// alone already.
        InTransaction,
        /// A function (`FCALL`, `FCALL_RO`): functions always do.
        Function,
        /// No `KEYS`.
        NoKeys,
        /// A key of its `KEYS` has no hash tag.
        NoTag,
        /// Its `KEYS` all carry a tag, and it has not (or not yet) been seen
        /// to be quick.
        NotQuick,
    }

    const REASONS: usize = 6;
    /// The `INFO` field of each [`Alone`], in its order.
    const NAMES: [&str; REASONS] = [
        "scripts_run_alone_parallel_off",
        "scripts_run_alone_in_transaction",
        "scripts_run_alone_function",
        "scripts_run_alone_no_keys",
        "scripts_run_alone_no_tag",
        "scripts_run_alone_not_quick",
    ];

    /// Per thread: these run on every worker at once.
    static BESIDE_OTHERS: PerThread = PerThread::new();
    /// One at a time, by what they are: a shared count costs them nothing.
    static ALONE: [AtomicU64; REASONS] = [const { AtomicU64::new(0) }; REASONS];
    static HANDED_TO_RUNNER: AtomicU64 = AtomicU64::new(0);
    static OFFLOADED_TO_POOL: AtomicU64 = AtomicU64::new(0);
    static CONNECTIONS_MOVED: AtomicU64 = AtomicU64::new(0);
    /// Per thread, as `BESIDE_OTHERS`: scripts of many keys are run so.
    static BY_TURN_HOLDER: PerThread = PerThread::new();

    thread_local! {
        static TL_BESIDE: std::sync::Arc<Slot> = BESIDE_OTHERS.register();
        static TL_BY_HOLDER: std::sync::Arc<Slot> = BY_TURN_HOLDER.register();
    }

    /// A script runs beside others, under its tags' locks.
    #[inline]
    pub fn ran_beside_others() {
        TL_BESIDE.with(|mine| {
            mine.0
                .store(mine.0.load(Ordering::Relaxed) + 1, Ordering::Relaxed)
        });
    }

    /// A script runs alone, for `why`.
    pub fn ran_alone(why: Alone) {
        ALONE[why as usize].fetch_add(1, Ordering::Relaxed);
    }

    /// A quick script is queued for the thread running another script when
    /// it came, or for the script-runner thread (`lua_vm_blocking`).
    pub fn handed_to_runner() {
        HANDED_TO_RUNNER.fetch_add(1, Ordering::Relaxed);
    }

    /// A script queued for the turn of its tag or key was run by the script
    /// that held the turn (`lua_vm_blocking::run_queued_for_turn`).
    #[inline]
    pub fn run_for_another() {
        TL_BY_HOLDER.with(|mine| {
            mine.0
                .store(mine.0.load(Ordering::Relaxed) + 1, Ordering::Relaxed)
        });
    }

    /// A script is run on the blocking pool: it has not been seen to be quick.
    pub fn offloaded_to_pool() {
        OFFLOADED_TO_POOL.fetch_add(1, Ordering::Relaxed);
    }

    /// A connection goes to another io_uring worker, for the scripts it
    /// runs (`script_home`).
    #[cfg(target_os = "linux")]
    pub fn connection_moved() {
        CONNECTIONS_MOVED.fetch_add(1, Ordering::Relaxed);
    }

    /// `CONFIG RESETSTAT`.
    pub fn reset() {
        BESIDE_OTHERS.reset();
        BY_TURN_HOLDER.reset();
        for count in &ALONE {
            count.store(0, Ordering::Relaxed);
        }
        HANDED_TO_RUNNER.store(0, Ordering::Relaxed);
        OFFLOADED_TO_POOL.store(0, Ordering::Relaxed);
        CONNECTIONS_MOVED.store(0, Ordering::Relaxed);
        crate::command_gate::reset_run_counts();
    }

    /// The lines of `INFO stats`.
    pub fn info(out: &mut String) {
        out.push_str(&format!(
            "scripts_run_beside_others:{}\r\n",
            BESIDE_OTHERS.total()
        ));
        for (name, count) in NAMES.iter().zip(&ALONE) {
            out.push_str(&format!("{name}:{}\r\n", count.load(Ordering::Relaxed)));
        }
        out.push_str(&format!(
            "scripts_handed_to_runner:{}\r\n",
            HANDED_TO_RUNNER.load(Ordering::Relaxed)
        ));
        out.push_str(&format!(
            "scripts_offloaded_to_pool:{}\r\n",
            OFFLOADED_TO_POOL.load(Ordering::Relaxed)
        ));
        out.push_str(&format!(
            "scripts_run_by_turn_holder:{}\r\n",
            BY_TURN_HOLDER.total()
        ));
        out.push_str(&format!(
            "scripts_connections_moved:{}\r\n",
            CONNECTIONS_MOVED.load(Ordering::Relaxed)
        ));
        // The runs of quick scripts that run alone (`command_gate::for_a_run`):
        // times the gate was closed for one, and the scripts' takes of it under those.
        let (closes, scripts) = crate::command_gate::run_counts();
        out.push_str(&format!(
            "scripts_alone_runs:{closes}\r\nscripts_in_alone_runs:{scripts}\r\n"
        ));
        // Whether keys without a hash tag are locked, and how often that was
        // switched (`tag_locks::lock_untagged_keys_for`).
        crate::tag_locks::key_locks_info(out);
    }
}

/// Stable for this process lifetime — used in INFO `run_id`.
pub static RUN_ID: LazyLock<String> = LazyLock::new(|| {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let pid = std::process::id();
    format!(
        "{:016x}{:016x}{:08x}",
        t as u64,
        pid as u64 ^ 0xdeadbeef,
        t ^ pid
    )
    .chars()
    .take(40)
    .collect()
});

/// Bytes read from and written to clients in the last second:
/// `instantaneous_input_kbps` and `instantaneous_output_kbps` (#158).
pub static INSTANTANEOUS_INPUT_BPS: AtomicU64 = AtomicU64::new(0);
pub static INSTANTANEOUS_OUTPUT_BPS: AtomicU64 = AtomicU64::new(0);

/// The server runs its connections on io_uring.
pub static IO_URING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `multiplexing_api`: what the server waits on its connections with. It
/// said `epoll` whatever it was.
pub fn multiplexing_api() -> &'static str {
    if IO_URING.load(Ordering::Relaxed) {
        "io_uring"
    } else if cfg!(target_os = "linux") {
        "epoll"
    } else if cfg!(target_os = "windows") {
        "iocp"
    } else {
        "kqueue"
    }
}

// Snapshot pair for instantaneous_ops_per_sec — updated by a 1Hz background task
pub static INSTANTANEOUS_OPS: AtomicU64 = AtomicU64::new(0);
// Previous sample of TOTAL_COMMANDS_PROCESSED
pub static LAST_SAMPLE_COMMANDS: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
pub fn record_command_processed() {
    tl_bump!(TL_COMMANDS);
}

/// Commands counted on this thread ([`record_command_processed`]): the same
/// from a command's start to its end, one more for each command the thread
/// starts, and 0 on a thread that has run none. `CONFIG RESETSTAT` leaves
/// it as it is.
pub fn commands_on_this_thread() -> u64 {
    TL_COMMANDS.with(|mine| mine.0.load(Ordering::Relaxed))
}

/// A command counted by [`record_command_processed`] did not run after all:
/// it is dispatched again (a write a `CLIENT PAUSE` sent back to be held),
/// and counted then. On the thread that counted it.
pub fn unrecord_command_processed() {
    TL_COMMANDS.with(|mine| {
        let now = mine.0.load(Ordering::Relaxed);
        mine.0.store(now.saturating_sub(1), Ordering::Relaxed)
    });
}

#[inline(always)]
pub fn record_hit() {
    tl_bump!(TL_HITS);
}

#[inline(always)]
pub fn record_miss() {
    tl_bump!(TL_MISSES);
}

/// How many keys this thread's reads found, and did not.
pub fn lookups_here() -> (u64, u64) {
    (
        TL_HITS.with(|mine| mine.0.load(Ordering::Relaxed)),
        TL_MISSES.with(|mine| mine.0.load(Ordering::Relaxed)),
    )
}

/// The counts of [`lookups_here`] as they were: what a command counted that
/// is dropped, and run again.
pub fn lookups_back_to((hits, misses): (u64, u64)) {
    TL_HITS.with(|mine| mine.0.store(hits, Ordering::Relaxed));
    TL_MISSES.with(|mine| mine.0.store(misses, Ordering::Relaxed));
}

/// One read of a key, as Redis's `lookupKeyRead` counts it: a hit when the
/// key is there, whatever its type, a miss when it is not.
#[inline(always)]
pub fn record_lookup(found: bool) {
    if found {
        record_hit();
    } else {
        record_miss();
    }
}

/// One read from a client's connection.
#[inline(always)]
pub fn record_read() {
    tl_bump!(TL_READS);
}

/// The count of the reads this thread makes ([`record_read`]), for another to
/// look at.
#[cfg(all(feature = "lua", target_os = "linux"))]
pub fn reads_here() -> std::sync::Arc<Slot> {
    TL_READS.with(std::sync::Arc::clone)
}

/// One write to a client's connection.
#[inline(always)]
pub fn record_write() {
    tl_bump!(TL_WRITES);
}

#[inline]
pub fn record_expired_subkey() {
    EXPIRED_SUBKEYS.fetch_add(1, Ordering::Relaxed);
}

#[inline]
pub fn record_evicted() {
    EVICTED_KEYS.fetch_add(1, Ordering::Relaxed);
}

/// Counted straight into the total, not batched per thread as commands
/// are: keys expire far less often than commands run, and a batched count
/// could read 0 after the first few expiries (the Redis suite's pause test).
#[inline]
pub fn record_expired() {
    EXPIRED_KEYS.fetch_add(1, Ordering::Relaxed);
}

/// One more change to the dataset since it was last saved.
///
/// Counted where the thread that made it counts, and nowhere else: no other
/// thread writes there, so it costs a load and a store. It used to be kept
/// in a thread-local batch and added to one shared counter every second
/// time — so a change was not counted until the same thread made another,
/// and two changes made on two threads were not counted at all.
#[inline(always)]
pub fn record_rdb_change() {
    TL_RDB_CHANGES.with(|mine| mine.store(mine.load(Ordering::Relaxed) + 1, Ordering::Relaxed));
}

/// `rdb_changes_since_last_save`.
pub fn rdb_changes_since_save() -> u64 {
    RDB_CHANGES
        .lock()
        .iter()
        .map(|counter| counter.load(Ordering::Relaxed))
        .sum()
}

/// The dataset has been saved. (A change a thread is counting at this very
/// moment may put its counter back where it was: the count is then a save
/// too high until the next one.)
pub fn reset_rdb_changes() {
    for counter in RDB_CHANGES.lock().iter() {
        counter.store(0, Ordering::Relaxed);
    }
}

/// 1 Hz sampling for `instantaneous_ops_per_sec` in INFO, and `used_memory`'s
/// peak every 100 ms — safe from any startup path.
pub fn spawn_instantaneous_ops_sampler() {
    crate::cpus::spawn(|| {
        let (mut last_in, mut last_out) = (0u64, 0u64);
        let mut tick = 0u64;
        loop {
            tick += 1;
            std::thread::sleep(std::time::Duration::from_millis(100));
            crate::commands::memory::used_and_peak();
            if !tick.is_multiple_of(10) {
                continue;
            }
            let current = TOTAL_COMMANDS_PROCESSED.total();
            let last = LAST_SAMPLE_COMMANDS.swap(current, Ordering::Relaxed);
            INSTANTANEOUS_OPS.store(current.saturating_sub(last), Ordering::Relaxed);
            let bytes_in = TOTAL_NET_INPUT_BYTES.load(Ordering::Relaxed);
            let bytes_out = TOTAL_NET_OUTPUT_BYTES.load(Ordering::Relaxed);
            INSTANTANEOUS_INPUT_BPS.store(bytes_in.saturating_sub(last_in), Ordering::Relaxed);
            INSTANTANEOUS_OUTPUT_BPS.store(bytes_out.saturating_sub(last_out), Ordering::Relaxed);
            (last_in, last_out) = (bytes_in, bytes_out);
        }
    });
}
