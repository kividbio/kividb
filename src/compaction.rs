//! Active defrag (#113): moving string values off the slabs that deletes
//! have left sparse, so that those slabs empty and their memory goes back to
//! the kernel (see `value_slab`).
//!
//! Nothing is collected and nothing waits for this: a value is freed when
//! its last holder lets go of it, as before. Compaction only moves values
//! that are still wanted, from a thread of its own, a batch of keys at a
//! time:
//! - under a shard's read lock it looks through [`BATCH`] entries for values
//!   in the slabs being emptied ([`value_slab::plan_evacuation`]);
//! - under the write lock it moves those it found, [`MOVES_PER_HOLD`] at a
//!   time, each a copy of a key's whole entry (up to 4 KiB, the next one
//!   asked for while it copies), and frees the old blocks once the lock is
//!   let go;
//! - and once it has worked for a [`QUANTUM`], it sleeps, long enough to
//!   keep to `active-defrag-cycle-max` per cent of one core ([`Pacer`]).
//!
//! A value that something holds besides its key (a snapshot being written, a
//! command running) is left where it is, and its slab with it.
//!
//! Only slab blocks move: an entry, and a string's bytes. A collection's
//! entry holds just its `Arc`; what that points to, and everything inside it
//! (a set's table, or its array of integers, #297), is the system
//! allocator's and stays where it is, on purpose. Copying the entry copies
//! the pointer, so a command holding the collection, or about to, finds it
//! unchanged.
//!
//! **What it empties.** The sparsest slabs nobody owns: those in their
//! classes' lists of partial slabs (a quarter of them free and more), and
//! the full ones with at least `active-defrag-full-slab-free-percent` of
//! their blocks free (12 %, about an eighth, by default), which nothing else
//! gets back: a slab is not used for blocks again until a quarter of it is
//! free, so after a light churn, or the writes whose old values a snapshot
//! held, most of the free room is in full slabs. A set of them is chosen a
//! round, and all their values are moved in one look through the keyspace.
//! What is moved goes first into the room of the class's partial slabs that
//! are not chosen, then into new slabs, and only those bytes count toward
//! the round's budget ([`value_slab::plan_evacuation_with_full`]).
//!
//! **When.** A pass starts while the slabs take more than
//! `active-defrag-threshold-lower` per cent above what is in them, and more
//! than `active-defrag-ignore-bytes`; or while the free room inside them is
//! more than `active-defrag-slab-waste-percent` per cent of them and more
//! than `active-defrag-slab-waste-bytes` (10 % and 16 MiB by default). It
//! stops when the waste is under half of both of either. It does not start
//! while a snapshot or an AOF rewrite runs (the values it holds cannot
//! move), nor until what is in the slabs has grown or fallen by less than
//! one [`REFILL`]th of them each second for [`CALM_TICKS`] seconds: a large
//! delete, and the writes that fill its room again, take that room
//! themselves, and the new slabs a pass takes meanwhile would come on top
//! of theirs. But after a delete that nothing has filled again, once the
//! server is quiet (fewer than [`QUIET_COMMANDS`] commands between two
//! looks, [`QUICK_LOOK`] apart while it waits for that), a pass starts at
//! once ([`Streak::deleted`]): no client is writing to take the room, and
//! the memory the delete left in sparse slabs goes back within about a
//! second of the last command. Every pass rests at `active-defrag-cycle-max`
//! ([`Pacer`]), but for that one: it runs without rests while the server
//! stays quiet ([`QUIET_REST`]). A round ends early, and the pass with it, when a delete or a
//! refill starts while it runs ([`Calm`]). A round's new slabs are what the process holds
//! twice until the round ends, so a round is kept small ([`BUDGET_SHARE`]).
//! A pass
//! the slab-waste trigger started that got little back ([`LITTLE_BACK`])
//! keeps that trigger off for [`WASTE_BACKOFF`], doubled for each such pass
//! in a row, up to [`WASTE_BACKOFF_MAX`].
//!
//! **A pass that panics** (#358) does not end the thread. Release builds
//! unwind, and a panic there used to end this thread alone: the server went
//! on, `active_defrag_running` stayed 1, the slabs being emptied were never
//! listed again, and nothing was compacted until a restart. Now each pass
//! runs in `catch_unwind`. Nothing it leaves is half done: the locks it held
//! are `parking_lot`'s, which a panic does not poison, and are let go of as
//! it unwinds; a key whose entry was being copied still points to its old
//! block, the copy freed (`Moving`, #356); an entry or string already moved
//! is where its key points, and the block it left is freed (and counted in
//! `active_defrag_hits`). What a panic does leave is the slabs the pass was
//! emptying: they are put back as a pass that ends puts them back
//! ([`value_slab::finish_evacuation`]), still under [`ONE_AT_A_TIME`]; any
//! that putting back did not reach, because it panicked too, are put back
//! at the next tick, which does that first whether or not active defrag is
//! on. The panic is logged with where it happened, and the next pass comes
//! after a wait that doubles with each panic in a row. After
//! [`PANICS_TO_TURN_OFF`] in a row on one thread, with no pass ending
//! between them, active defrag turns itself off (`activedefrag no`, INFO
//! `active_defrag_disabled_by_panics:1`) until it is turned on again.

use crate::cpus::BuilderExt as _;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::store::{Leftover, Relocated, Shard, Store};
use crate::value_slab;

/// Buckets looked at under one hold of a shard's read lock (about half as
/// many entries). Each entry is read to tell where its value is, somewhere
/// else in memory: with 512 a hold took about 50 us, and a write waiting for
/// it held up the reads behind it; with 128, and the entries asked for
/// ahead, about 11.
const BATCH: usize = 128;

/// Entries moved under one hold of a shard's write lock. A command waiting
/// for the shard waits for no more than these copies.
const MOVES_PER_HOLD: usize = 32;

/// And no more once this many bytes of them are moved (32 blocks of 4 KiB),
/// checked before each move: a block is up to `value_slab::MAX_BLOCK`, so a
/// hold copies up to six of the largest, about 154 KiB.
const MOVE_BYTES_PER_HOLD: usize = 128 << 10;

/// Work done between two sleeps. Slept after every batch, a pass over a
/// million keys of 1 KB slept 18,304 times, 1,920 of them after the empty
/// shards of the databases not in use; each sleep overshot by about a
/// millisecond on a VM, and each batch after one found the caches cold, so
/// the pass took 65 s, of which 5 s working (#240). Sleeping once this much
/// work is owed its rest, the thread still works no longer than this (plus
/// one batch) at a time, and rests as long in all.
///
/// But the thread runs on the CPUs the workers do, and while it works they
/// wait for a CPU or for a shard it holds: with a millisecond of work at a
/// time, GET and SET p99.9 during a pass were 1.2-1.3 ms where 1.2.2, which
/// slept after every batch, had 0.62. With 100 us, 0.70; a sleep after
/// every batch gave no less (0.72), and 100 us still sleeps a tenth as often.
const QUANTUM: Duration = Duration::from_micros(100);

/// How often the thread looks at the slabs.
const TICK: Duration = Duration::from_secs(1);

/// The wait after a pass that panicked, doubled for each panic in a row
/// before it, up to [`BACKOFF_MAX`]: 1, 2, 4 and 8 seconds. The fifth in a
/// row turns active defrag off, so 8 seconds is the longest wait there is.
const BACKOFF: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(8);

/// Passes in a row that panic, with none ending between them, after which
/// active defrag turns itself off: a panic that comes back every time is a
/// bug that retrying will not get past.
const PANICS_TO_TURN_OFF: u32 = 5;

/// What is in the slabs growing or falling by more than one this-many-th of
/// them over one [`TICK`] (or one round) keeps a pass from starting (or
/// going on): a large delete, or the writes that fill its room again.
const REFILL: usize = 32;

/// Ticks in a row with no such change before a pass starts. With 1 KB
/// values deleted and written anew a fifth at a time, 2 s apart, passes that
/// started in the gaps and were cut short by the next delete kept the slabs
/// they had taken: the peak was 1.18x what was loaded, against 1.14x with
/// active defrag off.
const CALM_TICKS: u32 = 5;

/// How often the thread looks, between its ticks, while a delete waits for
/// the server to go quiet ([`Streak::deleted`]). A look while the server is
/// busy reads one counter; one while it is quiet reads the slabs' headers.
const QUICK_LOOK: Duration = Duration::from_millis(100);

/// Commands served between two looks under which the server is quiet: a
/// hundred a second at [`QUICK_LOOK`], what the allocator's give-back counts
/// as idle (`give_back`), so that a monitor's `INFO` now and then does not
/// count as load. A paused server (`CLIENT PAUSE`, a handoff), holding its
/// writes, is not quiet.
const QUIET_COMMANDS: u64 = 10;

/// The pass started right after a delete on a quiet server does not rest
/// while the server has served no command for this long, and no snapshot,
/// AOF rewrite or backup runs and no pause holds clients ([`Quiet`]): the
/// rest is there for the workers, which wait for a CPU or a shard while the
/// thread works, and with no client there is nobody to wait. The first
/// command makes it rest again, at the next quantum. Every other pass rests
/// at `active-defrag-cycle-max`, quiet server or not.
const QUIET_REST: Duration = Duration::from_millis(20);

/// A round's budget: bytes of the values moved that may go into new slabs,
/// one this-many-th of the slabs (at least [`BUDGET_MIN`]). They are held
/// twice until the slabs they left empty, at the end of the round: what a
/// pass adds to the peak, over what the slabs were when it started. During a
/// churn of 1 KB values, a pass with an eighth took the peak to 1.27x what
/// was loaded, with a 32nd to 1.18x, with a 64th to 1.16x, against 1.15x
/// with active defrag off (#240).
const BUDGET_SHARE: usize = 128;
const BUDGET_MIN: usize = 1 << 20;

/// The most the slabs have taken at a tick or at the start of a round since
/// the process started: a round may take new slabs up to it.
static SLABS_HIGH: AtomicUsize = AtomicUsize::new(0);

/// A round's budget, the slabs now taking `slabs` bytes: a [`BUDGET_SHARE`]th
/// of them (at least [`BUDGET_MIN`]), or what is left below the most they have
/// taken ([`SLABS_HIGH`]) if that is more, up to an eighth of them. Below that
/// mark a round's new slabs raise no peak: the slabs have held that much
/// before, and their pages were the process's. So once a pass has got some
/// back, its rounds grow, and it ends sooner: in rounds of 17 MiB, a pass
/// after the snapshot case (2,000,000 keys of 1 KB, #240) had not ended 30 s
/// after the writes stopped.
///
/// The mark comes down to the slabs when they fall under half of it (a
/// `FLUSHALL`, a delete of half the keys): their pages went back to the
/// kernel then, and taking that much again would be a new peak for what the
/// process holds now, not an old one.
fn budget(slabs: usize) -> usize {
    if slabs < SLABS_HIGH.load(Ordering::Relaxed) / 2 {
        SLABS_HIGH.store(slabs, Ordering::Relaxed);
    }
    let high = SLABS_HIGH.fetch_max(slabs, Ordering::Relaxed).max(slabs);
    let small = (slabs / BUDGET_SHARE).max(BUDGET_MIN);
    small.max((high - slabs).min(slabs / 8))
}

/// Whether what is in the slabs moved from `before` to `now` by more than
/// one [`REFILL`]th of `slabs`, either way.
fn churning(before: usize, now: usize, slabs: usize) -> bool {
    WAIT_FOR_REFILL.load(Ordering::Relaxed) && now.abs_diff(before) > slabs / REFILL
}

/// What a round watches while it runs: the bytes of the blocks handed out of
/// the slabs, this thread's own slabs counted block by block
/// (`Fill::others_bytes`), when it started: the measure the calm before a
/// pass is judged on, which neither the round's own moves nor the clients'
/// buffers, the AOF's or a replica's move. A delete or a refill that starts meanwhile moves it by more than
/// one [`REFILL`]th of the slabs, and the round ends there: the partial
/// slabs it chose go back to their list for the writes to fill, and it takes
/// no more new slabs on top of theirs. Looked at every [`CALM_EVERY`] at
/// most: a look reads every slab's header.
struct Calm {
    others: usize,
    within: usize,
    looked: Cell<Instant>,
    /// How long until the next look: [`CALM_EVERY`], or [`CALM_COST`] times
    /// what the last look took, if more. A look reads every slab's header
    /// (about a million of them at 64 GiB of slabs), and the thread is not
    /// to spend its share of a core measuring.
    every: Cell<Duration>,
    broken: Cell<bool>,
}

/// How often a round looks whether the clients started a delete or a
/// refill, at most.
const CALM_EVERY: Duration = Duration::from_millis(10);

/// A look at the slabs is at most one this-many-th of a round's time.
const CALM_COST: u32 = 20;

impl Calm {
    /// `fill`, read in `took`, as the round starts.
    fn new(fill: &value_slab::Fill, took: Duration) -> Self {
        Calm {
            others: fill.others_bytes,
            within: fill.slab_bytes / REFILL,
            looked: Cell::new(Instant::now()),
            every: Cell::new(CALM_EVERY.max(took * CALM_COST)),
            broken: Cell::new(false),
        }
    }

    /// Whether the clients started deleting or refilling since the round
    /// began; once so, so for the rest of the round.
    fn broken(&self) -> bool {
        // Tests that wait out refills cut rounds this way too.
        #[cfg(test)]
        if CUT_ROUNDS.load(Ordering::Relaxed) {
            return true;
        }
        if self.broken.get() || !WAIT_FOR_REFILL.load(Ordering::Relaxed) {
            return self.broken.get() || CUT_ROUNDS.load(Ordering::Relaxed);
        }
        if self.looked.get().elapsed() >= self.every.get() {
            let started = Instant::now();
            let others = value_slab::fill().others_bytes;
            let took = started.elapsed();
            self.looked.set(Instant::now());
            self.every.set(CALM_EVERY.max(took * CALM_COST));
            if others.abs_diff(self.others) > self.within {
                self.broken.set(true);
            }
        }
        self.broken.get()
    }
}

/// For tests: every round is cut short as by a delete, whether or not the
/// pass waits out deletes and refills.
static CUT_ROUNDS: AtomicBool = AtomicBool::new(false);

/// A pass the slab-waste trigger started gets little back when the slabs it
/// emptied, less the new ones it took, are under one in this many of those
/// it emptied (or none): the free room left is in slabs too full to be
/// worth emptying, or something holds their values.
const LITTLE_BACK: u64 = 32;

/// How long the slab-waste trigger stays off after a pass that got little
/// back, doubled for each such pass in a row.
/// Short: under writes a pass gets little back (they make new room as fast
/// as it is taken), and once they stop, the next pass should not be long in
/// coming. At most one pass a minute that gets nothing.
const WASTE_BACKOFF: Duration = Duration::from_secs(10);
const WASTE_BACKOFF_MAX: Duration = Duration::from_secs(60);

