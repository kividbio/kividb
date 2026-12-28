//! How much memory the process has allocated: what `maxmemory` is measured
//! against, and `used_memory` in `INFO`.
//!
//! The resident set size, which is what both used to be, cannot serve: it is
//! what the operating system has given the process, not what the process is
//! using, and it does not go down when keys are deleted — the allocator keeps
//! the pages. A server that evicts keys to get under its limit has to see
//! that it got there.
//!
//! So the allocator counts. It is the system allocator with a counter in
//! front: each thread adds to a counter of its own (a cache line apiece, so
//! that threads do not contend), and the total is their sum. A thread's
//! counter goes negative when it frees what another allocated; only the sum
//! means anything.
//!
//! What is counted is what was asked for (a slab block at its class's size).
//! What the process holds besides is free space: in the slabs, between
//! blocks given back, and in the system allocator's heap. Near the limit the
//! slabs keep theirs small (see [`near_limit`]), so that a process at its
//! `maxmemory` holds about that much (#202).

use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering};

/// What the counter is in front of: the system allocator, or mimalloc on
/// Linux when built with the `mimalloc` feature.
#[cfg(all(target_os = "linux", feature = "mimalloc"))]
static INNER: mimalloc::MiMalloc = mimalloc::MiMalloc;
#[cfg(not(all(target_os = "linux", feature = "mimalloc")))]
static INNER: std::alloc::System = std::alloc::System;

/// Transparent huge pages off for the process but for the memory that asks
/// for them (`disable-thp`, on by default, as in Redis), set once at
/// startup. Returns what was done.
///
/// The kernel backs a range it gives huge pages for two MiB at a time from
/// the first byte touched in it, and keeps a huge page resident whole
/// however little of it is in use: RSS is then above `used_memory` by up to
/// two MiB for each partly used range (each thread's first allocations, each
/// size class's pages). On a host whose `transparent_hugepage/enabled` is
/// `always` every anonymous mapping is backed so, the system allocator's
/// heap among them. Where it is `madvise`, only ranges marked for them are:
/// of KiviDB's, the blocks of vector indexes that are filled
/// (`vector::slots`); the value slabs ask for none (`value_slab`) and
/// mimalloc, the allocator of the builds with Lua, is built not to mark its
/// memory (its `no_thp` feature, in Cargo.toml).
///
/// So the process keeps huge pages for the ranges marked for them and for
/// nothing else, whatever the host's setting: `PR_THP_DISABLE_EXCEPT_ADVISED`
/// (Linux 6.18). An older kernel refuses that; there the process is left as
/// it is where the host gives huge pages only to ranges that ask (the same
/// thing), and has them off altogether where it gives them unasked (the
/// vector blocks then have none either). See [`thp_plan`]. The caller logs
/// what was done ([`ThpStartup::reason`]).
pub fn disable_thp(on: bool) -> ThpStartup {
    #[cfg(target_os = "linux")]
    {
        let (one, zero): (libc::c_ulong, libc::c_ulong) = (1, 0);
        // SAFETY: prctls with integer arguments only.
        let except_advised = on
            && unsafe {
                libc::prctl(
                    libc::PR_SET_THP_DISABLE,
                    one,
                    PR_THP_DISABLE_EXCEPT_ADVISED,
                    zero,
                    zero,
                )
            } == 0;
        let host = if on && !except_advised {
            host_thp(std::path::Path::new(THP_SYSFS))
        } else {
            HostThp::Unread
        };
        let plan = thp_plan(on, except_advised, host);
        if plan.off_for_process() {
            // SAFETY: as above.
            let r = unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, one, zero, zero, zero) };
            if r != 0 {
                crate::log_warn!(
                    "could not turn transparent huge pages off for the process (disable-thp): {}",
                    std::io::Error::last_os_error()
                );
                return ThpStartup::OffRefused;
            }
        }
        plan
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = on;
        ThpStartup::Host
    }
}

/// `PR_THP_DISABLE_EXCEPT_ADVISED` (Linux 6.18): with `PR_SET_THP_DISABLE`,
/// huge pages stay on for ranges marked `MADV_HUGEPAGE`.
#[cfg(target_os = "linux")]
const PR_THP_DISABLE_EXCEPT_ADVISED: libc::c_ulong = 1 << 1;

/// Where the host's transparent huge page settings are.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used by `disable_thp` on Linux
pub const THP_SYSFS: &str = "/sys/kernel/mm/transparent_hugepage";

/// What `disable-thp` did at startup ([`disable_thp`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used by `disable_thp` on Linux
pub enum ThpStartup {
    /// `disable-thp no`: the host's setting applies to the process.
    Host,
    /// Off but for the ranges marked for huge pages
    /// (`PR_THP_DISABLE_EXCEPT_ADVISED`).
    ExceptAdvised,
    /// Nothing set: the host gives huge pages only to ranges marked for them,
    /// or to none, and the kernel has no way to say so for the process.
    HostAsked,
    /// Off for the whole process (`PR_SET_THP_DISABLE`): the host gives
    /// huge pages to ranges that do not ask, and the kernel cannot keep them
    /// for the ones that do.
    OffUnasked,
    /// Off for the whole process (`PR_SET_THP_DISABLE`): the host's settings
    /// could not be read, and the kernel cannot keep huge pages for the
    /// ranges that ask.
    OffUnread,
    /// The process could not turn them off (`PR_SET_THP_DISABLE` refused):
    /// the host's setting applies.
    OffRefused,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used by `disable_thp` on Linux
impl ThpStartup {
    /// Whether transparent huge pages are to be off for the whole process.
    pub fn off_for_process(self) -> bool {
        matches!(self, ThpStartup::OffUnasked | ThpStartup::OffUnread)
    }

