//! Giving freed memory back to the system once a lot of it was freed and
//! the server is idle (#753).
//!
//! Freeing a value only returns its memory to the allocator. The value slabs
//! (`value_slab`) give an empty slab's pages back at once, but everything
//! else, the fields of a hash, the members of a set, the tables they sit in,
//! is the system allocator's, and glibc keeps the free pages in its arenas
//! until it is asked for them. After a hash of three million fields was
//! deleted, `used_memory` was 1.4 MB and RSS 188 MiB; a `MEMORY PURGE` gave
//! it back.
//!
//! So a thread watches what the process has allocated, and when that has
//! fallen far below what it was ([`worth_trimming`]) and the server is idle
//! ([`idle`]), it asks the allocator to give back its free pages
//! (`MEMORY PURGE`'s
//! [`purge_allocator`](crate::commands::memory::purge_allocator)). Whatever
//! freed the memory, a `DEL` on a client's thread, the lazyfree thread, an
//! `HDEL` a hundred fields at a time, expiry or eviction, the fall shows the
//! same, and nothing on the path of a command changes.
//!
//! **Or when RSS has drifted far above what is allocated** (#245), without
//! anything falling: memory that was allocated and freed between two looks,
//! never seen as a fall, or a fall too small for a trim. A replica that
//! has applied a heavy stream is one: everything it allocates on the way to
//! applying a write is allocated on its one applier thread, so in one
//! arena, which after 2.5M writes of 256 B was 128 MiB with 118 MiB of it
//! free; a master after the same load kept 20 to 37 MiB that a `MEMORY
//! PURGE` gave back. So once a second, while idle, the thread compares RSS
//! with what is allocated ([`gap_worth_trimming`]). The gap a trim leaves
//! (slab blocks left empty, what the allocator cannot return) is the floor
//! the next one is measured from, so a server whose gap a trim cannot close
//! is not trimmed again for it.
//!
//! **Only when idle.** A trim walks the free lists of every arena, each
//! under that arena's lock: on a heap of a gigabyte with its free chunks
//! scattered, 80 to 130 ms for an arena. A worker thread that allocates in
//! the arena being walked waits that long, and other workers wait for it if
//! it holds a shard's lock. So the thread trims only once the server has
//! served fewer than [`IDLE_OPS`] commands over the last second and nothing
//! is waiting to be freed in the background; under load it waits, and
//! counts the trims it put off (`allocator_trims_skipped_busy`). A server
//! that is never idle keeps its free pages until a `MEMORY PURGE`.
//!
//! `allocator-give-back no` turns it off. Only a Linux build has the thread.
//!
//! **The builds with mimalloc** (the `mimalloc` feature, part of the builds
//! with Lua): Rust's allocations do not go through glibc, and a trim would
//! give back nothing. mimalloc keeps a heap for each thread and gives a
//! heap's free pages back shortly after they were freed, but only when that
//! thread next calls into it: a worker thread that has gone quiet keeps what
//! it freed last, such as the buffers of many connections that have just
//! closed, until it is busy again; on io_uring a connection stays on one
//! worker, so a worker whose connections have closed can stay quiet while
//! the others serve. So there the thread watches the rate of commands and
//! new connections: once the server was busy ([`BUSY_OPS`] a second or
//! more), and the rate has then stayed under that for [`QUIET_LOOKS`] looks
//! in a row (two seconds), it has every worker thread call `mi_collect(true)`
//! once, on its own heap (`hand_back_here`), and not again until the server
//! has been busy once more ([`quiet_after_busy`]); only if RSS is then far
//! enough above what is allocated, past the gap the last hand-back left
//! ([`gap_worth_trimming`], as for a trim; the gap is taken a look after
//! the hand-back, and only if the server stayed quiet over that look:
//! [`floor_after_hand_back`]), and by no more than
//! [`MAX_HAND_BACK`] ([`hand_back_worth`]): a worker returning pages is held
//! about 0.1 ms for each MiB. An io_uring worker does
//! it from a task of its own. A Tokio worker does it from one of as many
//! tasks as there are workers; a task cannot be sent to a worker of its
//! choosing, so each task, its hand-back done, yields until every worker has
//! handed back (at most 50 ms): a task that yields keeps its worker
//! awake without holding it, other tasks run between its turns, and the
//! runtime wakes the parked workers for the tasks still queued. Nothing is
//! added to a command's path. `MEMORY PURGE` has every worker hand back at
//! once. `allocator_trims` counts the times the workers were told to.