static ENABLED: AtomicBool = AtomicBool::new(true);
static IGNORE_BYTES: AtomicU64 = AtomicU64::new(64 << 20);
static THRESHOLD_LOWER: AtomicU32 = AtomicU32::new(20);
static CYCLE_MAX: AtomicU32 = AtomicU32::new(10);
static SLAB_WASTE_PERCENT: AtomicU32 = AtomicU32::new(10);
static SLAB_WASTE_BYTES: AtomicU64 = AtomicU64::new(16 << 20);
static FULL_SLAB_FREE_PERCENT: AtomicU32 = AtomicU32::new(12);

/// Passes run (INFO `active_defrag_passes`), the slabs they emptied
/// (`active_defrag_slabs_emptied`), and how long the last one took
/// (`active_defrag_last_pass_ms`).
static PASSES: AtomicU64 = AtomicU64::new(0);
static SLABS_EMPTIED: AtomicU64 = AtomicU64::new(0);
static LAST_PASS_MS: AtomicU64 = AtomicU64::new(0);

/// For tests: whether a pass waits out a refill ([`REFILL`]). Tests share
/// the process's slabs with others, whose writes would look like one.
static WAIT_FOR_REFILL: AtomicBool = AtomicBool::new(true);

static RUNNING: AtomicBool = AtomicBool::new(false);
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);

/// Passes that panicked (INFO `active_defrag_panics`).
static PANICS: AtomicU64 = AtomicU64::new(0);
/// How many times active defrag has been turned from off to on: a thread
/// that sees it change starts its count of panics in a row afresh.
static TURNED_ON: AtomicU64 = AtomicU64::new(0);
/// Whether active defrag turned itself off after panics, and has not been
/// turned on since (INFO `active_defrag_disabled_by_panics`).
static OFF_BY_PANICS: AtomicBool = AtomicBool::new(false);
/// Taken to turn active defrag on or off, so that a `CONFIG SET` and its
/// turning itself off do not cross: never by `enabled()`.
static SWITCH: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// One compaction at a time in the process: the slabs being emptied are the
/// process's, whatever store their values are in.
static ONE_AT_A_TIME: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// `activedefrag`.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// `activedefrag`. Turned from off to on, it starts afresh: whatever panics
/// there were before, the next pass is the first. Turned on while it is on,
/// nothing changes: a configuration loop that sends `CONFIG SET activedefrag
/// yes` again and again would otherwise keep a pass that always panics from
/// ever turning it off (#370).
pub fn set_enabled(on: bool) {
    let _switch = SWITCH.lock();
    let was = ENABLED.swap(on, Ordering::Relaxed);
    if on && !was {
        TURNED_ON.fetch_add(1, Ordering::Relaxed);
        OFF_BY_PANICS.store(false, Ordering::Relaxed);
    }
}

/// `active-defrag-ignore-bytes`.
pub fn ignore_bytes() -> u64 {
    IGNORE_BYTES.load(Ordering::Relaxed)
}

pub fn set_ignore_bytes(bytes: u64) {
    IGNORE_BYTES.store(bytes, Ordering::Relaxed);
}

/// `active-defrag-threshold-lower`, a percentage.
pub fn threshold_lower() -> u32 {
    THRESHOLD_LOWER.load(Ordering::Relaxed)
}

pub fn set_threshold_lower(percent: u32) {
    THRESHOLD_LOWER.store(percent, Ordering::Relaxed);
}

/// `active-defrag-cycle-max`, a percentage of one core: what a pass uses
/// at most, but for the one started right after a delete on a quiet server
/// while it stays quiet ([`QUIET_REST`]).
pub fn cycle_max() -> u32 {
    CYCLE_MAX.load(Ordering::Relaxed)
}

pub fn set_cycle_max(percent: u32) {
    CYCLE_MAX.store(percent.clamp(1, 100), Ordering::Relaxed);
}

/// `active-defrag-slab-waste-percent`: the free room inside the slabs, as a
/// percentage of them, over which a pass starts (0: never for this).
pub fn slab_waste_percent() -> u32 {
    SLAB_WASTE_PERCENT.load(Ordering::Relaxed)
}

pub fn set_slab_waste_percent(percent: u32) {
    SLAB_WASTE_PERCENT.store(percent.min(100), Ordering::Relaxed);
}

/// `active-defrag-slab-waste-bytes`: and over which, in bytes.
pub fn slab_waste_bytes() -> u64 {
    SLAB_WASTE_BYTES.load(Ordering::Relaxed)
}

pub fn set_slab_waste_bytes(bytes: u64) {
    SLAB_WASTE_BYTES.store(bytes, Ordering::Relaxed);
}

/// `active-defrag-full-slab-free-percent`: the share of a full slab's blocks
/// that must be free for a pass to empty it (0: full slabs are left alone).
pub fn full_slab_free_percent() -> u32 {
    FULL_SLAB_FREE_PERCENT.load(Ordering::Relaxed)
}

pub fn set_full_slab_free_percent(percent: u32) {
    FULL_SLAB_FREE_PERCENT.store(percent.min(100), Ordering::Relaxed);
}

/// INFO's `active_defrag_running`.
pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

/// Values moved (INFO `active_defrag_hits`).
pub fn hits() -> u64 {
    HITS.load(Ordering::Relaxed)
}

/// Values found in a slab being emptied but left there, because something
/// besides their key held them (INFO `active_defrag_misses`).
pub fn misses() -> u64 {
    MISSES.load(Ordering::Relaxed)
}

/// Passes that panicked (INFO `active_defrag_panics`).
pub fn panics() -> u64 {
    PANICS.load(Ordering::Relaxed)
}

/// Whether active defrag turned itself off after passes that kept panicking,
/// and has not been turned on since (INFO `active_defrag_disabled_by_panics`).
/// Not kept across a restart.
pub fn off_by_panics() -> bool {
    OFF_BY_PANICS.load(Ordering::Relaxed)
}

/// `CONFIG RESETSTAT`: the counts in INFO back to 0, as Redis resets its
/// `active_defrag_hits` and `_misses`. Whether active defrag turned itself
/// off is not a count, and stays.
pub fn reset_stats() {
    HITS.store(0, Ordering::Relaxed);
    MISSES.store(0, Ordering::Relaxed);
    PANICS.store(0, Ordering::Relaxed);
    PASSES.store(0, Ordering::Relaxed);
    SLABS_EMPTIED.store(0, Ordering::Relaxed);
}

/// Active defrag's lines of INFO memory.
pub fn info() -> String {
    format!(
        "active_defrag_running:{}\r\n\
         active_defrag_hits:{}\r\n\
         active_defrag_misses:{}\r\n\
         active_defrag_panics:{}\r\n\
         active_defrag_disabled_by_panics:{}\r\n\
         active_defrag_passes:{}\r\n\
         active_defrag_slabs_emptied:{}\r\n\
         active_defrag_last_pass_ms:{}\r\n",
        u8::from(running()),
        hits(),
        misses(),
        panics(),
        u8::from(off_by_panics()),
        PASSES.load(Ordering::Relaxed),
        SLABS_EMPTIED.load(Ordering::Relaxed),
        LAST_PASS_MS.load(Ordering::Relaxed),
    )
}

/// The settings a server starts with.
pub fn configure(config: &crate::config::Config) {
    set_enabled(config.activedefrag);
    set_ignore_bytes(config.active_defrag_ignore_bytes);
    set_threshold_lower(config.active_defrag_threshold_lower);
    set_cycle_max(config.active_defrag_cycle_max);
    set_slab_waste_percent(config.active_defrag_slab_waste_percent);
    set_slab_waste_bytes(config.active_defrag_slab_waste_bytes);
    set_full_slab_free_percent(config.active_defrag_full_slab_free_percent);
}

/// Which trigger found the slabs wasting enough to compact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trigger {
    /// `active-defrag-threshold-lower` and `active-defrag-ignore-bytes`.
    Ratio,
    /// `active-defrag-slab-waste-percent` and `active-defrag-slab-waste-bytes`.
    SlabWaste,
}

/// Which trigger the slabs' `fill` meets, at half of its thresholds if
/// `half`, the ratio trigger first; the slab-waste trigger only if
/// `slab_waste`. The ratio trigger: the waste is over `ignore` bytes and
/// `percent` per cent of what is in the slabs. The slab-waste trigger: over
/// its bytes, and its percentage of the slabs (0 is off).
fn wasting(fill: &value_slab::Fill, half: bool, slab_waste: bool) -> Option<Trigger> {
    let waste = fill.slab_bytes.saturating_sub(fill.live_bytes) as u64;
    let div = if half { 2 } else { 1 };
    let (ignore, percent) = (ignore_bytes() / div, threshold_lower() / div as u32);
    if waste > ignore && waste * 100 > fill.live_bytes as u64 * u64::from(percent) {
        return Some(Trigger::Ratio);
    }
    // The free blocks: not a slab's end that no block fits in, which no pass
    // gets back.
    let free = fill.free_bytes as u64;
    let (bytes, percent) = (slab_waste_bytes() / div, u64::from(slab_waste_percent()));
    if slab_waste
        && percent > 0
        && free > bytes
        && free * 100 * div > fill.slab_bytes as u64 * percent
    {
        return Some(Trigger::SlabWaste);
    }
    None
}

/// Whether a snapshot, an AOF rewrite or a backup is being written: the
/// values it holds cannot move, and the old values of what is written
/// meanwhile are freed once it is done.
fn snapshotting() -> bool {
    crate::stats::BGSAVE_IN_PROGRESS.load(Ordering::Acquire)
        || crate::aof::rewrite_in_progress()
        || crate::commands::backup::in_progress()
}

/// Start the thread that compacts `store`'s values.
pub fn spawn(store: Store) {
    std::thread::Builder::new()
        .name("kividb-defrag".into())
        .spawn_released(move || {
            let mut streak = Streak::new();
            let mut wait = TICK;
            loop {
                std::thread::sleep(wait);
                wait = step(&store, &mut streak);
            }
        })
        .expect("start the active defrag thread");
}

/// One defrag thread's passes in a row that panicked. Each thread has its
/// own: in a process with several stores (the in-process servers of tests),
/// another store's thread whose passes end does not start this one's count
/// afresh (#370). Turning active defrag on, which is the process's, does.
///
/// Also what the thread keeps between ticks to decide when a pass starts:
/// what was in the slabs at the last tick, and how long the slab-waste
/// trigger stays off.
struct Streak {
    in_a_row: u32,
    /// [`TURNED_ON`] when `in_a_row` was last started afresh.
    turned_on: u64,
    /// `value_slab_live_bytes` at the last tick, and how many ticks in a
    /// row it has moved by less than [`churning`] counts.
    live_before: Option<usize>,
    calm: u32,
    /// When the last tick was: the calm is counted a [`TICK`] at a time,
    /// whatever the looks between ticks ([`QUICK_LOOK`]).
    ticked: Option<Instant>,
    /// After a tick that saw what is in the slabs fall by more than a
    /// [`REFILL`]th of them (a delete), the least it has been since: a pass
    /// starts as soon as the server is quiet ([`QUIET_COMMANDS`]), without
    /// waiting for [`CALM_TICKS`], unless what is in the slabs has grown
    /// back by a [`REFILL`]th of them (a refill: the writes take the room
    /// themselves) or is still falling. None again once a pass starts, or
    /// the slabs waste too little for one.
    deleted: Option<usize>,
    /// What was in the slabs at the last look, if that look found the server
    /// quiet: a pass starts after a delete at the second quiet look in a
    /// row, what is in the slabs having fallen by less than a tenth of a
    /// [`REFILL`]th of them since, so that a delete the command count does
    /// not see (expiry, a few large `DEL`s) is not taken for its end.
    quiet_look: Option<usize>,
    /// A pass started right after a delete was cut short: no other starts
    /// so until [`CALM_TICKS`] calm ticks have been met once, so that
    /// cycles of delete, pause and refill get one such pass at most.
    quick_cut: bool,
    /// Whether the last pass was started right after a delete (tests).
    last_quick: bool,
    /// The commands the server had served at the last look, and where that
    /// count comes from, with whether anything holds the server busy
    /// besides (objects waiting to be freed in the background, a pause);
    /// tests have their own.
    commands_seen: Option<u64>,
    activity: fn() -> (u64, bool),
    /// Until when the slab-waste trigger is off, and how long it was off
    /// the last time (0: it got enough back since).
    waste_off_until: Option<Instant>,
    waste_off: Duration,
}

impl Streak {
    fn new() -> Self {
        Streak {
            in_a_row: 0,
            turned_on: TURNED_ON.load(Ordering::Relaxed),
            live_before: None,
            calm: 0,
            ticked: None,
            deleted: None,
            quiet_look: None,
            quick_cut: false,
            last_quick: false,
            commands_seen: None,
            activity: || {
                (
                    crate::stats::TOTAL_COMMANDS_PROCESSED.total(),
                    crate::lazyfree::pending_objects() > 0 || crate::pause::in_force(),
                )
            },
            waste_off_until: None,
            waste_off: Duration::ZERO,
        }
    }

    /// How long the thread sleeps before its next look: [`QUICK_LOOK`]
    /// while a delete waits for the server to go quiet, a [`TICK`]
    /// otherwise.
    fn next_look(&self) -> Duration {
        if self.deleted.is_some() {
            QUICK_LOOK
        } else {
            TICK
        }
    }

    /// Whether the slab-waste trigger may start a pass now.
    fn slab_waste_on(&self) -> bool {
        self.waste_off_until
            .is_none_or(|until| Instant::now() >= until)
    }

    /// A pass the slab-waste trigger started ended, getting `back` enough
    /// or not: the trigger is on again, or off for twice as long as before.
    fn waste_pass_ended(&mut self, enough: bool) {
        if enough {
            self.waste_off = Duration::ZERO;
            self.waste_off_until = None;
        } else {
            self.waste_off = (self.waste_off * 2).clamp(WASTE_BACKOFF, WASTE_BACKOFF_MAX);
            self.waste_off_until = Some(Instant::now() + self.waste_off);
        }
    }

    #[cfg(test)]
    fn in_a_row(&self) -> u32 {
        self.in_a_row
    }

    /// Count a pass that panicked, log it, and turn active defrag off after
    /// [`PANICS_TO_TURN_OFF`] in a row. Returns how long to wait before the
    /// next pass.
    fn panicked(&mut self, panic: &Panicked) -> Duration {
        PANICS.fetch_add(1, Ordering::Relaxed);
        let outcome = {
            let _switch = SWITCH.lock();
            let turned_on = TURNED_ON.load(Ordering::Relaxed);
            if turned_on != self.turned_on {
                self.turned_on = turned_on;
                self.in_a_row = 0;
            }
            self.in_a_row += 1;
            if !enabled() {
                // Turned off while the pass ran: then panics did not.
                Outcome::WasOff
            } else if self.in_a_row >= PANICS_TO_TURN_OFF {
                ENABLED.store(false, Ordering::Relaxed);
                OFF_BY_PANICS.store(true, Ordering::Relaxed);
                Outcome::TurnedOff
            } else {
                Outcome::Retry(backoff(self.in_a_row))
            }
        };
        log_error(report(panic, self.in_a_row, outcome));
        match outcome {
            Outcome::Retry(wait) => wait,
            Outcome::TurnedOff | Outcome::WasOff => TICK,
        }
    }
}