    /// What was done and why, for the startup log.
    pub fn reason(self) -> &'static str {
        match self {
            ThpStartup::Host => {
                "transparent huge pages: the host's setting applies to the process (disable-thp no)"
            }
            ThpStartup::ExceptAdvised => {
                "transparent huge pages: off for the process but for the memory that asks for them, the vector index blocks (disable-thp yes, PR_THP_DISABLE_EXCEPT_ADVISED)"
            }
            ThpStartup::HostAsked => {
                "transparent huge pages: nothing set, as the host gives them only to memory that asks for them, the vector index blocks (disable-thp yes; this kernel has no PR_THP_DISABLE_EXCEPT_ADVISED, which is Linux 6.18)"
            }
            ThpStartup::OffUnasked => {
                "transparent huge pages: off for the whole process, the vector index blocks included, as the host gives them to memory that does not ask and this kernel cannot keep them for the memory that does (disable-thp yes; PR_THP_DISABLE_EXCEPT_ADVISED is Linux 6.18)"
            }
            ThpStartup::OffUnread => {
                "transparent huge pages: off for the whole process, the vector index blocks included, as the host's settings under /sys/kernel/mm/transparent_hugepage could not be read and this kernel has no PR_THP_DISABLE_EXCEPT_ADVISED, which is Linux 6.18 (disable-thp yes)"
            }
            ThpStartup::OffRefused => {
                "transparent huge pages: the host's setting applies to the process, which could not turn them off (disable-thp yes)"
            }
        }
    }
}

/// Whether the host gives transparent huge pages to anonymous memory that
/// has not asked for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used by `disable_thp` on Linux
pub enum HostThp {
    /// `madvise` or `never`, and no page size set to `always`.
    Asked,
    /// `always`, or a page size set to `always` (or to `inherit` it).
    Unasked,
    /// The settings could not be read.
    Unread,
}

/// What `disable-thp` (`on`) does, given whether the kernel took
/// `PR_THP_DISABLE_EXCEPT_ADVISED` and what the host's setting is.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used by `disable_thp` on Linux
pub fn thp_plan(on: bool, except_advised: bool, host: HostThp) -> ThpStartup {
    match (on, except_advised, host) {
        (false, _, _) => ThpStartup::Host,
        (true, true, _) => ThpStartup::ExceptAdvised,
        (true, false, HostThp::Asked) => ThpStartup::HostAsked,
        (true, false, HostThp::Unasked) => ThpStartup::OffUnasked,
        (true, false, HostThp::Unread) => ThpStartup::OffUnread,
    }
}

/// Read the host's setting from `dir` (`/sys/kernel/mm/transparent_hugepage`):
/// `enabled`, and each page size's `hugepages-<size>kB/enabled` (Linux 6.8),
/// where `inherit` follows `enabled`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used by `disable_thp` on Linux
pub fn host_thp(dir: &std::path::Path) -> HostThp {
    fn chosen(text: &str) -> Option<&str> {
        let start = text.find('[')? + 1;
        let end = start + text[start..].find(']')?;
        Some(&text[start..end])
    }
    let Some(top) = std::fs::read_to_string(dir.join("enabled"))
        .ok()
        .and_then(|t| chosen(&t).map(str::to_string))
    else {
        return HostThp::Unread;
    };
    let mut unasked = top == "always";
    if let Ok(sizes) = std::fs::read_dir(dir) {
        let mut any_size = false;
        let mut sized_unasked = false;
        for entry in sizes.flatten() {
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("hugepages-")
            {
                continue;
            }
            let Some(own) = std::fs::read_to_string(entry.path().join("enabled"))
                .ok()
                .and_then(|t| chosen(&t).map(str::to_string))
            else {
                return HostThp::Unread;
            };
            any_size = true;
            let own = if own == "inherit" {
                top.as_str()
            } else {
                own.as_str()
            };
            sized_unasked |= own == "always";
        }
        // A kernel with page sizes decides by them alone.
        if any_size {
            unasked = sized_unasked;
        }
    }
    if unasked {
        HostThp::Unasked
    } else {
        HostThp::Asked
    }
}

/// Counters that are each one thread's own: only that thread writes it, so
/// it adds with a load and a store. An atomic add is a locked instruction
/// (on arm64 a call to one), paid on every allocation and every free: about
/// a twentieth of the time of a server running scripts, when measured.
///
/// A thread keeps its counter when it ends (what it counted is still
/// allocated, or was freed by somebody else, who counted that), so threads
/// that come and go use them up. The ones after that, and a thread whose
/// thread-locals are already gone, share the last counter and add to it
/// atomically.
const OWNED: usize = 512;
const SHARED: usize = OWNED;

#[repr(align(128))]
struct Stripe {
    /// What the thread allocated, less what it freed, and less what it put
    /// in flight ([`in_flight`]): its share of what is counted against
    /// `maxmemory`, all [`counted`] has to add up.
    counted: AtomicIsize,
    /// What it queued for the AOF's writer, less what it took off that
    /// queue: see [`in_flight`]. Allocated, and left out of [`counted`].
    aof: AtomicIsize,
    /// The same, for the replication hub.
    hub: AtomicIsize,
}

impl Stripe {
    const fn new() -> Self {
        Stripe {
            counted: AtomicIsize::new(0),
            aof: AtomicIsize::new(0),
            hub: AtomicIsize::new(0),
        }
    }
}

static COUNTS: [Stripe; OWNED + 1] = [const { Stripe::new() }; OWNED + 1];
static THREADS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    // No destructor and a constant initialiser: reading it allocates nothing,
    // which matters to code that runs inside the allocator.
    static MINE: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// The calling thread's counters.
#[inline(always)]
fn stripe() -> usize {
    MINE.try_with(|mine| {
        let mut stripe = mine.get();
        if stripe == usize::MAX {
            stripe = THREADS.fetch_add(1, Ordering::Relaxed).min(SHARED);
            mine.set(stripe);
        }
        stripe
    })
    // A thread on its way out, its thread-locals gone.
    .unwrap_or(SHARED)
}

#[inline]
fn count(delta: isize) {
    let stripe = stripe();
    add_to(&COUNTS[stripe].counted, stripe, delta);
    #[cfg(test)]
    if stripe < OWNED {
        let counters = &COUNTS[stripe];
        note_peak(
            counters
                .counted
                .load(Ordering::Relaxed)
                .wrapping_add(counters.aof.load(Ordering::Relaxed))
                .wrapping_add(counters.hub.load(Ordering::Relaxed)),
        );
    }
}