#[cfg(target_os = "linux")]
use crate::cpus::BuilderExt as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(target_os = "linux")]
use std::time::Duration;
#[cfg(all(target_os = "linux", not(feature = "mimalloc")))]
use std::time::Instant;

/// How often the thread looks at what is allocated.
#[cfg(target_os = "linux")]
const TICK: Duration = Duration::from_millis(250);
/// Looks that make the last second: [`idle`] is judged over them.
#[cfg(target_os = "linux")]
const TICKS_A_SECOND: usize = 4;
/// The least time between two trims.
#[cfg(all(target_os = "linux", not(feature = "mimalloc")))]
const MIN_GAP: Duration = Duration::from_secs(1);
/// The least fall in what is allocated that is worth a trim.
const MIN_FALL: usize = 32 << 20;
/// The least growth of RSS over what is allocated, past what the last trim
/// left, that is worth a trim.
const MIN_DRIFT: usize = 16 << 20;
/// Commands in the last second under which the server counts as idle.
const IDLE_OPS: u64 = 100;
/// The builds with mimalloc: commands and new connections a second from
/// which the server counts as busy (see [`quiet_after_busy`]).
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
const BUSY_OPS: u64 = 1_000;
/// The builds with mimalloc: looks in a row under [`BUSY_OPS`] after which
/// the workers hand back: two seconds.
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
const QUIET_LOOKS: u32 = 8;
/// The builds with mimalloc: the most RSS over what is allocated, past the
/// gap the last hand-back left, that the workers hand back without being
/// asked (see [`hand_back_worth`]). A worker returning pages is held about
/// 0.1 ms for each MiB: about 25 ms at this.
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
const MAX_HAND_BACK: usize = 256 << 20;
/// The builds with mimalloc, the Tokio I/O model: the longest a worker's
/// task keeps yielding for the others to hand back.
#[cfg(all(target_os = "linux", feature = "mimalloc"))]
const SPREAD_FOR: Duration = Duration::from_millis(50);

/// `allocator-give-back`.
static ENABLED: AtomicBool = AtomicBool::new(true);
/// Trims done since start: `allocator_trims` in `INFO memory`.
static TRIMS: AtomicU64 = AtomicU64::new(0);
/// Times a trim that was due was put off because the server was busy:
/// `allocator_trims_skipped_busy`. Counted once each time it starts waiting.
static SKIPPED_BUSY: AtomicU64 = AtomicU64::new(0);

/// Whether what is allocated, `now`, has fallen far enough below `high`, the
/// most it was since the last trim, for a trim to give back something worth
/// the walk: by [`MIN_FALL`] bytes, and by an eighth of `high`. A server of
/// 100 GB that deletes 1 GB keeps the free pages for what it writes next.
#[cfg_attr(
    not(all(target_os = "linux", not(feature = "mimalloc"))),
    allow(dead_code)
)]
pub fn worth_trimming(high: usize, now: usize) -> bool {
    let fall = high.saturating_sub(now);
    fall >= MIN_FALL && fall >= high / 8
}

/// Whether RSS has drifted far enough above what is allocated for a trim to
/// give back something worth the walk, nothing having fallen: the gap
/// between them past `floor`, the gap the last trim left, by [`MIN_DRIFT`]
/// bytes and by a sixteenth of what is allocated. Lower than for a fall:
/// a trim made for a drift is made once, and the floor keeps it from being
/// made again until RSS has drifted as far once more.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn gap_worth_trimming(rss: usize, allocated: usize, floor: usize) -> bool {
    let drift = rss.saturating_sub(allocated).saturating_sub(floor);
    drift >= MIN_DRIFT && drift >= allocated / 16
}

/// Whether the server is idle enough for a trim: fewer than [`IDLE_OPS`]
/// commands served in the last second, and nothing waiting to be freed in
/// the background (more of the fall is still to come).
#[cfg_attr(
    not(all(target_os = "linux", not(feature = "mimalloc"))),
    allow(dead_code)
)]
pub fn idle(ops_last_second: u64, lazyfree_pending: u64) -> bool {
    ops_last_second < IDLE_OPS && lazyfree_pending == 0
}