/// What came of a pass that panicked.
#[derive(Clone, Copy)]
enum Outcome {
    /// The next pass is after this wait.
    Retry(Duration),
    /// That was the last in a row: active defrag turned itself off.
    TurnedOff,
    /// Active defrag was turned off while the pass ran.
    WasOff,
}

/// A pass that panicked: where and with what, and whether the slabs it was
/// emptying were put back, or what putting them back panicked with.
struct Panicked {
    message: String,
    put_back: Result<(), String>,
}

/// How a tick panicked.
enum Failed {
    /// Putting back, at its start, the slabs an earlier panic left out: no
    /// pass ran, and none is counted.
    PuttingBack(String),
    /// A pass.
    Pass(Panicked),
}

/// The ERROR line of a pass that panicked, the `in_a_row`th in a row.
fn report(panic: &Panicked, in_a_row: u32, outcome: Outcome) -> String {
    let slabs = match &panic.put_back {
        Ok(()) => "Every value is intact and the slabs it was emptying are back in use".to_string(),
        Err(again) => format!(
            "Putting back the slabs it was emptying panicked too, {again}; those it did not \
             reach are put back at the next tick"
        ),
    };
    // "at src/...: message", or "with: message".
    let what = &panic.message;
    match outcome {
        Outcome::Retry(wait) => format!(
            "active defrag: a pass panicked {what}. {slabs}; the next pass is in {}s \
             ({in_a_row} in a row; active defrag turns itself off at {PANICS_TO_TURN_OFF})",
            wait.as_secs()
        ),
        Outcome::TurnedOff => format!(
            "active defrag turned itself off: {in_a_row} passes in a row panicked, the last \
             {what}. {slabs}. Turn it back on with CONFIG SET activedefrag yes"
        ),
        Outcome::WasOff => format!(
            "active defrag: a pass panicked {what}. {slabs}. Active defrag was turned off while \
             the pass ran: no pass runs until it is turned on again"
        ),
    }
}

/// What the thread does each time it wakes: a pass, if one is due. Returns
/// how long to sleep before the next.
fn step(store: &Store, streak: &mut Streak) -> Duration {
    match pass(store, streak) {
        Ok(false) => streak.next_look(),
        Ok(true) => {
            streak.in_a_row = 0;
            streak.next_look()
        }
        Err(Failed::PuttingBack(message)) => {
            log_error(format!(
                "active defrag: putting back the slabs a panic left out panicked {message}; no \
                 pass ran, and those it did not reach are put back at the next tick"
            ));
            TICK
        }
        Err(Failed::Pass(panic)) => streak.panicked(&panic),
    }
}

/// A pass of compaction, if active defrag is on, the slabs waste enough and
/// nothing says to wait (see the module's docs): whether one ran, or how it
/// panicked. A pass that panics leaves no slab being emptied, unless putting
/// them back panicked too, and `active_defrag_running` at 0.
fn pass(store: &Store, streak: &mut Streak) -> Result<bool, Failed> {
    // Held while a panic's slabs are put back too: another store's thread
    // would otherwise start a pass, and have its own put back with them.
    let _one = ONE_AT_A_TIME.lock();
    // Slabs a panic before this one could not put back (#370): first, and on
    // or off, so that none stays out of use while active defrag is off.
    // Nothing to do, and one lock taken, otherwise. The hook is put in here
    // too, where a panic is caught.
    let put_back = in_pass(|| {
        catch_unwind(|| {
            note_panic_locations();
            value_slab::finish_evacuation();
        })
    });
    if let Err(panic) = put_back {
        return Err(Failed::PuttingBack(described(panic.as_ref())));
    }
    let ran = in_pass(|| {
        catch_unwind(AssertUnwindSafe(|| {
            if !enabled() {
                streak.live_before = None;
                streak.ticked = None;
                streak.deleted = None;
                streak.quiet_look = None;
                streak.quick_cut = false;
                streak.commands_seen = None;
                return false;
            }
            let now = Instant::now();
            // Commands served since the last look: few, nothing waiting to
            // be freed in the background and no pause, is a quiet server.
            let (commands, held) = (streak.activity)();
            let served = streak
                .commands_seen
                .replace(commands)
                .map(|before| commands.abs_diff(before));
            let quiet = served.is_some_and(|served| served < QUIET_COMMANDS) && !held;
            if !quiet {
                streak.quiet_look = None;
            }
            // Tests that do not wait out refills step a tick at a time.
            let tick = !WAIT_FOR_REFILL.load(Ordering::Relaxed)
                || streak
                    .ticked
                    .is_none_or(|at| now.duration_since(at) + QUICK_LOOK / 2 >= TICK);
            // A look between ticks is for a delete waiting for quiet only:
            // while the server is busy it reads no more than the count.
            if !tick && !(streak.deleted.is_some() && quiet) {
                return false;
            }
            let fill = value_slab::fill();
            let within = fill.slab_bytes / REFILL;
            if tick {
                streak.ticked = Some(now);
                // A large delete, or its room being filled again: the
                // clients take the room themselves. Calm for [`CALM_TICKS`]
                // in a row first: a churn that comes in cycles a few seconds
                // apart would otherwise cut each pass short, the new slabs
                // it took kept.
                let before = streak.live_before;
                let churned = before
                    .is_none_or(|before| churning(before, fill.others_bytes, fill.slab_bytes));
                streak.calm = if churned {
                    0
                } else {
                    streak.calm.saturating_add(1)
                };
                if streak.calm >= CALM_TICKS {
                    streak.quick_cut = false;
                }
                if churned
                    && !streak.quick_cut
                    && before.is_some_and(|before| before > fill.others_bytes)
                {
                    let low = streak
                        .deleted
                        .map_or(fill.others_bytes, |low| low.min(fill.others_bytes));
                    streak.deleted = Some(low);
                }
                streak.live_before = Some(fill.others_bytes);
                SLABS_HIGH.fetch_max(fill.slab_bytes, Ordering::Relaxed);
            }
            // After a delete: refilled since (the writes take the room), or
            // still deleting (wait for its end), or done, the server quiet.
            let previous_look = streak.quiet_look.take();
            let after_delete = match streak.deleted {
                Some(low) if fill.others_bytes > low.saturating_add(within) => {
                    streak.deleted = None;
                    false
                }
                Some(low) if low > fill.others_bytes.saturating_add(within) => {
                    streak.deleted = Some(fill.others_bytes);
                    false
                }
                Some(low) => {
                    streak.deleted = Some(low.min(fill.others_bytes));
                    // The second quiet look in a row, with what is in the
                    // slabs all but still since the first: the delete is over.
                    let settled = previous_look.is_some_and(|previous| {
                        previous.saturating_sub(fill.others_bytes) < within / 10
                    });
                    if quiet {
                        streak.quiet_look = Some(fill.others_bytes);
                    }
                    quiet && settled && WAIT_FOR_REFILL.load(Ordering::Relaxed)
                }
                None => false,
            };
            let Some(trigger) = wasting(&fill, false, streak.slab_waste_on()) else {
                // Nothing worth a pass: the delete is not waited on.
                streak.deleted = None;
                streak.quiet_look = None;
                return false;
            };
            // The ratio trigger runs beside a snapshot, as it always has, so
            // that a server that saves all the time is still compacted; the
            // slab-waste one waits for the snapshot's old values to be freed,
            // at the thread's ticks: a delete is not waited on meanwhile.
            if trigger == Trigger::SlabWaste && snapshotting() {
                streak.deleted = None;
                streak.quiet_look = None;
                return false;
            }
            let calm_enough = !WAIT_FOR_REFILL.load(Ordering::Relaxed) || streak.calm >= CALM_TICKS;
            if !calm_enough && !after_delete {
                return false;
            }
            // Started by the delete alone, before the calm ticks: the one
            // pass that may run without rests.
            let quick = after_delete && !calm_enough;
            streak.deleted = None;
            streak.quiet_look = None;
            streak.last_quick = quick;
            let started = Instant::now();
            let got = compact(store, quick);
            PASSES.fetch_add(1, Ordering::Relaxed);
            LAST_PASS_MS.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
            // One that stopped before it looked for slabs says nothing either
            // way; one that a delete or a refill cut short got little back,
            // and the next waits for five calm ticks again: with clients
            // whose writes come and go in bursts, passes would otherwise be
            // cut and started again every tick.
            if trigger == Trigger::SlabWaste && got.planned > 0 {
                streak.waste_pass_ended(got.enough() && !got.cut);
            }
            if got.cut {
                streak.calm = 0;
                streak.quick_cut |= quick;
            }
            streak.live_before = Some(value_slab::fill().others_bytes);
            true
        }))
    });
    ran.map_err(|panic| {
        let message = described(panic.as_ref());
        // The pass let go of every lock it held as it unwound; what it left
        // is the slabs it chose, listed nowhere. Those this does not reach,
        // if it panics too, stay on the list for the next pass.
        let put_back = in_pass(|| catch_unwind(value_slab::finish_evacuation))
            .map(|_| ())
            .map_err(|again| described(again.as_ref()));
        RUNNING.store(false, Ordering::Relaxed);
        Failed::Pass(Panicked { message, put_back })
    })
}

thread_local! {
    /// Whether this thread is in a pass: a panic's place is noted only then.
    static IN_PASS: Cell<bool> = const { Cell::new(false) };
    /// Where the last panic in a pass on this thread happened.
    static PANIC_AT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `f`, with this thread marked as in a pass until it returns or unwinds.
fn in_pass<T>(f: impl FnOnce() -> T) -> T {
    struct Out;
    impl Drop for Out {
        fn drop(&mut self) {
            let _ = IN_PASS.try_with(|p| p.set(false));
        }
    }
    IN_PASS.with(|p| p.set(true));
    let _out = Out;
    f()
}

/// From the first pass on, panics note where they happened, for the ERROR
/// line (#370): the payload `catch_unwind` gives has only the message, and
/// where the panic was went only to stderr, never to `logfile`. The hook
/// before it still runs after, for every panic. A panic outside a pass
/// notes nothing.
fn note_panic_locations() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let next = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // `try_with`: a panic on a thread on its way out must not panic
            // again here.
            if IN_PASS.try_with(Cell::get).unwrap_or(false) {
                let at = info.location().map(|at| at.to_string());
                let _ = PANIC_AT.try_with(|p| *p.borrow_mut() = at);
            }
            next(info);
        }));
    });
}

/// A caught panic as the ERROR line gives it: where, when its place was
/// noted, and its message.
fn described(panic: &(dyn std::any::Any + Send)) -> String {
    let message = panic_message(panic);
    match PANIC_AT.with(|p| p.borrow_mut().take()) {
        Some(at) => format!("at {at}: {message}"),
        None => format!("with: {message}"),
    }
}

/// What a panic said: its message, if it was a string.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else {
        "a panic with no message".to_string()
    }
}

/// The wait after the `in_a_row`th pass in a row that panicked.
fn backoff(in_a_row: u32) -> Duration {
    let doublings = in_a_row.saturating_sub(1).min(16);
    BACKOFF.saturating_mul(1 << doublings).min(BACKOFF_MAX)
}

/// Log `line` at ERROR (and, for tests, keep it).
fn log_error(line: String) {
    crate::log_error!("{line}");
    #[cfg(test)]
    LOGGED.lock().push(line);
}

/// What a pass got back: the slabs it emptied, and the new ones it took for
/// the values it moved; how many sets of slabs it looked for, and whether a
/// delete or a refill cut it short.
#[derive(Default, Clone, Copy, Debug)]
struct Got {
    emptied: u64,
    fresh: u64,
    planned: u64,
    cut: bool,
}

impl Got {
    /// Whether it was worth the pass ([`LITTLE_BACK`]).
    fn enough(self) -> bool {
        let net = self.emptied.saturating_sub(self.fresh);
        net > 0 && net * LITTLE_BACK >= self.emptied
    }
}

/// Empty the sparsest slabs, a set at a time, until the waste is under half
/// the thresholds of both triggers, a set yields nothing, or a set run for
/// the slab-waste trigger alone gets little back. The caller holds
/// [`ONE_AT_A_TIME`]. `quick`: the pass started right after a delete on a
/// quiet server, which does not rest while the server stays quiet.
fn compact(store: &Store, quick: bool) -> Got {
    RUNNING.store(true, Ordering::Relaxed);
    let mut pacer = if quick {
        Pacer::unrested_while_quiet(server_held)
    } else {
        Pacer::default()
    };
    let mut got = Got::default();
    let mut live_before: Option<usize> = None;
    loop {
        if !enabled() {
            break;
        }
        let read_at = Instant::now();
        let fill = value_slab::fill();
        let read_took = read_at.elapsed();
        let Some(why) = wasting(&fill, true, true) else {
            break;
        };
        // Past the ratio trigger's half, not beside a snapshot.
        if why == Trigger::SlabWaste && snapshotting() {
            break;
        }
        // The clients deleting or refilling meanwhile: until they are done.
        if live_before.is_some_and(|before| churning(before, fill.others_bytes, fill.slab_bytes)) {
            got.cut = true;
            break;
        }
        live_before = Some(fill.others_bytes);
        // What may go into new slabs: what is moved takes that new room
        // before the slabs it left are given back.
        let budget = budget(fill.slab_bytes);
        // 100 % free is an empty slab, which is in no list: no full slab.
        let full = match full_slab_free_percent() {
            percent @ 1..=99 => percent * 10,
            _ => 0,
        };
        got.planned += 1;
        if value_slab::plan_evacuation_with_full(budget, full) == 0 {
            break;
        }
        // For tests: a pass that panics with its slabs chosen and nothing
        // moved yet.
        fault_point(Fault::AfterPlan);
        let regions = value_slab::regions_snapshot();
        crate::store::clean::leave_slabs(&regions);
        let fresh_before = value_slab::fresh_slabs_taken_here();
        let calm = Calm::new(&fill, read_took);
        // Counted here, not read from `active_defrag_hits`, which a
        // `CONFIG RESETSTAT` can set to 0 while the set runs (#370).
        let mut moved = 0u64;
        'all: for db in store.iter() {
            for shard in db.iter() {
                moved += compact_shard(shard, &regions, &mut pacer, &calm);
                if !enabled() || calm.broken() {
                    break 'all;
                }
            }
        }
        let round = Got {
            emptied: value_slab::finish_evacuation() as u64,
            fresh: value_slab::fresh_slabs_taken_here() - fresh_before,
            planned: 1,
            cut: calm.broken(),
        };
        SLABS_EMPTIED.fetch_add(round.emptied, Ordering::Relaxed);
        got.emptied += round.emptied;
        got.fresh += round.fresh;
        got.cut |= round.cut;
        // Past the ratio trigger's half, only while a round gets enough back.
        if moved == 0 || calm.broken() || (why == Trigger::SlabWaste && !round.enough()) {
            break;
        }
    }
    RUNNING.store(false, Ordering::Relaxed);
    got
}