/// Add `delta` to `counter`, one of `stripe`'s.
#[inline(always)]
fn add_to(counter: &AtomicIsize, stripe: usize, delta: isize) {
    if stripe < OWNED {
        // This thread's own: nobody else writes it.
        counter.store(
            counter.load(Ordering::Relaxed).wrapping_add(delta),
            Ordering::Relaxed,
        );
    } else {
        counter.fetch_add(delta, Ordering::Relaxed);
    }
}

#[cfg(test)]
thread_local! {
    // The most this thread's counter has been: see `peak_during`. As
    // `MINE`, it allocates nothing to be read.
    static PEAK: Cell<isize> = const { Cell::new(isize::MIN) };
}

#[cfg(test)]
#[inline]
fn note_peak(now: isize) {
    let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
}

/// `f`'s result, and the most the calling thread had allocated at once
/// while `f` ran, over what it had when `f` began: `None` when the thread
/// has no counter of its own (see [`allocated_by_this_thread`]).
#[cfg(test)]
pub fn peak_during<R>(f: impl FnOnce() -> R) -> (R, Option<isize>) {
    let before = allocated_by_this_thread();
    if let Some(before) = before {
        PEAK.with(|peak| peak.set(before));
    }
    let out = f();
    let peak = PEAK.with(Cell::get);
    // Counted on a counter of its own throughout.
    let rise = before
        .filter(|_| allocated_by_this_thread().is_some())
        .map(|before| peak - before);
    (out, rise)
}

/// The allocator, counting. Installed as the global allocator by the
/// crate root.
pub struct Counting;

// SAFETY: every call is passed straight to `INNER`, which upholds the
// contract; the counting touches only atomics and a thread-local that needs
// no allocation.
unsafe impl GlobalAlloc for Counting {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { INNER.alloc(layout) };
        if !ptr.is_null() {
            count(layout.size() as isize);
        }
        ptr
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { INNER.alloc_zeroed(layout) };
        if !ptr.is_null() {
            count(layout.size() as isize);
        }
        ptr
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { INNER.dealloc(ptr, layout) };
        count(-(layout.size() as isize));
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { INNER.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            count(new_size as isize - layout.size() as isize);
        }
        new_ptr
    }
}

/// Count `delta` bytes as allocated (freed, if negative) by what is not the
/// global allocator: the slabs of string values (`value_slab`), which count
/// each block they hand out.
#[inline]
pub fn note(delta: isize) {
    count(delta);
}

/// Count `delta` bytes as allocated by some other thread than the calling
/// one: for a test that has the eviction it watches find other threads
/// writing meanwhile (`eviction::others_allocate`).
pub fn note_by_another_thread(delta: isize) {
    COUNTS[SHARED].counted.fetch_add(delta, Ordering::Relaxed);
}

/// Bytes allocated and not yet freed, by the whole process: what is
/// counted, and what is in flight besides ([`in_flight`]). Read for `INFO`,
/// not on a command's way.
pub fn allocated() -> usize {
    // The counters that have been given out, and the shared one.
    let total: isize = stripes()
        .map(|stripe| {
            stripe
                .counted
                .load(Ordering::Relaxed)
                .wrapping_add(stripe.aof.load(Ordering::Relaxed))
                .wrapping_add(stripe.hub.load(Ordering::Relaxed))
        })
        .fold(0isize, |sum, count| sum.wrapping_add(count));
    total.max(0) as usize
}

/// The counters given out, and the shared one.
fn stripes() -> impl Iterator<Item = &'static Stripe> {
    let owned = THREADS.load(Ordering::Relaxed).min(OWNED);
    COUNTS[..owned]
        .iter()
        .chain(std::iter::once(&COUNTS[SHARED]))
}

/// A queue whose payloads are not counted against `maxmemory` while they
/// are in it: see [`in_flight`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queue {
    /// The AOF's: records on their way to the file.
    Aof,
    /// The replication hub's: writes on their way to the replicas' queues
    /// and the backlog.
    Hub,
}

/// `delta` bytes put on `queue` (taken off it, if negative): what a write
/// hands the AOF's writer, on its way there, and the buffers writes are
/// copied into for the replication hub, whether full or empty, from when
/// they are allocated until they are freed (`replication::Run`).
///
/// The AOF and replication queues are not counted against `maxmemory`, as
/// in Redis, which leaves out its AOF buffer and its replicas' output
/// buffers: evicting keys does not reclaim this memory. `INFO` reports
/// the AOF's as `mem_aof_buffer`, and both in `mem_not_counted_for_evict`.
/// Past a cap ([`in_flight_cap`]) the rest is counted again.
///
/// Put on by the thread that queues and taken off by the one that takes,
/// each on its own counters, as the allocator counts: moved from what the
/// thread counts to what it has in flight, and back by the taker (which
/// then frees it, or keeps it, counted). A thread's counters may go below
/// nought; only the sums mean anything, and they are exact. So [`counted`]
/// reads one counter a thread, as it does with nothing in flight, and what
/// a thread queued is left out of its share ([`counted_by_this_thread`]).
#[inline]
pub fn in_flight(queue: Queue, delta: isize) {
    let stripe = stripe();
    let counters = &COUNTS[stripe];
    let counter = match queue {
        Queue::Aof => &counters.aof,
        Queue::Hub => &counters.hub,
    };
    add_to(counter, stripe, delta);
    add_to(&counters.counted, stripe, delta.wrapping_neg());
}

/// Bytes on `queue` now ([`in_flight`]): `mem_aof_buffer` in `INFO`, for
/// the AOF's.
pub fn queued(queue: Queue) -> usize {
    let total = stripes()
        .map(|stripe| match queue {
            Queue::Aof => stripe.aof.load(Ordering::Relaxed),
            Queue::Hub => stripe.hub.load(Ordering::Relaxed),
        })
        .fold(0isize, |sum, count| sum.wrapping_add(count));
    total.max(0) as usize
}

/// What the calling thread has allocated less what it has freed, while it
/// has a counter of its own (`None` once it shares the last one): unlike
/// [`allocated`], not moved by what other threads allocate meanwhile. For
/// tests that measure what an operation allocates in a process whose other
/// threads (a test harness's) allocate at the same time.
pub fn allocated_by_this_thread() -> Option<isize> {
    let stripe = MINE.try_with(Cell::get).ok()?;
    if stripe == usize::MAX {
        // Nothing counted yet: its counter, when it is given one, starts at
        // nought.
        return Some(0);
    }
    (stripe < OWNED).then(|| {
        let counters = &COUNTS[stripe];
        counters
            .counted
            .load(Ordering::Relaxed)
            .wrapping_add(counters.aof.load(Ordering::Relaxed))
            .wrapping_add(counters.hub.load(Ordering::Relaxed))
    })
}