/// The builds with mimalloc: what [`quiet_after_busy`] keeps between looks.
#[derive(Default)]
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
pub struct Quiet {
    /// The server has been busy since the workers last handed back.
    busy: bool,
    /// Looks in a row under [`BUSY_OPS`] since it last was.
    looks: u32,
}

/// The builds with mimalloc: whether the workers hand back now, `rate`
/// being the commands and new connections a second over the last look.
/// Busy from [`BUSY_OPS`] a second. Once busy, the workers hand back when
/// the rate has stayed under that for [`QUIET_LOOKS`] looks in a row and
/// nothing is waiting to be freed in the background, then not again until
/// the server has been busy once more: once for each busy period, whether
/// the server then goes idle or keeps serving a lower rate (a worker whose
/// connections have closed keeps its freed pages while others serve). A
/// server that never reaches [`BUSY_OPS`] never hands back this way.
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
pub fn quiet_after_busy(state: &mut Quiet, rate: u64, lazyfree_pending: u64) -> bool {
    if rate >= BUSY_OPS {
        state.busy = true;
        state.looks = 0;
        return false;
    }
    if !state.busy {
        return false;
    }
    state.looks = state.looks.saturating_add(1);
    if state.looks >= QUIET_LOOKS && lazyfree_pending == 0 {
        *state = Quiet::default();
        return true;
    }
    false
}

/// The builds with mimalloc: whether the workers hand back without being
/// asked, RSS being `rss` and `allocated` allocated, `floor` the gap the last
/// hand-back left: a gap worth it, as for a trim ([`gap_worth_trimming`]),
/// and no more than [`MAX_HAND_BACK`] of it, which bounds how long a worker
/// is held. `MEMORY PURGE` hands back whatever the gap.
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
pub fn hand_back_worth(rss: usize, allocated: usize, floor: usize) -> bool {
    let drift = rss.saturating_sub(allocated).saturating_sub(floor);
    gap_worth_trimming(rss, allocated, floor) && drift <= MAX_HAND_BACK
}

/// The builds with mimalloc: the gap the last hand-back left, at the look
/// after it, `floor` being what it was held to be until now: RSS less what
/// is allocated, when the server stayed under [`BUSY_OPS`] over that look
/// (`rate`). Over a busy look `floor` stays: the gap then holds what that
/// look's commands and connections freed, which the next hand-back is
/// for, and a floor that counted it would keep those pages from going
/// back.
#[cfg_attr(not(all(target_os = "linux", feature = "mimalloc")), allow(dead_code))]
pub fn floor_after_hand_back(floor: usize, rate: u64, rss: usize, allocated: usize) -> usize {
    if rate >= BUSY_OPS {
        floor
    } else {
        rss.saturating_sub(allocated)
    }
}

/// `CONFIG SET allocator-give-back`, and the setting at startup.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// `CONFIG GET allocator-give-back`.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Start the thread that gives memory back, once per process (Linux only).
pub fn start() {
    #[cfg(target_os = "linux")]
    {
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            let started = std::thread::Builder::new()
                .name("kividb-give-back".into())
                .spawn_released(run);
            if let Err(e) = started {
                crate::log_warn!("could not start the thread that gives memory back: {e}");
            }
        });
    }
}