/// The blocks a chunk's moves left behind, freed when this is dropped: with
/// the shard let go of, whether the pass goes on or unwinds. Each is a value
/// moved, counted then in `active_defrag_hits`, so that the moves of a chunk
/// a panic cut short are counted too (#370).
struct Leftovers(Vec<Leftover>);

impl Drop for Leftovers {
    fn drop(&mut self) {
        HITS.fetch_add(self.0.len() as u64, Ordering::Relaxed);
    }
}

/// Move the values of `shard` that are in slabs being emptied, [`BATCH`]
/// buckets at a time. Returns how many moved, early if active defrag is
/// switched off or the clients start a delete or a refill (`calm`).
fn compact_shard(shard: &Shard, regions: &[usize], pacer: &mut Pacer, calm: &Calm) -> u64 {
    let mut moved = 0u64;
    // A bucket index: entries keep their buckets while others come and go;
    // only a resize moves them, and then some are looked at twice or missed
    // until the next set, which is harmless. Where walking past the first
    // `at` entries again on every batch cost the whole shard each time.
    let mut at = 0usize;
    loop {
        let started = Instant::now();
        let looked;
        let buckets;
        // The buckets whose entry, or whose entry's string, is in a slab
        // being emptied. Looked at again under the write lock: the bucket
        // may hold another entry by then, which is checked the same way.
        let moving: Vec<usize> = {
            let map = shard.read();
            buckets = map.buckets();
            let end = (at + BATCH).min(buckets);
            looked = end.saturating_sub(at);
            map.evacuating_in(at, end, regions)
        };
        at += looked;
        let mut next = 0;
        while next < moving.len() {
            let chunk = &moving[next..(next + MOVES_PER_HOLD).min(moving.len())];
            // Its room is taken here: a push below cannot panic. Should a
            // panic come anyway, what it holds is dropped with the lock let
            // go, as below: each block is one its key no longer points to.
            let mut old = Leftovers(Vec::with_capacity(chunk.len()));
            {
                let mut map = shard.write();
                // At most MOVES_PER_HOLD copies, and MOVE_BYTES_PER_HOLD
                // bytes: blocks are up to `value_slab::MAX_BLOCK`.
                let mut bytes = 0;
                for (i, &index) in chunk.iter().enumerate() {
                    if bytes >= MOVE_BYTES_PER_HOLD {
                        break;
                    }
                    next += 1;
                    if let Some(&ahead) = chunk.get(i + 1) {
                        map.prefetch_bucket(ahead);
                    }
                    match map.relocate_at(index, regions) {
                        Relocated::Moved(was) => {
                            bytes += was.bytes();
                            old.0.push(was)
                        }
                        Relocated::Held => {
                            MISSES.fetch_add(1, Ordering::Relaxed);
                        }
                        Relocated::Stays => {}
                    }
                }
                // For tests: a pass that panics here, the shard held for
                // writing and the blocks just left not yet freed.
                fault_point(Fault::AfterChunk);
                // This thread takes the shard again at once, for the next
                // hold or the next batch, and without a sleep between
                // batches until a quantum is worked (#240): a client parked
                // waiting for the shard is handed it, where a plain unlock
                // let this thread take it back first, over and over for the
                // quantum.
                map.unlock_fair();
            }
            // Counted and freed with the shard unlocked: a slab that empties
            // is given back to the kernel, a system call.
            moved += old.0.len() as u64;
            drop(old);
        }
        if let Some(rest) = pacer.worked(started.elapsed(), cycle_max()) {
            if pacer.rests() {
                std::thread::sleep(rest);
            }
            // Switched off while asleep: the rest of the shard can wait.
            if !enabled() {
                return moved;
            }
        }
        if at >= buckets || calm.broken() {
            return moved;
        }
    }
}

/// How long the thread has worked since it last slept, and the rest it owes
/// for that work: `active-defrag-cycle-max` per cent of one core means
/// `100 - cap` units of rest for every `cap` of work. Each batch's rest is
/// worked out at the cap of its time, as when the thread slept after each.
#[derive(Default)]
struct Pacer {
    worked: Duration,
    owed: Duration,
    /// For the pass started right after a delete on a quiet server only:
    /// its rests are skipped while the server stays quiet.
    unrested: Option<Quiet>,
}

/// Whether the server has been quiet for [`QUIET_REST`]: no command served,
/// no snapshot, AOF rewrite or backup running, no pause holding clients.
struct Quiet {
    /// The commands served so far, and whether something holds the server
    /// busy besides; tests have their own.
    watch: fn() -> (u64, bool),
    /// The commands served when the count last moved, and since when it
    /// has not.
    still: Option<(u64, Instant)>,
}

impl Quiet {
    fn quiet(&mut self) -> bool {
        let (served, held) = (self.watch)();
        if held {
            self.still = None;
            return false;
        }
        match self.still {
            Some((seen, since)) if seen == served => since.elapsed() >= QUIET_REST,
            _ => {
                self.still = Some((served, Instant::now()));
                false
            }
        }
    }
}

/// The server's commands served, and whether a snapshot, an AOF rewrite or
/// a backup runs or a pause holds clients: what [`Quiet`] watches.
fn server_held() -> (u64, bool) {
    (
        crate::stats::TOTAL_COMMANDS_PROCESSED.total(),
        snapshotting() || crate::pause::in_force(),
    )
}

impl Pacer {
    /// Count `busy` more work at `cap` per cent. Returns the rest to take
    /// now, once [`QUANTUM`] of work is done; it is then owed no more. A
    /// sleep that overshoots is not made up for: the cap is the most the
    /// thread uses, and overshooting only leaves it under.
    fn worked(&mut self, busy: Duration, cap: u32) -> Option<Duration> {
        let cap = cap.clamp(1, 100);
        self.worked = self.worked.saturating_add(busy);
        self.owed = self
            .owed
            .saturating_add(busy.saturating_mul(100 - cap) / cap);
        if self.worked < QUANTUM {
            return None;
        }
        self.worked = Duration::ZERO;
        Some(std::mem::take(&mut self.owed)).filter(|rest| !rest.is_zero())
    }

    /// The pacer of the pass started right after a delete on a quiet
    /// server, `watch` saying what the server is doing.
    fn unrested_while_quiet(watch: fn() -> (u64, bool)) -> Self {
        Pacer {
            unrested: Some(Quiet { watch, still: None }),
            ..Pacer::default()
        }
    }

    /// Whether to take the rest owed: always, but in the pass started right
    /// after a delete while the server stays quiet. Asked once a quantum,
    /// when a rest is owed.
    fn rests(&mut self) -> bool {
        self.unrested.as_mut().is_none_or(|quiet| !quiet.quiet())
    }
}

#[cfg(test)]
mod trigger_tests {
    //! When a pass starts and goes on (#240): the two triggers, the back-off
    //! of the slab-waste one, and what counts as a delete or its refill.
    use super::*;

    const MIB: usize = 1 << 20;

    fn fill(slab_mib: usize, live_mib: usize) -> value_slab::Fill {
        value_slab::Fill {
            slab_bytes: slab_mib * MIB,
            live_bytes: live_mib * MIB,
            full_free_bytes: 0,
            // All of the room in free blocks, no slab's end left over.
            free_bytes: (slab_mib - live_mib) * MIB,
            others_bytes: live_mib * MIB,
        }
    }

    #[test]
    fn either_trigger_starts_a_pass_at_its_defaults() {
        // The settings are the process's: as the other tests here.
        let _one = value_slab::EVACUATION_TESTS.lock();
        configure(&crate::config::Config::default());
        // 9 % of the slabs free (9.9 % of what is in them): neither.
        assert_eq!(wasting(&fill(1000, 910), false, true), None);
        // 12 %: the slab-waste trigger; the ratio one wants 20 % of what is in them.
        assert_eq!(
            wasting(&fill(1000, 880), false, true),
            Some(Trigger::SlabWaste)
        );
        assert_eq!(wasting(&fill(1000, 880), false, false), None);
        assert_eq!(wasting(&fill(1000, 800), false, true), Some(Trigger::Ratio));
        // Small: over 16 MiB and 10 % starts it, under 64 MiB the ratio one does not.
        assert_eq!(
            wasting(&fill(100, 80), false, true),
            Some(Trigger::SlabWaste)
        );
        assert_eq!(wasting(&fill(50, 40), false, true), None);
        // A pass goes on to half of either.
        assert_eq!(wasting(&fill(1000, 940), false, true), None);
        assert_eq!(
            wasting(&fill(1000, 940), true, true),
            Some(Trigger::SlabWaste)
        );
        assert_eq!(wasting(&fill(1000, 960), true, true), None);
        // 0 turns the slab-waste trigger off, at half too.
        set_slab_waste_percent(0);
        assert_eq!(wasting(&fill(1000, 880), false, true), None);
        assert_eq!(wasting(&fill(1000, 940), true, true), None);
        configure(&crate::config::Config::default());
    }

    #[test]
    fn a_pass_that_gets_little_back_turns_the_slab_waste_trigger_off_for_longer_each_time() {
        assert!(
            Got {
                emptied: 32,
                fresh: 28,
                planned: 1,
                cut: false
            }
            .enough()
        );
        assert!(
            Got {
                emptied: 64,
                fresh: 62,
                planned: 1,
                cut: false
            }
            .enough()
        );
        assert!(
            !Got {
                emptied: 100,
                fresh: 99,
                planned: 1,
                cut: false
            }
            .enough()
        );
        assert!(
            !Got {
                emptied: 10,
                fresh: 12,
                planned: 1,
                cut: false
            }
            .enough()
        );
        assert!(!Got::default().enough());
        let mut streak = Streak::new();
        assert!(streak.slab_waste_on());
        let mut offs = Vec::new();
        for _ in 0..7 {
            streak.waste_pass_ended(false);
            assert!(!streak.slab_waste_on());
            offs.push(streak.waste_off.as_secs());
        }
        assert_eq!(offs, [10, 20, 40, 60, 60, 60, 60]);
        streak.waste_pass_ended(true);
        assert!(streak.slab_waste_on());
        streak.waste_pass_ended(false);
        assert_eq!(streak.waste_off, WASTE_BACKOFF);
    }

    #[test]
    fn a_round_takes_a_128th_of_the_slabs_or_what_is_left_below_their_high_mark() {
        // Passes of other tests move the mark.
        let _one = value_slab::EVACUATION_TESTS.lock();
        let high = SLABS_HIGH.swap(0, Ordering::Relaxed);
        assert_eq!(budget(64 * MIB), MIB);
        assert_eq!(budget(1024 * MIB), 8 * MIB);
        // 100 MiB below the mark: that much.
        SLABS_HIGH.store(1100 * MIB, Ordering::Relaxed);
        assert_eq!(budget(1000 * MIB), 100 * MIB);
        // Far below it: an eighth at most.
        SLABS_HIGH.store(1900 * MIB, Ordering::Relaxed);
        assert_eq!(budget(1000 * MIB), 125 * MIB);
        // Under half of it (a FLUSHALL): the mark comes down.
        SLABS_HIGH.store(3000 * MIB, Ordering::Relaxed);
        assert_eq!(budget(1000 * MIB), 1000 * MIB / 128);
        assert_eq!(SLABS_HIGH.load(Ordering::Relaxed), 1000 * MIB);
        // Above it: the mark follows.
        assert_eq!(budget(4000 * MIB), 4000 * MIB / 128);
        assert_eq!(SLABS_HIGH.load(Ordering::Relaxed), 4000 * MIB);
        SLABS_HIGH.fetch_max(high, Ordering::Relaxed);
    }

    #[test]
    fn a_delete_or_its_refill_is_a_change_of_a_32nd_of_the_slabs_either_way() {
        // Other tests turn the wait off while they hold this.
        let _one = value_slab::EVACUATION_TESTS.lock();
        let slabs = 1024 * MIB;
        assert!(!churning(500 * MIB, 532 * MIB, slabs));
        assert!(churning(500 * MIB, 533 * MIB, slabs));
        assert!(churning(533 * MIB, 500 * MIB, slabs));
        assert!(!churning(500 * MIB, 470 * MIB, slabs));
    }
}

#[cfg(test)]
mod pacer_tests {
    use super::*;

    const US: Duration = Duration::from_micros(1);

    /// The rest the thread slept after each batch before #240.
    fn per_batch(busy: Duration, cap: u32) -> Duration {
        let cap = cap.clamp(1, 100);
        busy * (100 - cap) / cap
    }

    #[test]
    fn it_rests_as_long_in_all_as_after_every_batch() {
        // Batches of every length from 0 to 400 us, at caps from 1 to 100.
        for cap in [1, 2, 10, 25, 50, 99, 100] {
            let mut pacer = Pacer::default();
            let (mut slept, mut owed_before) = (Duration::ZERO, Duration::ZERO);
            for i in 0..10_000u64 {
                let busy = US * (i * 7919 % 401) as u32;
                owed_before += per_batch(busy, cap);
                if let Some(rest) = pacer.worked(busy, cap) {
                    slept += rest;
                }
            }
            // What is still owed is under one quantum's worth.
            let left = owed_before - slept;
            assert_eq!(left, pacer.owed, "cap {cap}");
            assert!(
                left <= per_batch(QUANTUM + 400 * US, cap),
                "cap {cap}: {left:?} left"
            );
        }
    }

    #[test]
    fn it_works_no_longer_than_a_quantum_and_a_batch_between_sleeps() {
        let mut pacer = Pacer::default();
        let (mut run, mut longest) = (Duration::ZERO, Duration::ZERO);
        for i in 0..10_000u64 {
            let busy = US * (i * 104_729 % 300) as u32;
            run += busy;
            longest = longest.max(run);
            if pacer.worked(busy, 10).is_some() {
                run = Duration::ZERO;
            }
        }
        assert!(longest < QUANTUM + 300 * US, "{longest:?} without a sleep");
    }