/// Bytes allocated that deleting keys would not give back: Redis's
/// `mem_not_counted_for_evict`. `maxmemory` is measured against what is
/// allocated less these ([`counted`]).
///
/// What a snapshot keeps while it is written, which in Redis is the forked
/// child's, and outside the server's `used_memory`:
///
/// - entries the table has let go of (a key written over, deleted or
///   evicted) that a frozen snapshot still holds (`store::entry`, which
///   adds and takes away here as the table lets go of a held entry and its
///   last hold goes);
/// - what a snapshot lays out besides: the values it encodes at the cut,
///   and a full-sync or backup image built in memory ([`NotCounted`]).
///
/// And, kept apart, what is queued for replicas ([`set_replica_queued`]):
/// Redis does not count its replicas' output buffers either; and what is on
/// its way to the AOF and to the replication hub ([`in_flight`]).
///
/// Without this, a write during a snapshot found memory over the limit and
/// evicted a key, which gave nothing back while the snapshot held it, and
/// the next, until nearly every key was gone (#284).
///
/// One counter for the process: it changes only while something holds an
/// entry the table has let go of, or lays a snapshot out, never on a plain
/// write.
#[repr(align(128))]
struct Shared(AtomicIsize);
static NOT_COUNTED: Shared = Shared(AtomicIsize::new(0));

/// Count `bytes` as allocated but not to be evicted for (see
/// [`NOT_COUNTED`]); [`counted_again`] takes them back.
#[inline]
pub fn not_counted_add(bytes: usize) {
    NOT_COUNTED.0.fetch_add(bytes as isize, Ordering::Relaxed);
    let _ = LEFT_OUT_HERE.try_with(|here| here.set(here.get().wrapping_add(bytes)));
}

thread_local! {
    /// What the calling thread has counted as not to be evicted for
    /// ([`not_counted_add`]), all told: see [`counted_by_this_thread`].
    static LEFT_OUT_HERE: Cell<usize> = const { Cell::new(0) };
}

/// [`allocated_by_this_thread`], less what this thread has counted as not
/// to be evicted for: what it has added to [`counted`] (taken from it, if
/// negative), not moved by what other threads do meanwhile. A key evicted
/// here that a snapshot still holds is not freed, but is no longer counted
/// either (#284): it is given back, as far as `maxmemory` is concerned.
/// Nor is what the thread has queued for the AOF and the replicas, and not
/// yet seen taken: the `DEL` of a key it evicts adds nothing ([`in_flight`]).
/// `None` while the thread shares the last counter.
pub fn counted_by_this_thread() -> Option<isize> {
    let left_out = LEFT_OUT_HERE.try_with(Cell::get).ok()?;
    let stripe = MINE.try_with(Cell::get).ok()?;
    if stripe == usize::MAX {
        // Nothing counted yet.
        return Some((left_out as isize).wrapping_neg());
    }
    (stripe < OWNED).then(|| {
        COUNTS[stripe]
            .counted
            .load(Ordering::Relaxed)
            .wrapping_sub(left_out as isize)
    })
}

/// Take back `bytes` [`not_counted_add`] counted.
#[inline]
pub fn counted_again(bytes: usize) {
    NOT_COUNTED.0.fetch_sub(bytes as isize, Ordering::Relaxed);
}

/// What is queued for the replicas: the replication hub says, after each
/// thing it does (`replication::start_hub`).
static REPLICA_QUEUED: AtomicUsize = AtomicUsize::new(0);

/// The replication hub's word on what is queued for its replicas.
#[inline]
pub fn set_replica_queued(bytes: usize) {
    if REPLICA_QUEUED.load(Ordering::Relaxed) != bytes {
        REPLICA_QUEUED.store(bytes, Ordering::Relaxed);
    }
}

/// What the replication backlog has allocated: the replication hub says,
/// as for [`REPLICA_QUEUED`]. Not counted against `maxmemory`, as what is
/// queued for replicas is not: deleting keys gives none of it back, and
/// `repl-backlog-size` bounds it. (Redis counts its backlog, a megabyte by
/// default; ours is 64 MB by default.) `mem_replication_backlog` in `INFO`.
static BACKLOG_ALLOCATED: AtomicUsize = AtomicUsize::new(0);

/// The replication hub's word on what its backlog has allocated.
#[inline]
pub fn set_backlog_allocated(bytes: usize) {
    if BACKLOG_ALLOCATED.load(Ordering::Relaxed) != bytes {
        BACKLOG_ALLOCATED.store(bytes, Ordering::Relaxed);
    }
}

/// What the replication backlog has allocated ([`set_backlog_allocated`]).
pub fn backlog_allocated() -> usize {
    BACKLOG_ALLOCATED.load(Ordering::Relaxed)
}

/// Bytes allocated that deleting keys would not give back (see
/// [`NOT_COUNTED`]), what is queued for replicas, and what is on its way to
/// the AOF and the replication hub ([`in_flight`]) but for what is past its
/// cap ([`past_cap`]): `mem_not_counted_for_evict` in `INFO`.
pub fn not_counted() -> usize {
    let (aof, hub) = (queued(Queue::Aof), queued(Queue::Hub));
    let in_flight = aof.saturating_add(hub);
    held_besides().saturating_add(in_flight - past_cap(aof, hub, in_flight_cap()))
}

/// Of `aof` bytes on their way to the AOF and `hub` to the replication hub,
/// what is past `cap` ([`in_flight_cap`]), and counted: the room the hub
/// keeps in its buffers for the writes to come ([`HUB_ROOM_KEPT`]) is taken
/// off the hub's figure first, so that a hub that keeps up never has writes
/// refused for it, whatever the limit, and the cap is what the AOF and a
/// hub behind share.
pub fn past_cap(aof: usize, hub: usize, cap: usize) -> usize {
    aof.saturating_add(hub.saturating_sub(HUB_ROOM_KEPT))
        .saturating_sub(cap)
}