#[cfg(all(target_os = "linux", not(feature = "mimalloc")))]
fn run() {
    let commands = || crate::stats::TOTAL_COMMANDS_PROCESSED.total();
    // Commands served at each of the last looks, the oldest first.
    let mut seen = std::collections::VecDeque::from(vec![commands(); TICKS_A_SECOND]);
    let mut high = crate::memory_use::allocated();
    let mut last: Option<Instant> = None;
    let mut waiting = false;
    let rss = || crate::commands::memory::read_proc_status().0;
    // The gap between RSS and what is allocated that the last trim left.
    let mut floor = 0usize;
    let mut ticks = 0usize;
    loop {
        std::thread::sleep(TICK);
        ticks = ticks.wrapping_add(1);
        let served = commands();
        let ops = served.saturating_sub(seen.pop_front().unwrap_or(served));
        seen.push_back(served);
        let now = crate::memory_use::allocated();
        high = high.max(now);
        if !enabled() {
            // Off: what falls while it is off is not owed a trim later.
            high = now;
            waiting = false;
            continue;
        }
        if last.is_some_and(|at| at.elapsed() < MIN_GAP) {
            continue;
        }
        let fell = worth_trimming(high, now);
        // RSS is read once a second, and only while idle: a drift is only
        // ever acted on then.
        let mut drifted = None;
        if !fell
            && ticks.is_multiple_of(TICKS_A_SECOND)
            && idle(ops, crate::lazyfree::pending_objects())
        {
            let rss = rss();
            floor = floor.min(rss.saturating_sub(now));
            if gap_worth_trimming(rss, now, floor) {
                drifted = Some(rss);
            }
        }
        if !fell && drifted.is_none() {
            continue;
        }
        if !idle(ops, crate::lazyfree::pending_objects()) {
            if !waiting {
                SKIPPED_BUSY.fetch_add(1, Ordering::Relaxed);
                waiting = true;
            }
            continue;
        }
        waiting = false;
        let began = Instant::now();
        crate::commands::memory::purge_allocator();
        TRIMS.fetch_add(1, Ordering::Relaxed);
        match drifted {
            Some(before) => crate::log_verbose!(
                "RSS {} bytes, {} allocated: gave free memory back in {:?}",
                before,
                now,
                began.elapsed()
            ),
            None => crate::log_verbose!(
                "Allocated fell from {} to {} bytes: gave free memory back in {:?}",
                high,
                now,
                began.elapsed()
            ),
        }
        last = Some(Instant::now());
        high = crate::memory_use::allocated();
        floor = rss().saturating_sub(high);
    }
}

/// The builds with mimalloc: watch the rate, and tell the workers to hand
/// back once the server has quietened after it was busy (see the module's
/// notes).
#[cfg(all(target_os = "linux", feature = "mimalloc"))]
fn run() {
    let activity = || {
        crate::stats::TOTAL_COMMANDS_PROCESSED
            .total()
            .wrapping_add(crate::stats::TOTAL_CONNECTIONS_RECEIVED.load(Ordering::Relaxed))
    };
    let mut last = activity();
    let mut quiet = Quiet::default();
    let rss = || crate::commands::memory::read_proc_status().0;
    // The gap between RSS and what is allocated that the last hand-back
    // left, taken a look after it (the workers hand back as they get to it).
    let mut floor = 0usize;
    let mut refloor = false;
    loop {
        std::thread::sleep(TICK);
        let now = activity();
        // Saturating: `CONFIG RESETSTAT` sets the counters back.
        let rate = now
            .saturating_sub(last)
            .saturating_mul(TICKS_A_SECOND as u64);
        last = now;
        if refloor {
            refloor = false;
            floor = floor_after_hand_back(floor, rate, rss(), crate::memory_use::allocated());
        }
        if !quiet_after_busy(&mut quiet, rate, crate::lazyfree::pending_objects()) || !enabled() {
            continue;
        }
        // Only for a gap worth it, and not past MAX_HAND_BACK: a worker is
        // held for as long as it takes to return its pages.
        let (rss, allocated) = (rss(), crate::memory_use::allocated());
        floor = floor.min(rss.saturating_sub(allocated));
        if !hand_back_worth(rss, allocated, floor) {
            crate::log_verbose!(
                "RSS {rss} bytes, {allocated} allocated: mimalloc's free pages not handed back \
                 (MEMORY PURGE hands them back)"
            );
            continue;
        }
        mimalloc_workers::tell_workers();
        TRIMS.fetch_add(1, Ordering::Relaxed);
        refloor = true;
    }
}

/// Whether the worker threads have a task of their own that hands mimalloc's
/// free pages back when told to: the builds with mimalloc, on Linux.
pub const ON_WORKERS: bool = cfg!(all(target_os = "linux", feature = "mimalloc"));

/// On an io_uring worker, spawned once on each (when [`ON_WORKERS`]): hands
/// the worker's free mimalloc pages back each time it is told to.
pub async fn hand_back_on_this_worker() {
    #[cfg(all(target_os = "linux", feature = "mimalloc"))]
    mimalloc_workers::serve_uring().await;
}