    #[test]
    fn a_quantum_of_work_owes_its_rest_at_the_cap() {
        let mut pacer = Pacer::default();
        // 10%: nine times the work; 1%: 99 times; the most a cap of 1 makes
        // the thread wait between two quanta is under 100 ms.
        assert_eq!(pacer.worked(QUANTUM, 10), Some(9 * QUANTUM));
        assert_eq!(pacer.worked(QUANTUM, 1), Some(99 * QUANTUM));
        assert_eq!(pacer.worked(QUANTUM, 50), Some(QUANTUM));
        // At 100 (and above, clamped) nothing is owed, and nothing slept.
        assert_eq!(pacer.worked(QUANTUM, 100), None);
        assert_eq!(pacer.worked(QUANTUM, 1000), None);
        // A cap of 0 is taken as 1, not a division by zero.
        assert_eq!(pacer.worked(QUANTUM, 0), Some(99 * QUANTUM));
    }

    /// What the pacer of a pass started right after a delete sees, as the
    /// tests set it.
    static WATCHED: AtomicU64 = AtomicU64::new(0);
    static HELD: AtomicBool = AtomicBool::new(false);

    fn watched() -> (u64, bool) {
        (
            WATCHED.load(Ordering::Relaxed),
            HELD.load(Ordering::Relaxed),
        )
    }

    /// An ordinary pass (the ratio trigger, the slab-waste trigger after the
    /// calm ticks) rests at the cap on a server that serves nothing; the
    /// pass started right after a delete rests while commands come or a
    /// snapshot runs, and not once the server has been quiet for
    /// [`QUIET_REST`].
    #[test]
    fn only_the_pass_after_a_delete_skips_its_rests_and_only_while_quiet() {
        let mut ordinary = Pacer::default();
        for _ in 0..3 {
            assert!(ordinary.worked(QUANTUM, 10).is_some());
            assert!(ordinary.rests());
            std::thread::sleep(QUIET_REST + Duration::from_millis(5));
        }
        HELD.store(false, Ordering::Relaxed);
        let mut quick = Pacer::unrested_while_quiet(watched);
        // Not known quiet yet: it rests.
        assert!(quick.rests());
        std::thread::sleep(QUIET_REST + Duration::from_millis(5));
        assert!(!quick.rests(), "rested on a quiet server");
        // A command: it rests from the next quantum.
        WATCHED.fetch_add(1, Ordering::Relaxed);
        assert!(quick.rests(), "no rest once a command came");
        std::thread::sleep(QUIET_REST + Duration::from_millis(5));
        assert!(!quick.rests());
        // A snapshot (or a pause): it rests while it runs, however quiet.
        HELD.store(true, Ordering::Relaxed);
        assert!(quick.rests(), "no rest while a snapshot runs");
        std::thread::sleep(QUIET_REST + Duration::from_millis(5));
        assert!(quick.rests(), "no rest while a snapshot runs");
        HELD.store(false, Ordering::Relaxed);
        assert!(quick.rests());
        std::thread::sleep(QUIET_REST + Duration::from_millis(5));
        assert!(!quick.rests());
    }

    /// A command every 25 to 50 ms during the pass started right after a
    /// delete: it rests for the [`QUIET_REST`] after each command, and runs
    /// without rests for the rest of the gap (5 to 30 ms). The workers then
    /// serve one command in 25 to 50 ms, which a quantum of work (100 us)
    /// and its rest do not hold up.
    #[test]
    fn at_a_command_every_25_to_50_ms_it_rests_after_each() {
        // Its own count: the test above moves the other one.
        static COMMANDS: AtomicU64 = AtomicU64::new(0);
        let mut quick = Pacer::unrested_while_quiet(|| (COMMANDS.load(Ordering::Relaxed), false));
        for gap in [25u64, 50, 30, 45] {
            COMMANDS.fetch_add(1, Ordering::Relaxed);
            assert!(quick.rests(), "no rest right after a command");
            std::thread::sleep(Duration::from_millis(gap));
            assert!(!quick.rests(), "rested {gap} ms after the last command");
        }
    }

    #[test]
    fn short_batches_sleep_once_a_quantum_not_once_each() {
        // An empty shard's batch: a lock taken and let go, well under a
        // microsecond. A thousand of them sleep once a quantum of them.
        let mut pacer = Pacer::default();
        let sleeps = (0..1000)
            .filter(|_| pacer.worked(Duration::from_nanos(500), 10).is_some())
            .count();
        assert_eq!(sleeps as u128, 1000 * 500 / QUANTUM.as_nanos());
        // Work of no length owes no rest, and never wakes the thread.
        let mut pacer = Pacer::default();
        assert!((0..100_000).all(|_| pacer.worked(Duration::ZERO, 10).is_none()));
        // 128-bucket batches of 25 us (1 KB values, caches warm): one sleep
        // a quantum of them where there was one per batch.
        let mut pacer = Pacer::default();
        let sleeps = (0..18_304)
            .filter(|_| pacer.worked(25 * US, 10).is_some())
            .count();
        let per_sleep = (QUANTUM.as_micros() / 25) as usize;
        assert_eq!(sleeps, 18_304 / per_sleep);
    }

    #[test]
    fn each_batch_rests_at_the_cap_of_its_time() {
        // The cap changed (CONFIG SET) halfway through a quantum.
        let mut pacer = Pacer::default();
        assert_eq!(pacer.worked(QUANTUM / 2, 10), None);
        assert_eq!(
            pacer.worked(QUANTUM / 2, 50),
            Some(per_batch(QUANTUM / 2, 10) + per_batch(QUANTUM / 2, 50))
        );
    }

    #[test]
    fn nothing_owed_carries_over_a_sleep_and_nothing_overflows() {
        let mut pacer = Pacer::default();
        assert!(pacer.worked(5 * QUANTUM, 10).is_some());
        assert_eq!((pacer.worked, pacer.owed), (Duration::ZERO, Duration::ZERO));
        // A batch that took absurdly long (a stalled thread) saturates
        // instead of panicking on overflow.
        let mut pacer = Pacer::default();
        assert_eq!(pacer.worked(Duration::MAX, 1), Some(Duration::MAX));
        assert!(pacer.worked(Duration::MAX, 10).is_some());
    }
}

/// Where a test can make a pass panic ([`fault_point`]).
#[derive(Clone, Copy)]
enum Fault {
    /// In [`compact`], once a set of slabs is chosen.
    AfterPlan,
    /// In [`compact_shard`], with a shard held for writing, once a chunk is
    /// moved.
    AfterChunk,
}

/// For tests: how many of the next passes panic at each [`Fault`].
#[cfg(test)]
static FAULTS_AFTER_PLAN: AtomicU32 = AtomicU32::new(0);
#[cfg(test)]
static FAULTS_AFTER_CHUNK: AtomicU32 = AtomicU32::new(0);
/// For tests: a fault turns active defrag off before it panics, as a
/// `CONFIG SET activedefrag no` while the pass runs would.
#[cfg(test)]
static FAULT_TURNS_OFF: AtomicBool = AtomicBool::new(false);
/// For tests: the ERROR lines logged.
#[cfg(test)]
static LOGGED: parking_lot::Mutex<Vec<String>> = parking_lot::Mutex::new(Vec::new());

#[cfg(test)]
fn fault_point(at: Fault) {
    let faults = match at {
        Fault::AfterPlan => &FAULTS_AFTER_PLAN,
        Fault::AfterChunk => &FAULTS_AFTER_CHUNK,
    };
    if faults.load(Ordering::Relaxed) > 0 {
        faults.fetch_sub(1, Ordering::Relaxed);
        if FAULT_TURNS_OFF.load(Ordering::Relaxed) {
            set_enabled(false);
        }
        panic!("injected fault in an active defrag pass");
    }
}

#[cfg(not(test))]
#[inline(always)]
fn fault_point(_: Fault) {}

#[cfg(test)]
mod tests {
    //! A pass that panics (#358, #370), made to at a [`Fault`]. The thread's
    //! [`step`] is called here, on the test's thread, as the thread would.
    //! These hold `value_slab::EVACUATION_TESTS`: the slabs are the
    //! process's, and so are the settings.

    use super::*;
    use crate::store::{ValueRef, Written, new_store, shard_index};
    use std::sync::Arc;

    /// What a test here holds, with the settings that make any waste worth
    /// a pass, no rest between batches, and active defrag just turned on;
    /// dropped, the defaults are back.
    struct Setup {
        _one: parking_lot::MutexGuard<'static, ()>,
    }