/// What is left out of what `maxmemory` is measured against, at most, of
/// what is on its way to the AOF and the replication hub now: the cap, and
/// the hub's kept room ([`past_cap`]). For the log line of a refusal.
pub fn in_flight_left_out_at_most() -> usize {
    in_flight_cap().saturating_add(queued(Queue::Hub).min(HUB_ROOM_KEPT))
}

/// How much of what is on its way to the AOF and the replication hub is not
/// counted against `maxmemory`, at most, besides the hub's kept room
/// ([`past_cap`]): an eighth of `maxmemory`, and 64 MB at least; under a
/// limit of 128 MB, half the limit. Past it (a disk that does not keep up,
/// under `appendfsync everysec` or `aof-ack-after-write no`; a replication
/// hub behind), the rest is counted, and writes that find memory over the
/// limit for it are refused with OOM rather than keys evicted
/// (`eviction::make_room`), rather than memory growing without bound.
/// Below it nothing changes.
pub fn in_flight_cap() -> usize {
    let limit = crate::RUNTIME_MAXMEMORY.load(Ordering::Relaxed);
    if limit < 2 * IN_FLIGHT_CAP_AT_LEAST {
        limit / 2
    } else {
        (limit / 8).max(IN_FLIGHT_CAP_AT_LEAST)
    }
}

/// What the replication hub has, at most, of the buffers writes are copied
/// into while it keeps up: the open one, the one it is copying, and those
/// emptied and kept to be filled again (`replication::SPARE_RUNS`), each of
/// a megabyte at most. Left out besides [`in_flight_cap`] ([`past_cap`]);
/// what it keeps empty is let go of once it has taken no writes for a
/// second.
pub const HUB_ROOM_KEPT: usize = 4 << 20;

/// [`in_flight_cap`]'s floor.
pub const IN_FLIGHT_CAP_AT_LEAST: usize = 64 << 20;

/// What is in flight past [`in_flight_cap`], as last reckoned
/// ([`reckon_in_flight_over_cap`]): counted against `maxmemory`.
static IN_FLIGHT_OVER_CAP: AtomicUsize = AtomicUsize::new(0);

/// What is in flight past its cap, as last reckoned: 0 unless the AOF or
/// the replication hub are far behind.
#[inline]
pub fn in_flight_over_cap() -> usize {
    IN_FLIGHT_OVER_CAP.load(Ordering::Relaxed)
}

/// Reckon [`in_flight_over_cap`] again: the queues' counters of every
/// thread, read now and then by [`over`], not on every command, and when
/// `maxmemory` changes (`eviction::limit_changed`), which moves the cap.
/// Kept out of line: `over` is on every command's path.
#[cold]
#[inline(never)]
pub fn reckon_in_flight_over_cap() -> usize {
    let over = past_cap(queued(Queue::Aof), queued(Queue::Hub), in_flight_cap());
    if IN_FLIGHT_OVER_CAP.load(Ordering::Relaxed) != over {
        IN_FLIGHT_OVER_CAP.store(over, Ordering::Relaxed);
    }
    over
}

/// [`not_counted`] but for what is in flight, which the threads' counters
/// leave out already.
#[inline]
fn held_besides() -> usize {
    (NOT_COUNTED.0.load(Ordering::Relaxed).max(0) as usize)
        .saturating_add(REPLICA_QUEUED.load(Ordering::Relaxed))
        .saturating_add(BACKLOG_ALLOCATED.load(Ordering::Relaxed))
}

/// What `maxmemory` is measured against: what is allocated, less what
/// deleting keys would not give back. What is in flight is left out
/// ([`in_flight`]), but for what is past its cap.
pub fn counted() -> usize {
    let total: isize = stripes()
        .map(|stripe| stripe.counted.load(Ordering::Relaxed))
        .fold(0isize, |sum, count| sum.wrapping_add(count));
    (total.max(0) as usize)
        .saturating_sub(held_besides())
        .saturating_add(in_flight_over_cap())
}

/// Bytes a snapshot laid out, not counted against `maxmemory` while this
/// lives (see [`NOT_COUNTED`]).
#[derive(Default)]
pub struct NotCounted(usize);

impl NotCounted {
    pub fn new(bytes: usize) -> Self {
        not_counted_add(bytes);
        NotCounted(bytes)
    }

    /// `bytes` more.
    pub fn add(&mut self, bytes: usize) {
        not_counted_add(bytes);
        self.0 += bytes;
    }

    /// What is counted.
    pub fn bytes(&self) -> usize {
        self.0
    }

    /// `bytes` fewer: what was laid out has been freed.
    pub fn release(&mut self, bytes: usize) {
        let bytes = bytes.min(self.0);
        counted_again(bytes);
        self.0 -= bytes;
    }

    /// Exactly `bytes` in all, whatever it was: for a buffer that grows.
    /// Nothing is touched when it is what it was: a capture asks for every
    /// key, with writes held, and the total is one cache line for all threads.
    pub fn set(&mut self, bytes: usize) {
        if bytes > self.0 {
            self.add(bytes - self.0);
        } else if bytes < self.0 {
            self.release(self.0 - bytes);
        }
    }

    /// What `other` counts, taken over without a change in what is not
    /// counted: `other` is gone, and its bytes are this one's to give back.
    pub fn absorb(&mut self, mut other: NotCounted) {
        self.0 += std::mem::take(&mut other.0);
    }
}

impl Drop for NotCounted {
    fn drop(&mut self) {
        counted_again(self.0);
    }
}

#[cfg(test)]
mod not_counted_tests {
    use super::NotCounted;

    #[test]
    fn a_count_that_grows_and_shrinks_is_what_it_was_last_set_to() {
        let mut count = NotCounted::default();
        count.set(100);
        assert_eq!(count.bytes(), 100);
        count.set(40);
        assert_eq!(count.bytes(), 40);
        count.add(10);
        count.release(5);
        assert_eq!(count.bytes(), 45);
        // More than there is: all of it, and no more.
        count.release(1000);
        assert_eq!(count.bytes(), 0);
    }