/// On the Tokio I/O model, called once on the runtime of the connections,
/// which has `workers` worker threads: spawns as many tasks, which hand
/// back on a worker each when told to (nothing when not [`ON_WORKERS`]).
pub fn hand_back_on_tokio_workers(workers: usize) {
    #[cfg(all(target_os = "linux", feature = "mimalloc"))]
    for _ in 0..workers {
        tokio::spawn(mimalloc_workers::serve_tokio(workers));
    }
    #[cfg(not(all(target_os = "linux", feature = "mimalloc")))]
    let _ = workers;
}

/// `MEMORY PURGE` on the builds with mimalloc: this thread hands its free
/// pages back now, and every other worker as soon as it is free.
pub fn hand_back_everywhere() {
    #[cfg(all(target_os = "linux", feature = "mimalloc"))]
    {
        let told = mimalloc_workers::tell_workers();
        mimalloc_workers::hand_back_here(told);
    }
}

#[cfg(all(target_os = "linux", feature = "mimalloc"))]
mod mimalloc_workers {
    use super::SPREAD_FOR;
    use std::cell::Cell;
    use std::sync::LazyLock;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;
    use tokio::sync::watch;

    unsafe extern "C" {
        /// mimalloc's (linked in by the `mimalloc` crate): the calling
        /// thread's heap frees its empty pages and gives the free memory of
        /// its segments back to the system; with `force`, at once rather
        /// than once each range's purge delay has passed. Also purges
        /// mimalloc's arenas, which all threads share.
        fn mi_collect(force: bool);
    }

    /// How many times the workers were told to hand back: each worker
    /// hands back once for each.
    static TOLD: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

    /// The threads that have handed back for the latest time they were
    /// told: that time in the high 48 bits, the count in the low 16.
    static DONE: AtomicU64 = AtomicU64::new(0);

    /// Tell the workers; the number this time is told by.
    pub(super) fn tell_workers() -> u64 {
        let mut now = 0;
        TOLD.send_modify(|told| {
            *told += 1;
            now = *told;
        });
        now
    }

    /// Hand the calling thread's free pages back once for `told`: whether
    /// it did now.
    pub(super) fn hand_back_here(told: u64) -> bool {
        thread_local! {
            static HANDED_BACK_FOR: Cell<u64> = const { Cell::new(0) };
        }
        if HANDED_BACK_FOR.get() == told {
            return false;
        }
        HANDED_BACK_FOR.set(told);
        let began = Instant::now();
        // SAFETY: no pointers; acts on the calling thread's own heap.
        unsafe { mi_collect(true) };
        let took = began.elapsed();
        let round = told << 16;
        let mut done = DONE.load(Ordering::Acquire);
        loop {
            let next = if (done & !0xffff) == round {
                done + 1
            } else {
                round | 1
            };
            match DONE.compare_exchange_weak(done, next, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => break,
                Err(now) => done = now,
            }
        }
        crate::log_verbose!("A worker gave mimalloc's free pages back in {:?}", took);
        true
    }

    /// The threads that have handed back for `told`.
    fn done_for(told: u64) -> usize {
        let done = DONE.load(Ordering::Acquire);
        if (done & !0xffff) == told << 16 {
            (done & 0xffff) as usize
        } else {
            0
        }
    }

    /// An io_uring worker's task: hand back each time the workers are told.
    pub(super) async fn serve_uring() {
        let mut told = TOLD.subscribe();
        while told.changed().await.is_ok() {
            let now = *told.borrow_and_update();
            hand_back_here(now);
        }
    }

    /// One of a Tokio runtime's `workers` tasks: hand back on the worker
    /// this runs on each time the workers are told, then yield until every
    /// worker has, or [`SPREAD_FOR`] has passed (see the module's notes).
    pub(super) async fn serve_tokio(workers: usize) {
        let mut told = TOLD.subscribe();
        while told.changed().await.is_ok() {
            let now = *told.borrow_and_update();
            hand_back_here(now);
            let until = Instant::now() + SPREAD_FOR;
            while done_for(now) < workers
                && Instant::now() < until
                && !told.has_changed().unwrap_or(true)
            {
                tokio::task::yield_now().await;
                hand_back_here(now);
            }
        }
    }
}