    impl Setup {
        fn new() -> Self {
            let one = value_slab::EVACUATION_TESTS.lock();
            clear_faults();
            set_ignore_bytes(0);
            set_threshold_lower(0);
            set_cycle_max(100);
            set_enabled(false);
            set_enabled(true);
            WAIT_FOR_REFILL.store(false, Ordering::Relaxed);
            LOGGED.lock().clear();
            Setup { _one: one }
        }
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            clear_faults();
            configure(&crate::config::Config::default());
            WAIT_FOR_REFILL.store(true, Ordering::Relaxed);
        }
    }

    fn clear_faults() {
        FAULTS_AFTER_PLAN.store(0, Ordering::Relaxed);
        FAULTS_AFTER_CHUNK.store(0, Ordering::Relaxed);
        FAULT_TURNS_OFF.store(false, Ordering::Relaxed);
        CUT_ROUNDS.store(false, Ordering::Relaxed);
        value_slab::FAULTS_IN_FINISH.store(0, Ordering::Relaxed);
    }

    /// The ERROR lines logged since the last call.
    fn logged() -> Vec<String> {
        std::mem::take(&mut *LOGGED.lock())
    }

    /// The keys and values a test's store holds.
    struct Data {
        keys: usize,
        key: fn(usize) -> String,
        value: fn(usize) -> Vec<u8>,
    }

    /// 100-byte strings, kept in their keys' entries: the entries move.
    const INLINE: Data = Data {
        keys: 40_000,
        key: |i| format!("k:{i}"),
        value: |i| format!("{i:0>100}").into_bytes(),
    };

    /// 1,000-byte strings of their own (`SharedBytes`) under keys too long
    /// for their entries to be in a slab: only the strings move, and leave
    /// `Leftover::Bytes`.
    const OWN_BYTES: Data = Data {
        keys: 4_000,
        key: |i| format!("{i:0>w$}", w = value_slab::MAX_BLOCK + 100),
        value: |i| format!("{i:0>1000}").into_bytes(),
    };

    /// Whether key `i` is one of the eighth kept: a fixed pattern that looks
    /// random, so that every slab keeps about an eighth.
    fn kept(i: usize) -> bool {
        (i.wrapping_mul(2654435761) >> 7).is_multiple_of(8)
    }

    /// A store of `data`, made on a thread that has ended, so that nobody
    /// owns their slabs, with all but an eighth deleted: the slabs they are
    /// in are an eighth full, sparser than nearly any other.
    fn sparse_store(data: &'static Data) -> Store {
        let store = new_store(1);
        let filling = Arc::clone(&store);
        crate::cpus::spawn(move || {
            let db = &filling[0];
            for i in 0..data.keys {
                let key = (data.key)(i);
                let shard = &db[shard_index(db.len(), &key)];
                let was = shard
                    .write()
                    .insert_str_expiring(&key, (data.value)(i), None);
                assert!(was.is_none());
            }
        })
        .join()
        .unwrap();
        let db = &store[0];
        for i in (0..data.keys).filter(|&i| !kept(i)) {
            let key = (data.key)(i);
            let taken = db[shard_index(db.len(), &key)].write().remove(&key);
            assert!(taken.is_some());
        }
        store
    }

    /// Every kept key reads back its value, byte for byte, and no other key
    /// is there.
    fn check(store: &Store, data: &Data) {
        let db = &store[0];
        for i in 0..data.keys {
            let key = (data.key)(i);
            let map = db[shard_index(db.len(), &key)].read();
            match map.get(&key) {
                Some(ValueRef::String(s)) if kept(i) => {
                    assert_eq!(s.as_bytes(), (data.value)(i).as_slice(), "key {i}");
                }
                None if !kept(i) => {}
                Some(_) => panic!("key {i} is there, or not a string (kept: {})", kept(i)),
                None => panic!("key {i} is gone"),
            }
        }
        let keys: usize = db.iter().map(|shard| shard.read().len()).sum();
        assert_eq!(keys, (0..data.keys).filter(|&i| kept(i)).count());
    }

    /// Where each kept value's bytes are.
    fn places(store: &Store, data: &Data) -> Vec<usize> {
        let db = &store[0];
        (0..data.keys)
            .filter(|&i| kept(i))
            .map(|i| {
                let key = (data.key)(i);
                let map = db[shard_index(db.len(), &key)].read();
                let Some(ValueRef::String(s)) = map.get(&key) else {
                    panic!("key {i} is gone");
                };
                s.as_bytes().as_ptr() as usize
            })
            .collect()
    }

    /// How many slabs the kept values are in.
    fn slabs(store: &Store, data: &Data) -> usize {
        let mut slabs: Vec<usize> = places(store, data)
            .into_iter()
            .map(|at| at / value_slab::SLAB)
            .collect();
        slabs.sort_unstable();
        slabs.dedup();
        slabs.len()
    }

    /// How many of the values at `before` are somewhere else now.
    fn moved(before: &[usize], store: &Store, data: &Data) -> u64 {
        let now = places(store, data);
        before.iter().zip(&now).filter(|(a, b)| a != b).count() as u64
    }

    /// Whether a value of `store` is in a slab still being emptied.
    fn any_evacuating(store: &Store) -> bool {
        let regions = value_slab::regions_snapshot();
        store[0].iter().any(|shard| {
            let map = shard.read();
            (0..map.buckets()).any(|i| map.evacuating_at(i, &regions))
        })
    }

    /// [`step`], once, whose panic, had one got out of it, would have ended
    /// the thread.
    fn step_once(store: &Store, streak: &mut Streak) -> Duration {
        catch_unwind(AssertUnwindSafe(|| step(store, streak))).unwrap_or_else(|_| {
            panic!("the panic got out of the pass: it would have ended the active defrag thread")
        })
    }

    /// [`step_once`], after which no pass runs and no slab is being
    /// emptied, whatever the pass did.
    fn stepped(store: &Store, streak: &mut Streak) -> Duration {
        let wait = step_once(store, streak);
        assert!(!running(), "active_defrag_running stays 1 after the pass");
        assert_eq!(
            value_slab::evacuating_slabs(),
            0,
            "slabs left being emptied after the pass"
        );
        wait
    }

    /// A pass that panics after a chunk of moves, on `data`: the slabs come
    /// back, every value is intact, the moves are counted, the line says
    /// where it panicked, and the next pass compacts.
    fn a_pass_that_panics_after_a_chunk(data: &'static Data) {
        let _setup = Setup::new();
        let store = sparse_store(data);
        let mut streak = Streak::new();
        let before = slabs(&store, data);
        let places_before = places(&store, data);
        let panics_before = panics();
        let hits_before = hits();

        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        assert_eq!(stepped(&store, &mut streak), BACKOFF);
        assert_eq!(
            FAULTS_AFTER_CHUNK.load(Ordering::Relaxed),
            0,
            "no pass reached the fault"
        );
        assert_eq!(panics() - panics_before, 1);
        assert_eq!(streak.in_a_row(), 1);
        assert!(enabled() && !off_by_panics());
        assert!(!any_evacuating(&store));
        check(&store, data);
        // The chunk that panicked moved values, and they are counted.
        let moved = moved(&places_before, &store, data);
        assert!(moved > 0, "the chunk that panicked moved nothing");
        assert_eq!(
            hits() - hits_before,
            moved,
            "moves of the chunk that panicked not counted"
        );
        let lines = logged();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("injected fault"), "{}", lines[0]);
        assert!(
            lines[0].contains("src/compaction.rs:"),
            "no place in: {}",
            lines[0]
        );
        assert!(lines[0].contains("are back in use"), "{}", lines[0]);

        // The slabs are listed again: the next pass empties them.
        let hits_before = hits();
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert_eq!(streak.in_a_row(), 0);
        assert!(hits() > hits_before, "nothing moved after the panic");
        let after = slabs(&store, data);
        assert!(
            after * 2 < before,
            "the kept values are in {after} slabs, after {before}"
        );
        check(&store, data);
        assert_eq!(panics() - panics_before, 1);
    }

    #[test]
    fn a_pass_that_panics_puts_its_slabs_back_and_the_next_one_compacts() {
        a_pass_that_panics_after_a_chunk(&INLINE);
    }

    #[test]
    fn a_pass_that_panics_moving_strings_of_their_own_frees_only_what_they_left() {
        a_pass_that_panics_after_a_chunk(&OWN_BYTES);
    }

    #[test]
    fn a_pass_that_panics_once_its_slabs_are_chosen_puts_them_all_back() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();
        let before = slabs(&store, &INLINE);
        let hits_before = hits();

        FAULTS_AFTER_PLAN.store(1, Ordering::Relaxed);
        assert_eq!(stepped(&store, &mut streak), BACKOFF);
        assert_eq!(
            FAULTS_AFTER_PLAN.load(Ordering::Relaxed),
            0,
            "no pass reached the fault"
        );
        assert_eq!(hits(), hits_before, "something moved before the fault");
        assert!(!any_evacuating(&store));
        check(&store, &INLINE);

        assert_eq!(stepped(&store, &mut streak), TICK);
        assert!(slabs(&store, &INLINE) * 2 < before);
        check(&store, &INLINE);
    }

    #[test]
    fn a_put_back_that_panics_too_says_so_and_the_next_tick_puts_the_rest_back() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();

        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        value_slab::FAULTS_IN_FINISH.store(1, Ordering::Relaxed);
        assert_eq!(step_once(&store, &mut streak), BACKOFF);
        assert_eq!(value_slab::FAULTS_IN_FINISH.load(Ordering::Relaxed), 0);
        assert!(!running());
        let left = value_slab::evacuating_slabs();
        assert!(
            left > 0,
            "putting back stopped at its first slab, and none is left out"
        );
        let lines = logged();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("panicked too"), "{}", lines[0]);
        assert!(!lines[0].contains("are back in use"), "{}", lines[0]);
        assert!(
            lines[0].contains("src/value_slab.rs:"),
            "no place in: {}",
            lines[0]
        );
        check(&store, &INLINE);

        // Off: no pass runs, but the next tick puts the rest back.
        set_enabled(false);
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert!(!any_evacuating(&store));
        check(&store, &INLINE);
    }

    #[test]
    fn a_put_back_at_the_start_of_a_tick_that_panics_is_no_pass_and_says_so() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();

        // Slabs left out: a pass panics, and so does putting back.
        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        value_slab::FAULTS_IN_FINISH.store(1, Ordering::Relaxed);
        assert_eq!(step_once(&store, &mut streak), BACKOFF);
        let left = value_slab::evacuating_slabs();
        assert!(left >= 2, "{left} slabs left out");
        logged();

        // Off; the next tick's putting back panics after one slab.
        set_enabled(false);
        let panics_before = panics();
        value_slab::FAULTS_IN_FINISH.store(1, Ordering::Relaxed);
        assert_eq!(step_once(&store, &mut streak), TICK);
        assert_eq!(value_slab::FAULTS_IN_FINISH.load(Ordering::Relaxed), 0);
        assert_eq!(panics(), panics_before, "counted as a pass that panicked");
        assert_eq!(streak.in_a_row(), 1);
        assert_eq!(value_slab::evacuating_slabs(), left - 1);
        let lines = logged();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("no pass ran"), "{}", lines[0]);
        assert!(!lines[0].contains("a pass panicked"), "{}", lines[0]);
        assert!(!lines[0].contains("turned off while"), "{}", lines[0]);
        assert!(
            lines[0].contains("src/value_slab.rs:"),
            "no place in: {}",
            lines[0]
        );

        // The tick after puts back the rest.
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert!(!any_evacuating(&store));
        check(&store, &INLINE);
    }

    #[test]
    fn a_thread_is_out_of_its_pass_once_the_pass_unwinds() {
        let unwound = catch_unwind(|| in_pass(|| panic!("in a pass")));
        assert!(unwound.is_err());
        assert!(!IN_PASS.with(Cell::get), "still marked as in a pass");
        PANIC_AT.with(|p| p.borrow_mut().take());
    }

    #[test]
    fn passes_that_keep_panicking_turn_active_defrag_off_until_it_is_turned_on() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();
        let panics_before = panics();

        FAULTS_AFTER_CHUNK.store(PANICS_TO_TURN_OFF, Ordering::Relaxed);
        let waits: Vec<Duration> = (0..PANICS_TO_TURN_OFF)
            .map(|_| stepped(&store, &mut streak))
            .collect();
        assert_eq!(
            FAULTS_AFTER_CHUNK.load(Ordering::Relaxed),
            0,
            "a pass did not reach the fault"
        );
        // 1, 2, 4 and 8 seconds, then off.
        assert_eq!(
            waits,
            [BACKOFF, BACKOFF * 2, BACKOFF * 4, BACKOFF * 8, TICK]
        );
        assert!(!enabled() && off_by_panics());
        let fields = info();
        assert!(fields.contains("active_defrag_running:0\r\n"), "{fields}");
        assert!(
            fields.contains(&format!(
                "active_defrag_panics:{}\r\n",
                panics_before + u64::from(PANICS_TO_TURN_OFF)
            )),
            "{fields}"
        );
        assert!(
            fields.contains("active_defrag_disabled_by_panics:1\r\n"),
            "{fields}"
        );
        let lines = logged();
        assert!(
            lines
                .last()
                .is_some_and(|l| l.contains("turned itself off")
                    && l.contains("CONFIG SET activedefrag yes")),
            "{lines:?}"
        );
        assert!(!any_evacuating(&store));
        check(&store, &INLINE);

        // Off: no pass runs.
        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert_eq!(
            FAULTS_AFTER_CHUNK.load(Ordering::Relaxed),
            1,
            "a pass ran while off"
        );
        FAULTS_AFTER_CHUNK.store(0, Ordering::Relaxed);

        // What `CONFIG SET activedefrag yes` does.
        set_enabled(true);
        assert!(info().contains("active_defrag_disabled_by_panics:0\r\n"));
        let before = slabs(&store, &INLINE);
        let hits_before = hits();
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert!(hits() > hits_before, "nothing moved once turned on again");
        assert!(slabs(&store, &INLINE) * 2 < before);
        check(&store, &INLINE);
        assert_eq!(streak.in_a_row(), 0);
        assert_eq!(panics() - panics_before, u64::from(PANICS_TO_TURN_OFF));
        assert!(enabled() && !off_by_panics());
    }

    #[test]
    fn turning_it_on_while_it_is_on_does_not_start_the_count_afresh() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();

        FAULTS_AFTER_CHUNK.store(3, Ordering::Relaxed);
        for _ in 0..3 {
            stepped(&store, &mut streak);
        }
        assert_eq!(streak.in_a_row(), 3);
        // A configuration loop's `CONFIG SET activedefrag yes`, while on.
        set_enabled(true);
        FAULTS_AFTER_CHUNK.store(2, Ordering::Relaxed);
        assert_eq!(stepped(&store, &mut streak), BACKOFF * 8);
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert_eq!(streak.in_a_row(), PANICS_TO_TURN_OFF);
        assert!(
            !enabled() && off_by_panics(),
            "five panics in a row did not turn it off"
        );
        check(&store, &INLINE);
    }

    #[test]
    fn a_thread_whose_passes_end_does_not_start_anothers_count_afresh() {
        let _setup = Setup::new();
        let panicking = sparse_store(&INLINE);
        let ending = sparse_store(&INLINE);
        let (mut a, mut b) = (Streak::new(), Streak::new());

        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        assert_eq!(stepped(&panicking, &mut a), BACKOFF);
        // The other store's thread: a pass that ends.
        assert_eq!(stepped(&ending, &mut b), TICK);
        assert_eq!(b.in_a_row(), 0);
        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        assert_eq!(stepped(&panicking, &mut a), BACKOFF * 2);
        assert_eq!(a.in_a_row(), 2);
        check(&panicking, &INLINE);
        check(&ending, &INLINE);
    }

    #[test]
    fn a_panic_after_it_was_turned_off_mid_pass_says_so_and_turns_nothing_off() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();

        FAULT_TURNS_OFF.store(true, Ordering::Relaxed);
        FAULTS_AFTER_CHUNK.store(1, Ordering::Relaxed);
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert!(!enabled() && !off_by_panics());
        let lines = logged();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("turned off while the pass ran"),
            "{}",
            lines[0]
        );
        assert!(!lines[0].contains("next pass is in"), "{}", lines[0]);
        check(&store, &INLINE);
    }

    /// A value the stress test can tell is whole: key, version and length,
    /// then a checksum of everything after it, then bytes that follow from
    /// the rest.
    fn stamped(key: u32, version: u32, len: usize) -> Vec<u8> {
        let len = len.max(20);
        let mut v = Vec::with_capacity(len);
        v.extend_from_slice(&key.to_le_bytes());
        v.extend_from_slice(&version.to_le_bytes());
        v.extend_from_slice(&(len as u32).to_le_bytes());
        v.extend_from_slice(&[0; 8]);
        let mut x = u64::from(key) << 32 | u64::from(version);
        while v.len() < len {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            v.push((x >> 56) as u8);
        }
        let sum = checksum(&v[20..]);
        v[12..20].copy_from_slice(&sum.to_le_bytes());
        v
    }

    fn checksum(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
    }

    /// Panics unless `bytes` is a whole [`stamped`] value of `key`.
    fn check_stamped(key: u32, bytes: &[u8]) -> u32 {
        assert!(bytes.len() >= 20, "key {key}: {} bytes", bytes.len());
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(word(0), key, "another key's value");
        assert_eq!(word(8) as usize, bytes.len(), "key {key}: torn length");
        let sum = u64::from_le_bytes(bytes[12..20].try_into().unwrap());
        assert_eq!(sum, checksum(&bytes[20..]), "key {key}: torn value");
        assert_eq!(bytes, stamped(key, word(4), bytes.len()), "key {key}");
        word(4)
    }

    fn now_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    /// What became of a key, as its writer last left it.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Last {
        Gone,
        /// Its value of this version and length, with a time to live or not.
        Set(u32, usize, bool),
    }

    /// #240: passes of compaction back to back, choosing full slabs with any
    /// room, while writers overwrite, delete, re-add and give a short time
    /// to live to the very keys whose values are being moved (each writer
    /// its own keys, so that what each key must hold is known), a sweeper
    /// takes out the keys past their time, the values taken out are freed on
    /// another thread (as the lazy free pool does), and readers check every
    /// value they read by its checksum, some of them holding it a while (as a
    /// reply or a snapshot does), and checking it again once the shard is
    /// let go of. A fifth of the writes are SETs over a key's string at its
    /// length, which write it in place, a string of its own included, unless
    /// a reader holds it. At the end every key holds what its writer last
    /// wrote to it, byte for byte, or is gone if it had to be; and the lists
    /// check out.
    #[test]
    fn values_moved_under_writers_readers_and_expiry_stay_whole() {
        use std::sync::atomic::AtomicUsize;
        let _setup = Setup::new();
        set_full_slab_free_percent(1);
        const WRITERS: usize = 3;
        const KEYS_EACH: usize = 6_000;
        let run = Duration::from_millis(if cfg!(miri) { 300 } else { 3_000 });
        let store = new_store(1);
        let key = |i: usize| format!("s:{i}");
        // Everyone stops writing and reading here; a pass that runs on past
        // it ends once nothing changes.
        let deadline = Instant::now() + run;
        let reads = Arc::new(AtomicUsize::new(0));
        // SETs written in place over a string of its own.
        let own_in_place = Arc::new(AtomicUsize::new(0));
        let (to_free, freeing) = std::sync::mpsc::channel::<crate::types::KiviDBValue>();
        let freer = std::thread::spawn(move || {
            let mut freed = 0usize;
            for value in freeing {
                drop(value);
                freed += 1;
            }
            freed
        });
        let writers: Vec<_> = (0..WRITERS)
            .map(|w| {
                let (store, to_free) = (Arc::clone(&store), to_free.clone());
                let own_in_place = Arc::clone(&own_in_place);
                std::thread::spawn(move || {
                    let mut last = vec![Last::Gone; KEYS_EACH];
                    let mut x = 0x240u64 + w as u64;
                    let mut version = 0u32;
                    let db = &store[0];
                    while Instant::now() < deadline {
                        x = x
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        let slot = (x >> 33) as usize % KEYS_EACH;
                        let i = w * KEYS_EACH + slot;
                        let k = format!("s:{i}");
                        let shard = &db[shard_index(db.len(), &k)];
                        version += 1;
                        // Mostly the sizes slabs hold, entries and strings of
                        // their own, now and then one in a large slab or past
                        // the largest block.
                        let len = match (x >> 20) % 16 {
                            0 => 4_100 + (x >> 40) as usize % 26_000,
                            1..=6 => 20 + (x >> 40) as usize % 100,
                            _ => 100 + (x >> 40) as usize % 1_100,
                        };
                        let taken = match ((x >> 12) % 10, last[slot]) {
                            (0 | 1, _) => {
                                last[slot] = Last::Gone;
                                shard.write().remove(&k)
                            }
                            // A SET over the string at its length: in place
                            // if nothing holds it (no time to live, so that
                            // the key cannot have gone meanwhile).
                            (3 | 4, Last::Set(_, l, false)) => {
                                last[slot] = Last::Set(version, l, false);
                                let written =
                                    shard.write().set_str(&k, stamped(i as u32, version, l));
                                if matches!(written, Written::InPlace) && l > 4_100 {
                                    own_in_place.fetch_add(1, Ordering::Relaxed);
                                }
                                written.replaced()
                            }
                            (2, _) => {
                                last[slot] = Last::Set(version, len, true);
                                let expires = now_ms() + 1 + (x >> 50) % 20;
                                shard.write().insert_str_expiring(
                                    &k,
                                    stamped(i as u32, version, len),
                                    Some(expires),
                                )
                            }
                            _ => {
                                last[slot] = Last::Set(version, len, false);
                                shard.write().insert_str_expiring(
                                    &k,
                                    stamped(i as u32, version, len),
                                    None,
                                )
                            }
                        };
                        if let Some(taken) = taken
                            && to_free.send(taken.into_value_to_free()).is_err()
                        {
                            break;
                        }
                    }
                    last
                })
            })
            .collect();
        let readers: Vec<_> = (0..2)
            .map(|r| {
                let (store, reads) = (Arc::clone(&store), Arc::clone(&reads));
                std::thread::spawn(move || {
                    let mut x = 0x2400u64 + r as u64;
                    let db = &store[0];
                    let mut held = Vec::new();
                    while Instant::now() < deadline {
                        x = x
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        let i = (x >> 33) as usize % (WRITERS * KEYS_EACH);
                        let k = format!("s:{i}");
                        let map = db[shard_index(db.len(), &k)].read();
                        match map.get(&k) {
                            Some(ValueRef::String(s)) => {
                                check_stamped(i as u32, s.as_bytes());
                                if (x >> 10).is_multiple_of(8) {
                                    held.push((i, s.to_shared()));
                                }
                            }
                            None => {}
                            Some(_) => panic!("key {i} is not a string"),
                        }
                        drop(map);
                        reads.fetch_add(1, Ordering::Relaxed);
                        if held.len() > 64 {
                            for (i, bytes) in held.drain(..) {
                                check_stamped(i as u32, bytes.as_slice());
                            }
                        }
                    }
                })
            })
            .collect();
        let sweeper = {
            let (store, to_free) = (Arc::clone(&store), to_free.clone());
            std::thread::spawn(move || {
                let db = &store[0];
                let mut x = 0x24000u64;
                while Instant::now() < deadline {
                    x = x
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let i = (x >> 33) as usize % (WRITERS * KEYS_EACH);
                    let k = key(i);
                    let taken = db[shard_index(db.len(), &k)]
                        .write()
                        .remove_if_due(&k, now_ms());
                    if let Some(taken) = taken {
                        let _ = to_free.send(taken.into_value_to_free());
                    }
                }
            })
        };
        drop(to_free);
        // Compaction, back to back, and the lists checked between passes.
        let mut streak = Streak::new();
        let (hits_before, emptied_before) = (hits(), SLABS_EMPTIED.load(Ordering::Relaxed));
        let mut passes = 0;
        while Instant::now() < deadline {
            stepped(&store, &mut streak);
            value_slab::check_lists(false).unwrap();
            passes += 1;
        }
        for r in readers {
            r.join().unwrap();
        }
        sweeper.join().unwrap();
        let lasts: Vec<Vec<Last>> = writers.into_iter().map(|w| w.join().unwrap()).collect();
        assert!(
            freer.join().unwrap() > 0,
            "nothing freed on the other thread"
        );
        // One more pass with everyone gone, then every key checked.
        stepped(&store, &mut streak);
        let db = &store[0];
        let now = now_ms();
        for (w, last) in lasts.iter().enumerate() {
            for (slot, &last) in last.iter().enumerate() {
                let i = w * KEYS_EACH + slot;
                let k = key(i);
                let map = db[shard_index(db.len(), &k)].read();
                match (map.get(&k), last) {
                    (None, Last::Gone) | (None, Last::Set(_, _, true)) => {}
                    (Some(ValueRef::String(s)), Last::Set(version, len, ttl)) => {
                        let got = check_stamped(i as u32, s.as_bytes());
                        assert_eq!(
                            (got, s.len()),
                            (version, len.max(20)),
                            "key {i}: not the last write"
                        );
                        // One past its time may not have been swept yet.
                        assert!(
                            !ttl || map.expires(&k).is_some(),
                            "key {i} lost its time to live"
                        );
                    }
                    (got, last) => panic!(
                        "key {i}: {} where its writer left {last:?} (now {now})",
                        if got.is_some() { "a value" } else { "nothing" }
                    ),
                }
            }
        }
        value_slab::check_lists(false).unwrap();
        let moved = hits() - hits_before;
        let emptied = SLABS_EMPTIED.load(Ordering::Relaxed) - emptied_before;
        assert!(
            passes >= 1 && moved > 0 && emptied > 0,
            "{passes} passes, {moved} moved, {emptied} slabs emptied"
        );
        assert!(reads.load(Ordering::Relaxed) > 1000);
        assert!(
            own_in_place.load(Ordering::Relaxed) > 0,
            "no string of its own written in place"
        );
    }

    /// A pass that a delete or a refill cuts short (#240 review): it counts
    /// as one that got little back, and the next waits for calm ticks again,
    /// so passes are not cut and started again every tick.
    #[test]
    fn a_pass_cut_short_waits_for_calm_and_backs_off() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        // The slab-waste trigger only.
        set_threshold_lower(1000);
        set_slab_waste_percent(1);
        set_slab_waste_bytes(0);
        let mut streak = Streak::new();
        streak.calm = CALM_TICKS;
        CUT_ROUNDS.store(true, Ordering::Relaxed);
        let passes = PASSES.load(Ordering::Relaxed);
        stepped(&store, &mut streak);
        CUT_ROUNDS.store(false, Ordering::Relaxed);
        assert_eq!(PASSES.load(Ordering::Relaxed), passes + 1, "no pass ran");
        assert_eq!(streak.calm, 0, "calm kept after a pass cut short");
        assert!(
            !streak.slab_waste_on(),
            "no back-off after a pass cut short"
        );
        // Waiting out deletes again: the next tick runs no pass, however calm.
        WAIT_FOR_REFILL.store(true, Ordering::Relaxed);
        streak.waste_off_until = None;
        stepped(&store, &mut streak);
        WAIT_FOR_REFILL.store(false, Ordering::Relaxed);
        assert_eq!(
            PASSES.load(Ordering::Relaxed),
            passes + 1,
            "a pass ran a tick after one cut short"
        );
        assert!(streak.calm < CALM_TICKS);
        check(&store, &INLINE);
    }

    /// Commands served as the streaks of [`after_a_delete_a_pass_waits_only_for_a_quiet_server`]
    /// see them, and nothing waiting to be freed: the process's own count
    /// moves with every other test's commands.
    static SERVED: AtomicU64 = AtomicU64::new(0);

    fn served() -> (u64, bool) {
        (SERVED.load(Ordering::Relaxed), false)
    }

    /// After a delete, with deletes and refills waited out as in the server:
    /// no pass while commands keep coming (each look a [`QUICK_LOOK`] apart,
    /// reading the count alone), none once what is in the slabs has grown
    /// back by a [`REFILL`]th of them, and one at the first look that finds
    /// the server quiet, without waiting for [`CALM_TICKS`].
    #[test]
    fn after_a_delete_a_pass_waits_only_for_a_quiet_server() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        WAIT_FOR_REFILL.store(true, Ordering::Relaxed);
        let passes = PASSES.load(Ordering::Relaxed);
        let mut streak = Streak::new();
        streak.activity = served;
        // The last tick saw far more in the slabs than this one will.
        let fill = value_slab::fill();
        streak.live_before = Some(fill.others_bytes + fill.slab_bytes);
        streak.commands_seen = Some(SERVED.load(Ordering::Relaxed));
        // Busy: a thousand commands since the last look.
        SERVED.fetch_add(1000, Ordering::Relaxed);
        assert_eq!(stepped(&store, &mut streak), QUICK_LOOK);
        assert!(streak.deleted.is_some(), "the delete not seen");
        assert_eq!(streak.calm, 0);
        for _ in 0..4 {
            SERVED.fetch_add(QUIET_COMMANDS, Ordering::Relaxed);
            assert_eq!(stepped(&store, &mut streak), QUICK_LOOK);
        }
        assert_eq!(
            PASSES.load(Ordering::Relaxed),
            passes,
            "a pass started while commands kept coming"
        );
        // Quiet, but filled again since the delete: the writes took the
        // room, and the thread goes back to its ticks.
        let fill = value_slab::fill();
        streak.deleted = Some(fill.others_bytes.saturating_sub(fill.slab_bytes / 8));
        assert_eq!(stepped(&store, &mut streak), TICK);
        assert!(
            streak.deleted.is_none(),
            "a refill left the delete waited on"
        );
        assert_eq!(
            PASSES.load(Ordering::Relaxed),
            passes,
            "a pass started after a refill"
        );
        // Quiet, but still falling between two quiet looks (a delete the
        // command count does not see): no pass.
        let fill = value_slab::fill();
        streak.deleted = Some(fill.others_bytes);
        streak.quiet_look = Some(fill.others_bytes + fill.slab_bytes / REFILL);
        assert_eq!(stepped(&store, &mut streak), QUICK_LOOK);
        assert_eq!(
            PASSES.load(Ordering::Relaxed),
            passes,
            "a pass started while what is in the slabs kept falling"
        );
        // Quiet after a delete, two looks in a row: a pass then. Other
        // tests' values come and go in the same slabs, and may look like a
        // refill between two looks: a few tries.
        let started = (0..20).any(|_| {
            streak.deleted = Some(value_slab::fill().others_bytes);
            streak.quiet_look = None;
            stepped(&store, &mut streak);
            assert_eq!(
                PASSES.load(Ordering::Relaxed),
                passes,
                "a pass started at the first quiet look"
            );
            stepped(&store, &mut streak);
            PASSES.load(Ordering::Relaxed) > passes
        });
        assert!(started, "no pass on a quiet server after a delete");
        assert!(streak.last_quick, "the pass not taken as the delete's");
        assert!(streak.deleted.is_none());
        assert!(streak.calm < CALM_TICKS);
        check(&store, &INLINE);
    }

    /// A pass started right after a delete and cut short: no other starts
    /// that way until the calm ticks have been met once; the pass they then
    /// start is an ordinary one, rested at the cap.
    #[test]
    fn after_a_cut_quick_pass_the_next_waits_for_the_calm_ticks() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        WAIT_FOR_REFILL.store(true, Ordering::Relaxed);
        let mut streak = Streak::new();
        streak.activity = served;
        streak.commands_seen = Some(SERVED.load(Ordering::Relaxed));
        streak.ticked = Some(Instant::now());
        CUT_ROUNDS.store(true, Ordering::Relaxed);
        let passes = PASSES.load(Ordering::Relaxed);
        let started = (0..20).any(|_| {
            streak.deleted = Some(value_slab::fill().others_bytes);
            streak.quiet_look = Some(value_slab::fill().others_bytes);
            stepped(&store, &mut streak);
            PASSES.load(Ordering::Relaxed) > passes
        });
        CUT_ROUNDS.store(false, Ordering::Relaxed);
        assert!(started, "no pass on a quiet server after a delete");
        assert!(
            streak.last_quick && streak.quick_cut,
            "the cut quick pass not noted"
        );
        // A delete seen at a tick is not waited on now.
        let fill = value_slab::fill();
        streak.ticked = None;
        streak.live_before = Some(fill.others_bytes + fill.slab_bytes);
        let passes = PASSES.load(Ordering::Relaxed);
        stepped(&store, &mut streak);
        assert!(
            streak.deleted.is_none(),
            "a delete waited on after a cut quick pass"
        );
        assert_eq!(PASSES.load(Ordering::Relaxed), passes);
        // The calm ticks met: an ordinary pass, and quick starts again.
        let ran = (0..20).any(|_| {
            streak.ticked = None;
            streak.calm = CALM_TICKS - 1;
            streak.live_before = Some(value_slab::fill().others_bytes);
            stepped(&store, &mut streak);
            PASSES.load(Ordering::Relaxed) > passes
        });
        assert!(ran, "no pass after the calm ticks");
        assert!(!streak.quick_cut);
        assert!(
            !streak.last_quick,
            "a pass after the calm ticks taken as quick"
        );
        check(&store, &INLINE);
    }

    /// The free room the slab-waste trigger counts leaves out a slab's end
    /// that no block fits in: slabs of 1,952-byte blocks, all full, have none.
    #[test]
    fn a_slabs_unusable_end_is_no_free_room() {
        let _one = value_slab::EVACUATION_TESTS.lock();
        let class = value_slab::class_of(1952).unwrap();
        assert_eq!(value_slab::SLAB % value_slab::block_size(class), 1120);
        let before = value_slab::fill();
        let per = value_slab::SLAB / value_slab::block_size(class);
        // Whole slabs, let go of full by a thread that ends.
        let blocks: Vec<usize> = crate::cpus::spawn(move || {
            (0..per * 8)
                .map(|_| value_slab::alloc(class).as_ptr() as usize)
                .collect()
        })
        .join()
        .unwrap();
        let after = value_slab::fill();
        // Eight more slabs, as many bytes in use, no more free room (other
        // tests may move it by a block or two meanwhile).
        assert!(after.free_bytes < before.free_bytes + 2 * value_slab::block_size(class));
        for b in blocks {
            // SAFETY: allocated above, freed once.
            unsafe { value_slab::free(std::ptr::NonNull::new(b as *mut u8).unwrap(), class) };
        }
    }

    #[test]
    fn the_wait_after_a_panic_doubles_up_to_its_cap() {
        let waits: Vec<u64> = (1..=7).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 8, 8, 8]);
        assert_eq!(backoff(PANICS_TO_TURN_OFF - 1), BACKOFF_MAX);
    }

    #[test]
    fn resetstat_resets_the_counts_but_not_why_it_is_off() {
        let _setup = Setup::new();
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();
        FAULTS_AFTER_CHUNK.store(PANICS_TO_TURN_OFF, Ordering::Relaxed);
        for _ in 0..PANICS_TO_TURN_OFF {
            stepped(&store, &mut streak);
        }
        assert!(panics() > 0 && hits() > 0 && off_by_panics());
        reset_stats();
        let fields = info();
        for zero in [
            "active_defrag_hits:0\r\n",
            "active_defrag_misses:0\r\n",
            "active_defrag_panics:0\r\n",
            "active_defrag_disabled_by_panics:1\r\n",
        ] {
            assert!(fields.contains(zero), "{zero} not in {fields}");
        }
    }

    #[test]
    fn a_panic_message_is_read_from_a_str_or_a_string() {
        let of = |f: fn()| panic_message(catch_unwind(f).unwrap_err().as_ref());
        assert_eq!(of(|| panic!("plain")), "plain");
        assert_eq!(of(|| panic!("made {}", 1)), "made 1");
        assert_eq!(of(|| std::panic::panic_any(7u8)), "a panic with no message");
    }

    /// The entry pool's slabs, sparse and nobody's, beside a sparse
    /// keyspace: a pass compacts the keyspace and never chooses a pool
    /// slab, and pool allocations show in neither `fill()` nor
    /// `slab_bytes()` (what decides whether a pass runs).
    #[test]
    fn a_pass_never_chooses_the_entry_pools_slabs() {
        let _setup = Setup::new();
        // A pool class no other test allocates (blocks of 3,969-4,032
        // bytes; `value_slab`'s own test has 4,033-4,096): `acquire` would
        // hand another test's thread these very slabs.
        let class = value_slab::pool_class_of(4032).unwrap();
        let size = value_slab::block_size(class);
        let per_slab = value_slab::SLAB / size;
        // Enough that the slabs other tests take meanwhile are a few of them.
        let slabs = 32;
        assert_eq!(value_slab::slabs_of_class(class), 0);
        // The classes up to 2 KiB: other tests take large slabs meanwhile.
        let fill_before = value_slab::small_fill();
        // Made on a thread that has ended: nobody owns the slabs.
        let blocks: Vec<usize> = crate::cpus::spawn(move || {
            (0..slabs * per_slab)
                .map(|i| {
                    let block = value_slab::alloc(class);
                    // SAFETY: a new block of `size` bytes.
                    unsafe { std::ptr::write_bytes(block.as_ptr(), i as u8, size) };
                    block.as_ptr() as usize
                })
                .collect()
        })
        .join()
        .unwrap();
        assert_eq!(value_slab::slabs_of_class(class), slabs);
        // Two megabytes of pool slabs: neither count moved by it (other
        // tests may move them by a few slabs meanwhile).
        let moved = |a: usize, b: usize| a.abs_diff(b) < slabs * value_slab::SLAB / 2;
        let fill = value_slab::small_fill();
        assert!(moved(fill.slab_bytes, fill_before.slab_bytes));
        assert!(moved(fill.live_bytes, fill_before.live_bytes));
        // An eighth kept: the sparsest slabs there are.
        let free = |b: usize| {
            // SAFETY: allocated above, freed once.
            unsafe { value_slab::free(std::ptr::NonNull::new(b as *mut u8).unwrap(), class) }
        };
        let kept: Vec<(usize, usize)> = blocks
            .iter()
            .copied()
            .enumerate()
            .filter(|(i, _)| i.is_multiple_of(8))
            .collect();
        for (_, b) in blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| !i.is_multiple_of(8))
        {
            free(*b);
        }
        let evacuating = |kept: &[(usize, usize)]| {
            let regions = value_slab::regions_snapshot();
            kept.iter()
                .any(|&(_, b)| value_slab::is_evacuating(b as *const u8, &regions))
        };
        // Chosen with all the budget there is: no pool slab.
        value_slab::plan_evacuation(usize::MAX);
        assert!(!evacuating(&kept));
        value_slab::finish_evacuation();
        // A real pass, beside a sparse keyspace: it compacts the keyspace,
        // and the pool's blocks stay where they are, as they were.
        let store = sparse_store(&INLINE);
        let mut streak = Streak::new();
        let hits_before = hits();
        stepped(&store, &mut streak);
        assert!(hits() > hits_before, "the pass moved nothing");
        assert!(!evacuating(&kept));
        check(&store, &INLINE);
        for &(i, b) in &kept {
            // SAFETY: a live block of `size` bytes.
            let bytes = unsafe { std::slice::from_raw_parts(b as *const u8, size) };
            assert!(bytes.iter().all(|&x| x == i as u8), "block {i} changed");
        }
        assert_eq!(value_slab::slabs_of_class(class), slabs);
        kept.into_iter().for_each(|(_, b)| free(b));
        assert_eq!(
            value_slab::slabs_of_class(class),
            0,
            "empty slabs given back"
        );
    }

    /// A large sorted set's members (#875) are entry-pool blocks its index
    /// holds by address (`zset_table::EntryRef`). With the set's slabs full
    /// but for an eighth, and as full a keyspace class's beside them, a
    /// round choosing full slabs (#240) at the pass's threshold empties the
    /// keyspace's and chooses none of the set's, and a real pass after it
    /// moves none of the set's entries: the set reads as it did, and its
    /// slabs are given back once it is dropped.
    #[test]
    fn a_large_sorted_sets_full_pool_slabs_are_never_chosen() {
        use crate::sorted_set::SortedSetInner;
        use crate::types::KiviDBValue;
        use crate::zset_table::Large;
        use parking_lot::RwLock;
        use std::collections::BTreeMap;

        /// Which of `0..n` are in which slab, by where `at` says each is.
        fn by_slab(n: usize, at: impl Fn(usize) -> usize) -> BTreeMap<usize, Vec<usize>> {
            let mut slabs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for i in 0..n {
                slabs
                    .entry(at(i) & !(value_slab::SLAB - 1))
                    .or_default()
                    .push(i);
            }
            slabs
        }

        let _setup = Setup::new();
        // Members of 1,990 bytes, entries of 2,003 (score, length, bytes): a
        // pool class no other test allocates (blocks of 1,985-2,016 bytes, 32
        // a slab), as big as a keyspace class's (both in 64 KiB slabs up to
        // 2 KiB). Strings of 1,970 bytes kept in their keys' entries: the
        // keyspace's class of that size.
        let member = |i: usize| format!("{i:0>1990}").into_bytes();
        // Runs of equal scores: the index orders their members by their
        // bytes, read through the entries it holds.
        let score = |i: usize| (i % 3) as f64;
        let key = |i: usize| format!("full:{i:0>4}");
        let value = |i: usize| format!("{i:0>1970}").into_bytes();
        let pool = value_slab::pool_class_of(2003).unwrap();
        let keyspace = value_slab::class_of(2003).unwrap();
        assert_eq!(
            value_slab::block_size(keyspace),
            value_slab::block_size(pool)
        );
        let per_slab = value_slab::SLAB / value_slab::block_size(pool);
        let slabs = 4;
        let n = slabs * per_slab;
        assert_eq!(value_slab::slabs_of_class(pool), 0);
        assert_eq!(value_slab::slabs_of_class(keyspace), 0);

        // Made on a thread that has ended: nobody owns the slabs, each used
        // whole, so full.
        let store = new_store(1);
        let filling = Arc::clone(&store);
        let mut set = crate::cpus::spawn(move || {
            let mut set = SortedSetInner::new();
            for i in 0..n {
                assert!(set.insert_bytes(&member(i), score(i)));
            }
            let db = &filling[0];
            for i in 0..n {
                let k = key(i);
                let was =
                    db[shard_index(db.len(), &k)]
                        .write()
                        .insert_str_expiring(&k, value(i), None);
                assert!(was.is_none());
            }
            set
        })
        .join()
        .unwrap();
        let db = &store[0];
        let entry_at = |large: &Large, i: usize| {
            let entry = large.table().entry(&member(i)).expect("a member");
            entry.as_ptr().addr()
        };
        let string_at = |i: usize| {
            let k = key(i);
            let map = db[shard_index(db.len(), &k)].read();
            let Some(ValueRef::String(s)) = map.get(&k) else {
                panic!("key {i} is gone");
            };
            assert_eq!(s.as_bytes(), value(i).as_slice(), "key {i}");
            s.as_bytes().as_ptr().addr()
        };
        let pool_slabs = by_slab(n, |i| entry_at(set.large().expect("the large form"), i));
        let string_slabs = by_slab(n, string_at);
        for of in [&pool_slabs, &string_slabs] {
            assert_eq!(of.len(), slabs);
            assert!(of.values().all(|blocks| blocks.len() == per_slab));
        }
        // The allocator's slabs of each class are these, and no others.
        assert_eq!(value_slab::slabs_of_class(pool), slabs);
        assert_eq!(value_slab::slabs_of_class(keyspace), slabs);

        // An eighth of each slab freed, from another thread than the one
        // that took it: more than the pass's share for a full slab, less
        // than the quarter that lists a slab for blocks again. Full still,
        // with room enough to be chosen.
        let free = per_slab / 8;
        let full = full_slab_free_percent() * 10;
        assert!((1..1000).contains(&full), "the pass chooses full slabs");
        assert!((per_slab - free) * 1000 / per_slab <= 1000 - full as usize);
        assert!(free < per_slab / 4);
        let gone: Vec<usize> = pool_slabs
            .values()
            .flat_map(|members| members[..free].iter().copied())
            .collect();
        for &i in &gone {
            assert!(set.remove(&member(i)));
        }
        for strings in string_slabs.values() {
            for &i in &strings[..free] {
                let k = key(i);
                assert!(db[shard_index(db.len(), &k)].write().remove(&k).is_some());
            }
        }
        let kept: Vec<usize> = (0..n).filter(|i| !gone.contains(i)).collect();
        let kept_strings: Vec<usize> = string_slabs
            .values()
            .flat_map(|strings| strings[free..].iter().copied())
            .collect();
        for members in pool_slabs.values() {
            let at = entry_at(set.large().unwrap(), members[free]);
            assert!(value_slab::is_full(at as *const u8), "a pool slab not full");
        }
        for strings in string_slabs.values() {
            let at = string_at(strings[free]);
            assert!(
                value_slab::is_full(at as *const u8),
                "a keyspace slab not full"
            );
        }

        // Where the set is, and what it holds in order.
        let entries: Vec<usize> = kept
            .iter()
            .map(|&i| entry_at(set.large().unwrap(), i))
            .collect();
        let references = set.large().unwrap().index_addrs();
        let generations: Vec<u32> = pool_slabs
            .keys()
            .map(|&base| value_slab::generation_of(base as *const u8))
            .collect();
        let mut want: Vec<(Vec<u8>, f64)> = kept.iter().map(|&i| (member(i), score(i))).collect();
        want.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let zset = Arc::new(RwLock::new(set));
        db[shard_index(db.len(), "zset")]
            .write()
            .insert("zset", KiviDBValue::SortedSet(Arc::clone(&zset)));
        // Every entry where it was, the index's references as they were,
        // each slab of the set's as it was and full, and the set's order,
        // ranks and members those of the model.
        let unmoved = |zset: &RwLock<SortedSetInner>| {
            let set = zset.read();
            let large = set.large().expect("the large form");
            large.check();
            assert_eq!(large.index_addrs(), references, "the index's references");
            for (&i, &at) in kept.iter().zip(&entries) {
                assert_eq!(entry_at(large, i), at, "member {i}'s entry moved");
            }
            for ((&base, members), &generation) in pool_slabs.iter().zip(&generations) {
                assert_eq!(
                    value_slab::generation_of(base as *const u8),
                    generation,
                    "a pool slab emptied"
                );
                let at = entry_at(large, members[free]);
                assert!(value_slab::is_full(at as *const u8), "a pool slab not full");
            }
            assert_eq!(value_slab::slabs_of_class(pool), slabs);
            let got: Vec<(Vec<u8>, f64)> = set
                .iter()
                .map(|(m, s)| (m.borrowed().to_vec(), s))
                .collect();
            assert_eq!(got, want, "the set's order");
            for (rank, (m, s)) in want.iter().enumerate() {
                assert_eq!(set.rank(m), Some((rank, *s)), "a rank");
            }
            for &i in &gone {
                assert_eq!(set.score(&member(i)), None, "member {i} is back");
            }
        };
        unmoved(&zset);

        let regions = value_slab::regions_snapshot;
        let chosen = |at: usize| value_slab::is_evacuating(at as *const u8, &regions());
        // Partial slabs alone: none of these, all full.
        value_slab::plan_evacuation(usize::MAX);
        assert!(!kept_strings.iter().any(|&i| chosen(string_at(i))));
        assert!(!entries.iter().any(|&at| chosen(at)));
        value_slab::finish_evacuation();
        // Full ones too, at the pass's threshold, with no limit: every one of
        // the keyspace's, and none of the set's.
        value_slab::plan_evacuation_with_full(usize::MAX, full);
        for strings in string_slabs.values() {
            assert!(
                chosen(string_at(strings[free])),
                "a full keyspace slab left"
            );
        }
        assert!(
            !entries.iter().any(|&at| chosen(at)),
            "a full pool slab chosen"
        );
        // The round's moves, on a thread of its own as the pass's are: every
        // string kept moves, and the slabs they were in empty.
        let strings: Vec<usize> = kept_strings.iter().map(|&i| string_at(i)).collect();
        let string_generations: Vec<u32> = string_slabs
            .keys()
            .map(|&base| value_slab::generation_of(base as *const u8))
            .collect();
        let hits_before = hits();
        let moving = Arc::clone(&store);
        let moved = crate::cpus::spawn(move || {
            let regions = value_slab::regions_snapshot();
            let calm = Calm::new(&value_slab::fill(), Duration::ZERO);
            let mut pacer = Pacer::default();
            let mut moved = 0;
            for db in moving.iter() {
                for shard in db.iter() {
                    moved += compact_shard(shard, &regions, &mut pacer, &calm);
                }
            }
            moved
        })
        .join()
        .unwrap();
        let emptied = value_slab::finish_evacuation();
        assert!(moved >= kept_strings.len() as u64);
        assert!(hits() - hits_before >= kept_strings.len() as u64);
        assert!(emptied >= slabs);
        for (&i, &at) in kept_strings.iter().zip(&strings) {
            assert_ne!(string_at(i), at, "key {i} did not move");
        }
        for (&base, &generation) in string_slabs.keys().zip(&string_generations) {
            assert_ne!(
                value_slab::generation_of(base as *const u8),
                generation,
                "a full keyspace slab did not empty"
            );
        }
        unmoved(&zset);
        // Out of the store: the strings' moved entries freed once, their
        // slabs given back.
        for &i in &kept_strings {
            let k = key(i);
            assert!(db[shard_index(db.len(), &k)].write().remove(&k).is_some());
        }
        assert!(
            db[shard_index(db.len(), "zset")]
                .write()
                .remove("zset")
                .is_some()
        );
        drop(store);
        assert_eq!(value_slab::slabs_of_class(keyspace), 0);

        // A real pass, beside a sparse keyspace that gives it work: it moves
        // values, and none of the set's entries.
        let sparse = sparse_store(&INLINE);
        let db = &sparse[0];
        db[shard_index(db.len(), "zset")]
            .write()
            .insert("zset", KiviDBValue::SortedSet(Arc::clone(&zset)));
        let hits_before = hits();
        stepped(&sparse, &mut Streak::new());
        assert!(hits() > hits_before, "the pass moved nothing");
        unmoved(&zset);
        assert!(
            db[shard_index(db.len(), "zset")]
                .write()
                .remove("zset")
                .is_some()
        );
        check(&sparse, &INLINE);

        // Dropped: every entry freed once, and each slab of the set's empties
        // and is given back.
        assert_eq!(Arc::strong_count(&zset), 1);
        drop(zset);
        assert_eq!(value_slab::slabs_of_class(pool), 0, "the set's slabs kept");
        for (&base, &generation) in pool_slabs.keys().zip(&generations) {
            assert_ne!(value_slab::generation_of(base as *const u8), generation);
        }
    }
}