    /// The hub's kept room is left out besides the cap, and only the hub's:
    /// what is queued for the AOF has the cap and no more.
    #[test]
    fn the_hubs_kept_room_is_left_out_besides_the_cap_and_only_the_hubs() {
        use super::{HUB_ROOM_KEPT, past_cap};
        const MB: usize = 1 << 20;
        // The AOF alone: past the cap is past it.
        assert_eq!(past_cap(100 * MB, 0, 54 * MB), 46 * MB);
        assert_eq!(past_cap(54 * MB, 0, 54 * MB), 0);
        // The hub's kept room, with no cap at all.
        assert_eq!(past_cap(0, HUB_ROOM_KEPT, 0), 0);
        assert_eq!(past_cap(0, HUB_ROOM_KEPT + 1, 0), 1);
        // Both: the kept room comes off the hub's figure, not the AOF's.
        assert_eq!(past_cap(10 * MB, 2 * MB, 8 * MB), 2 * MB);
        assert_eq!(past_cap(10 * MB, HUB_ROOM_KEPT + 3 * MB, 8 * MB), 5 * MB);
    }

    #[test]
    fn a_count_taken_over_leaves_the_other_with_nothing() {
        let mut one = NotCounted::default();
        let mut other = NotCounted::default();
        one.set(30);
        other.set(12);
        one.absorb(other);
        assert_eq!(one.bytes(), 42);
    }
}

static RECENT: AtomicUsize = AtomicUsize::new(0);

/// Whether memory was near `maxmemory` the last time a command looked
/// ([`over`]).
static NEAR: AtomicBool = AtomicBool::new(false);

/// Whether memory is near `maxmemory`: within an eighth of it, or 4 MB.
///
/// The slabs of values read it to decide how much room a slab must have
/// before it is used again (`value_slab::listable`). A server at its limit
/// frees a block for every block it takes (it evicts to make room), and
/// what a slab has free is memory the process holds and cannot use until
/// the slab is taken again.
#[inline]
pub fn near_limit() -> bool {
    NEAR.load(Ordering::Relaxed)
}

/// `maxmemory` was changed: memory is not near it until a command finds
/// that it is.
pub fn limit_changed() {
    NEAR.store(false, Ordering::Relaxed);
}