/// Trims done since start.
pub fn trims() -> u64 {
    TRIMS.load(Ordering::Relaxed)
}

/// Trims put off because the server was busy, since start.
pub fn skipped_busy() -> u64 {
    SKIPPED_BUSY.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::{
        BUSY_OPS, IDLE_OPS, MAX_HAND_BACK, MIN_DRIFT, MIN_FALL, QUIET_LOOKS, Quiet,
        floor_after_hand_back, gap_worth_trimming, hand_back_worth, idle, quiet_after_busy,
        worth_trimming,
    };

    #[test]
    fn hands_back_a_gap_worth_it_up_to_the_cap() {
        let mib = 1 << 20;
        // Suite 58's burst: 70 MiB allocated, RSS 220 MiB.
        assert!(hand_back_worth(220 * mib, 70 * mib, 0));
        // Below the gap worth it: no.
        assert!(!hand_back_worth(70 * mib + MIN_DRIFT - 1, 70 * mib, 0));
        // A large heap, a few hundred MiB over: less than a sixteenth, no.
        assert!(!hand_back_worth(9_400 * mib, 9_045 * mib, 0));
        // The floor the last hand-back left is not owed again.
        assert!(!hand_back_worth(220 * mib, 70 * mib, 140 * mib));
        assert!(hand_back_worth(220 * mib, 70 * mib, 100 * mib));
        // Up to the cap: yes; past it, no (MEMORY PURGE hands it back).
        assert!(hand_back_worth(MAX_HAND_BACK + 100 * mib, 100 * mib, 0));
        assert!(!hand_back_worth(
            MAX_HAND_BACK + 100 * mib + 1,
            100 * mib,
            0
        ));
        assert!(!hand_back_worth(20_000 * mib, 9_000 * mib, 0));
        // Past the cap counts from the floor.
        assert!(hand_back_worth(
            MAX_HAND_BACK + 300 * mib,
            100 * mib,
            200 * mib
        ));
    }

    #[test]
    fn hands_back_once_for_each_busy_period_after_two_quiet_seconds() {
        let quiet = || vec![0; QUIET_LOOKS as usize];
        // The rate at each look; how many times the workers hand back.
        let run = |rates: &[u64]| {
            let mut state = Quiet::default();
            rates
                .iter()
                .filter(|&&rate| quiet_after_busy(&mut state, rate, 0))
                .count()
        };
        // A burst, then idle: once, two seconds after, however long it stays.
        let mut rates = vec![50_000, 50_000];
        rates.extend(quiet());
        assert_eq!(run(&rates), 1);
        assert_eq!(run(&rates[..rates.len() - 1]), 0);
        rates.extend(quiet());
        rates.extend(quiet());
        assert_eq!(run(&rates), 1);
        // Never busy, at any rate under the mark: never.
        assert_eq!(run(&[0, 50, 99, 150, 999, 0, 10]), 0);
        assert_eq!(run(&[150; 40]), 0);
        // A burst, then a steady 150 a second: once.
        let mut rates = vec![5_000];
        rates.extend([150; 40]);
        assert_eq!(run(&rates), 1);
        // A rate that keeps touching the mark: never quiet for two seconds.
        let rates: Vec<u64> = (0..40)
            .map(|n| if n % 4 == 0 { BUSY_OPS } else { 0 })
            .collect();
        assert_eq!(run(&rates), 0);
        // Two busy periods, each followed by quiet: twice.
        let mut rates = vec![BUSY_OPS];
        rates.extend(quiet());
        rates.push(BUSY_OPS);
        rates.extend(quiet());
        assert_eq!(run(&rates), 2);
        // The lazyfree thread still freeing: wait for it.
        let mut state = Quiet::default();
        assert!(!quiet_after_busy(&mut state, BUSY_OPS, 0));
        for _ in 0..QUIET_LOOKS {
            assert!(!quiet_after_busy(&mut state, 0, 1));
        }
        assert!(quiet_after_busy(&mut state, 0, 0));
        assert!(!quiet_after_busy(&mut state, 0, 0));
    }

    /// A burst that arrives in the look after a hand-back: what it frees
    /// is not part of the gap that hand-back left, and goes back two
    /// quiet seconds after the burst.
    #[test]
    fn a_busy_look_after_a_hand_back_leaves_the_floor_as_it_was() {
        let mib = 1usize << 20;
        // Quiet over the look: the gap that is left is the floor.
        assert_eq!(floor_after_hand_back(0, 0, 110 * mib, 80 * mib), 30 * mib);
        assert_eq!(
            floor_after_hand_back(40 * mib, BUSY_OPS - 1, 110 * mib, 80 * mib),
            30 * mib
        );
        // 500 connections came and went over the look, and left 130 MiB
        // of free pages: the floor stays, and the hand-back after the
        // burst is worth it.
        let floor = floor_after_hand_back(0, BUSY_OPS, 240 * mib, 110 * mib);
        assert_eq!(floor, 0);
        assert!(hand_back_worth(240 * mib, 110 * mib, floor));
        let floor = floor_after_hand_back(8 * mib, 120_000, 240 * mib, 110 * mib);
        assert_eq!(floor, 8 * mib);
        assert!(hand_back_worth(240 * mib, 110 * mib, floor));
        // Taken over that look it would have held the pages back.
        assert!(!hand_back_worth(240 * mib, 110 * mib, 130 * mib));
    }

    #[test]
    fn trims_a_large_drift_of_rss_past_the_last_trims_gap_only() {
        let mib = 1 << 20;
        // The replica of #245: 316 MiB allocated, RSS 1.35 times that.
        assert!(gap_worth_trimming(427 * mib, 316 * mib, 0));
        // Once a trim left 100 MiB it cannot give back, the same RSS is no
        // longer worth one; 20 MiB more past it is.
        assert!(!gap_worth_trimming(427 * mib, 316 * mib, 100 * mib));
        assert!(gap_worth_trimming(
            (316 + 100 + 20) * mib,
            316 * mib,
            100 * mib
        ));
        // A small server: 16 MiB, not a sixteenth.
        assert!(!gap_worth_trimming(20 * mib + MIN_DRIFT - 1, 20 * mib, 0));
        assert!(gap_worth_trimming(20 * mib + MIN_DRIFT, 20 * mib, 0));
        // Less than 16 MiB over: not worth it.
        assert!(!gap_worth_trimming(331 * mib, 316 * mib, 0));
        // Less than a sixteenth of what is allocated: not worth it.
        assert!(!gap_worth_trimming(1084 * mib, 1024 * mib, 0));
        assert!(gap_worth_trimming(1088 * mib, 1024 * mib, 0));
        // A large server: a sixteenth of what is allocated, not 16 MiB.
        assert!(!gap_worth_trimming(
            100 * 1024 * mib + 512 * mib,
            100 * 1024 * mib,
            0
        ));
        assert!(gap_worth_trimming(130 * 1024 * mib, 100 * 1024 * mib, 0));
        // RSS below what is allocated (pages not touched yet): nothing to do.
        assert!(!gap_worth_trimming(mib, 2 * mib, 0));
    }

    #[test]
    fn trims_after_a_large_fall_only() {
        let mib = 1 << 20;
        // The hash of #753: 200 MiB allocated, then 1.4 MB.
        assert!(worth_trimming(200 * mib, 1_400_000));
        // A small server whose few MiB come and go: not worth it.
        assert!(!worth_trimming(20 * mib, mib));
        assert!(!worth_trimming(MIN_FALL + mib, 2 * mib));
        // Steady load: what is freed is allocated again.
        assert!(!worth_trimming(4096 * mib, 4090 * mib));
        // A large server that drops a small share of its data keeps the pages.
        assert!(!worth_trimming(100 * 1024 * mib, 99 * 1024 * mib));
        assert!(worth_trimming(100 * 1024 * mib, 80 * 1024 * mib));
        // Allocated grew since: nothing fell.
        assert!(!worth_trimming(mib, 2 * mib));
    }

    #[test]
    fn trims_only_when_idle() {
        assert!(idle(0, 0));
        // A monitoring poll or two is idle.
        assert!(idle(IDLE_OPS - 1, 0));
        assert!(!idle(IDLE_OPS, 0));
        assert!(!idle(500_000, 0));
        // The lazyfree thread is still freeing: wait for the rest of the fall.
        assert!(!idle(0, 1));
    }
}