thread_local! {
    static CALLS: Cell<u32> = const { Cell::new(0) };
    /// This thread's counters when it last took the sum: what it allocated,
    /// and what it put in flight.
    static SUMMED_AT: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

/// When the sum was last taken for the time gone by, in ms since the first
/// command ([`over`]).
static SUMMED_MS: AtomicU64 = AtomicU64::new(0);

/// The calling thread's counters: what it allocated, and what it put in
/// flight.
#[inline(always)]
fn own_counters() -> (isize, isize) {
    let own = &COUNTS[stripe()];
    (
        own.counted.load(Ordering::Relaxed),
        own.aof
            .load(Ordering::Relaxed)
            .wrapping_add(own.hub.load(Ordering::Relaxed)),
    )
}

/// Whether more than `limit` bytes are allocated, less what deleting keys
/// would not give back ([`counted`]): the check every command makes against
/// `maxmemory`, which has to be cheap.
///
/// The sum over the threads' counters reads a cache line of every thread, each
/// just written by its owner, and is remembered for all of them. So it is
/// taken by a thread whose own counters have moved by enough since it last
/// took it ([`moved_enough`]), and, for what no thread that runs commands
/// allocates or frees, on a 32nd call, once a millisecond for all threads
/// together. Taken by every thread on every 32nd call, it was an eighth of the
/// server's time at 48 threads (`GET` and `SET` of 100 bytes, pipelined).
///
/// Unless what is remembered is near the limit, and then it is taken every
/// time: far below the limit a figure a little old is as good as a new one,
/// and near it the command after the one that went over is the one that has to
/// see that it did.
///
/// Whether it is near is kept for the slabs: see [`near_limit`].
pub fn over(limit: usize) -> bool {
    let calls = CALLS.with(|calls| {
        let n = calls.get();
        calls.set(n.wrapping_add(1));
        n
    });
    let recent = RECENT.load(Ordering::Relaxed);
    let margin = (limit / 8).max(4 << 20);
    let near = recent.saturating_add(margin) >= limit;
    if near != NEAR.load(Ordering::Relaxed) {
        NEAR.store(near, Ordering::Relaxed);
    }
    let own = own_counters();
    let now = if near
        || moved_enough(own, SUMMED_AT.get(), margin)
        || (calls.is_multiple_of(32) && a_millisecond_since_summed())
    {
        SUMMED_AT.set(own);
        // What is in flight past its cap, reckoned again too: a sum over the
        // threads, like `counted`'s. Every 16th call near the limit, so that
        // at most 16 writes go by on stale figures there.
        if !near || calls.is_multiple_of(16) {
            reckon_in_flight_over_cap();
        }
        let now = counted();
        if now != recent {
            // Not over a sum another thread has put there meanwhile.
            let _ = RECENT.compare_exchange(recent, now, Ordering::Relaxed, Ordering::Relaxed);
        }
        now
    } else {
        recent
    };
    now > limit && still_over(limit)
}

/// Whether a thread whose counters were `then` when it last took the sum, and
/// are `own` now, is to take it again: all the threads together must not go
/// further than half of `margin` unseen, which is how far below the limit
/// memory is called near it. A thread can have moved by twice its share since
/// the sum remembered, which another thread may have taken with this one that
/// far below where it was. Never more than a megabyte a thread.
#[inline(always)]
fn moved_enough(own: (isize, isize), then: (isize, isize), margin: usize) -> bool {
    let moved = own
        .0
        .wrapping_sub(then.0)
        .unsigned_abs()
        .saturating_add(own.1.wrapping_sub(then.1).unsigned_abs());
    // Most commands move nothing much: told without the division.
    moved >= 4096
        && moved >= (margin / (4 * THREADS.load(Ordering::Relaxed).max(1))).clamp(4096, 1 << 20)
}

/// Whether the sum has not been taken for a millisecond, by any thread that
/// asked this. The one told so takes it.
#[cold]
#[inline(never)]
fn a_millisecond_since_summed() -> bool {
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    // From 1: nothing has been summed at 0.
    let now = BEGAN
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1;
    let last = SUMMED_MS.load(Ordering::Relaxed);
    now > last
        && SUMMED_MS
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
}

/// Over `limit`: the old arrays of large sets' and hashes' resizes left to
/// the background are memory only until those end. Ended now, they are not
/// what refuses a write or evicts a key (#764). Out of line, and only once
/// over: the check is on every command's path.
#[cold]
#[inline(never)]
fn still_over(limit: usize) -> bool {
    if crate::resize_background::background_pending()
        && crate::resize_background::release_transients()
    {
        let now = counted();
        RECENT.store(now, Ordering::Relaxed);
        return now > limit;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All the threads together stay within half of what "near" is below the
    /// limit before one of them takes the sum again, however they moved.
    #[test]
    fn threads_that_have_not_summed_again_stay_within_half_the_margin() {
        let threads = THREADS.load(Ordering::Relaxed).max(1);
        for margin in [4 << 20, 32 << 20, 4 << 30] {
            let most = (4096..=2 << 20)
                .step_by(4096)
                .take_while(|&moved| !moved_enough((moved, 0), (0, 0), margin))
                .last()
                .unwrap_or(0) as usize;
            // Below 4 KiB a thread never sums for what it moved.
            // Twice, for a sum another thread took in between.
            assert!(2 * most * threads <= (margin / 2).max(2 * 4096 * threads));
            assert!(moved_enough((1 << 20, 0), (0, 0), margin), "{margin}");
            // Freed, or put in flight, counts as much.
            assert!(moved_enough((0, 0), (1 << 20, 0), margin));
            assert!(moved_enough((0, 1 << 20), (0, 0), margin));
            assert!(!moved_enough((5000, 7), (5000, 7), margin));
        }
    }

    /// What a thread that runs no commands allocates is seen by one that
    /// does, soon, far below the limit.
    #[test]
    fn memory_another_thread_takes_is_seen_within_a_few_calls_and_a_moment() {
        // Far above what the process has: no call takes the sum for being
        // near.
        let limit = counted() + (4 << 30);
        assert!(!over(limit));
        let held = std::thread::spawn(|| vec![1u8; 64 << 20]).join().unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        // Counted anew each time: other tests may run beside this one.
        while RECENT.load(Ordering::Relaxed) + (8 << 20) < counted() {
            assert!(std::time::Instant::now() < until, "never seen");
            assert!(!over(limit));
        }
        drop(held);
    }

    /// A fake `/sys/kernel/mm/transparent_hugepage`: `enabled` set to
    /// `top`, and one `hugepages-<size>/enabled` for each of `sizes`.
    fn fake_sysfs(top: Option<&str>, sizes: &[(&str, &str)]) -> tempfile::TempDir {
        fn line(chosen: &str, choices: &[&str]) -> String {
            let words: Vec<String> = choices
                .iter()
                .map(|c| {
                    if *c == chosen {
                        format!("[{c}]")
                    } else {
                        (*c).to_string()
                    }
                })
                .collect();
            words.join(" ") + "\n"
        }
        let dir = tempfile::tempdir().unwrap();
        if let Some(top) = top {
            std::fs::write(
                dir.path().join("enabled"),
                line(top, &["always", "madvise", "never"]),
            )
            .unwrap();
        }
        std::fs::write(dir.path().join("defrag"), "[madvise] never\n").unwrap();
        for (size, setting) in sizes {
            let sub = dir.path().join(format!("hugepages-{size}"));
            std::fs::create_dir(&sub).unwrap();
            std::fs::write(
                sub.join("enabled"),
                line(setting, &["always", "inherit", "madvise", "never"]),
            )
            .unwrap();
        }
        dir
    }

    /// `enabled`, each page size's setting, and what [`host_thp`] makes of
    /// them.
    type HostCase<'a> = (Option<&'a str>, &'a [(&'a str, &'a str)], HostThp);

    #[test]
    fn the_host_setting_is_read_from_enabled_and_each_page_size() {
        let cases: &[HostCase] = &[
            // Before Linux 6.8: `enabled` alone.
            (Some("madvise"), &[], HostThp::Asked),
            (Some("never"), &[], HostThp::Asked),
            (Some("always"), &[], HostThp::Unasked),
            // Page sizes: `inherit` follows `enabled`.
            (
                Some("madvise"),
                &[("2048kB", "inherit"), ("64kB", "never")],
                HostThp::Asked,
            ),
            (
                Some("always"),
                &[("2048kB", "inherit"), ("64kB", "never")],
                HostThp::Unasked,
            ),
            // A smaller size given unasked on a `madvise` host.
            (
                Some("madvise"),
                &[("2048kB", "inherit"), ("64kB", "always")],
                HostThp::Unasked,
            ),
            // `always`, but no size takes it.
            (
                Some("always"),
                &[("2048kB", "madvise"), ("64kB", "never")],
                HostThp::Asked,
            ),
            (None, &[], HostThp::Unread),
        ];
        for (top, sizes, want) in cases {
            let dir = fake_sysfs(*top, sizes);
            assert_eq!(host_thp(dir.path()), *want, "{top:?} {sizes:?}");
        }
        assert_eq!(
            host_thp(std::path::Path::new("/no/such/transparent_hugepage")),
            HostThp::Unread
        );
    }

    #[test]
    fn what_disable_thp_does_on_each_kind_of_host_and_kernel() {
        use HostThp::*;
        use ThpStartup::*;
        for host in [Asked, Unasked, Unread] {
            for except_advised in [false, true] {
                // `no`: the host's setting, always.
                assert_eq!(thp_plan(false, except_advised, host), Host);
            }
            // A kernel that keeps huge pages for the ranges that ask.
            assert_eq!(thp_plan(true, true, host), ExceptAdvised);
        }
        // An older kernel: nothing to do where nothing is given unasked;
        // off for the whole process otherwise, or where it is not known.
        assert_eq!(thp_plan(true, false, Asked), HostAsked);
        assert_eq!(thp_plan(true, false, Unasked), OffUnasked);
        assert_eq!(thp_plan(true, false, Unread), OffUnread);
        assert!(OffUnasked.off_for_process() && OffUnread.off_for_process());
        for plan in [Host, ExceptAdvised, HostAsked, OffRefused] {
            assert!(!plan.off_for_process(), "{plan:?}");
        }
    }

    #[test]
    fn every_startup_plan_is_logged_with_its_reason() {
        use ThpStartup::*;
        let all = [
            Host,
            ExceptAdvised,
            HostAsked,
            OffUnasked,
            OffUnread,
            OffRefused,
        ];
        for (i, plan) in all.iter().enumerate() {
            assert!(plan.reason().starts_with("transparent huge pages: "));
            for other in &all[i + 1..] {
                assert_ne!(plan.reason(), other.reason(), "{plan:?} {other:?}");
            }
        }
        // Settings that cannot be read, on a kernel without the flag: off
        // for the whole process, and the log says why.
        let plan = thp_plan(true, false, HostThp::Unread);
        assert_eq!(plan, OffUnread);
        assert!(
            plan.reason().contains("could not be read"),
            "{}",
            plan.reason()
        );
    }

    /// Held by each test here that measures what the whole process has
    /// allocated: they move it by hundreds of megabytes, far more than the
    /// other's margin. Run at once, one's 256 MB block, or the other's
    /// blocks in flight, were counted in the other's change (#420).
    static WHOLE_PROCESS: parking_lot::Mutex<()> = parking_lot::const_mutex(());

    #[test]
    fn what_is_allocated_is_counted_and_what_is_freed_is_not() {
        let _alone = WHOLE_PROCESS.lock();
        // Other tests allocate at the same time: look for a change far
        // larger than anything they do.
        const SIZE: usize = 256 << 20;
        let before = allocated();
        let block = vec![0u8; SIZE];
        let during = allocated();
        assert!(
            during >= before + SIZE / 2,
            "{before} before, {during} with 256 MB more"
        );
        // Freed on another thread: the count is the process's, not a thread's.
        crate::cpus::spawn(move || drop(block)).join().unwrap();
        let after = allocated();
        assert!(
            after + SIZE / 2 <= during,
            "{during} with the block, {after} without"
        );
    }

    /// What a thread counts as not to be evicted for comes off its own
    /// share of memory use, as it comes off the whole (#520): a key it
    /// evicts that a snapshot holds is given back as far as `maxmemory` is
    /// concerned. Other threads' doing so does not move it.
    #[test]
    fn what_a_thread_leaves_out_comes_off_its_own_share() {
        let _alone = WHOLE_PROCESS.lock();
        const HELD: usize = 1 << 20;
        // A process gives its first threads counters of their own, and a
        // test binary that has run many tests (each on a thread of its own,
        // most starting more) has none left to give: say so, and run this
        // in a process of its own instead.
        const CHILD: &str = "KIVIDB_MEMORY_USE_TEST_CHILD";
        if counted_by_this_thread().is_none() && std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "memory_use::tests::what_a_thread_leaves_out_comes_off_its_own_share",
                    "--exact",
                    "--test-threads",
                    "1",
                ])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success(), "failed in a process of its own");
            return;
        }
        let before = counted_by_this_thread().expect("a counter of its own");
        not_counted_add(HELD);
        let after = counted_by_this_thread().unwrap();
        assert_eq!(before - after, HELD as isize);
        // Starting a thread allocates a little here, and that is all.
        crate::cpus::spawn(|| not_counted_add(HELD)).join().unwrap();
        let then = counted_by_this_thread().unwrap();
        assert!(then.abs_diff(after) < 64 << 10, "{after}, then {then}");
        counted_again(2 * HELD);
    }

    /// What a thread queues for the AOF or the hub is left out of its share
    /// until it is taken off, by whichever thread takes it; what is on the
    /// queues is the sum, whoever put it on or took it off.
    #[test]
    fn what_is_in_flight_is_left_out_until_it_is_taken() {
        let _alone = WHOLE_PROCESS.lock();
        const SENT: usize = 1 << 20;
        let before = counted_by_this_thread().expect("a counter of its own");
        let queued_before = queued(Queue::Aof);
        // Queued here: allocated, and left out as much.
        let record = vec![0u8; SENT];
        in_flight(Queue::Aof, SENT as isize);
        let sent = counted_by_this_thread().unwrap();
        assert!(sent.abs_diff(before) < 64 << 10, "{before}, then {sent}");
        // Other tests may queue meanwhile: a megabyte is far more.
        assert!(queued(Queue::Aof) >= queued_before + SENT / 2);
        // Taken and freed by another thread: this one's share is as it was,
        // and nothing is left on the queue for it.
        crate::cpus::spawn(move || {
            in_flight(Queue::Aof, -(SENT as isize));
            drop(record);
        })
        .join()
        .unwrap();
        let then = counted_by_this_thread().unwrap();
        assert!(
            then.abs_diff(before) < 64 << 10,
            "{before} before, {then} after: taken and freed elsewhere"
        );
        assert!(queued(Queue::Aof) < queued_before + SENT / 2);
        // Writes for the hub, taken on another thread.
        in_flight(Queue::Hub, SENT as isize);
        let hub_before = queued(Queue::Hub);
        assert!(hub_before >= SENT / 2);
        crate::cpus::spawn(|| in_flight(Queue::Hub, -(SENT as isize)))
            .join()
            .unwrap();
        assert!(queued(Queue::Hub) + SENT / 2 <= hub_before);
    }

    /// Many threads allocating and freeing each other's blocks at once come
    /// out even: each adds to a counter of its own, and the sum is what
    /// counts.
    #[test]
    fn threads_that_free_each_others_blocks_come_out_even() {
        let _alone = WHOLE_PROCESS.lock();
        const BLOCK: usize = 1 << 20;
        let before = allocated();
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let makers: Vec<_> = (0..8)
            .map(|_| {
                let tx = tx.clone();
                crate::cpus::spawn(move || {
                    for _ in 0..200 {
                        tx.send(vec![1u8; BLOCK]).unwrap();
                    }
                })
            })
            .collect();
        drop(tx);
        // Freed here, by a thread that allocated none of them.
        let freed = rx.iter().map(drop).count();
        for maker in makers {
            maker.join().unwrap();
        }
        assert_eq!(freed, 1600);
        let after = allocated();
        // Other tests run at the same time; 1.6 GB went through.
        assert!(
            after.abs_diff(before) < 256 << 20,
            "{before} before, {after} after"
        );
    }
}
