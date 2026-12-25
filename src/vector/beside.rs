//! Vectors written while KNN searches keep the workers busy (#1209).
//!
//! A worker runs the commands of its connections one after another. With
//! more searches sent than the workers have time for, a write waits for the
//! searches of its worker's other connections: eight of 5.8 ms each, with 32
//! connections searching over 4 workers, and the write behind them is
//! answered after 44 ms. And an HNSW write that links its own vector takes
//! some 2 ms more at 1,536 dimensions.
//!
//! So while vectors are written, and KNN searches with the links made in the
//! writes take half the workers' time or more, the searches at least a tenth
//! ([`busy`]), both leave the worker, for threads kept for them, as many as
//! there are workers (`deferred::search_pool`):
//!
//! - a KNN `FT.SEARCH` is run again there, its connection waiting for it
//!   (`deferred::search_elsewhere`), so that the worker is free for the
//!   write;
//! - the link of a written vector: the vector waits in its graph's backlog
//!   (`backlog`), where every search measures it, and the write is answered.
//!   Not with `search-index-threads 0`, which says a write links its own.
//!
//! The threads' time is shared between the two (`deferred::Shares`): while
//! searches wait, the links have a third of it, and all of it while none
//! does, whatever one of each takes. What waits is bounded: a search a
//! connection, and a backlog's worth of links for each graph. A write that
//! finds as many vectors waiting as there are threads is answered once a link
//! has ended for it (`backlog::Room`), its worker free meanwhile, so a writer
//! with no pace of its own writes at the pace of the links. Where the write
//! cannot wait (in `EXEC`, a script, a replica's stream) and finds the backlog
//! full, it links its own vector, in the links' share; in `EXEC` once the
//! transaction has ended, so that all of its vectors may wait until then.
//!
//! A write to a FLAT index in a transaction, or in a script that runs alone,
//! does not count ([`note_flat_write`]). It has nothing to link, and it waits
//! for the searches running on the other threads to end before it runs alone,
//! and none starts meanwhile. On the workers, transactions wait behind searches
//! and run several in a row; with the searches away each stops them on its own.
//! With 64 searchers and 500 transactions a second on 2 threads, a FLAT index
//! was searched a fifth less often, with a quarter of the CPU time idle.
//!
//! Only once those searches take [`LONG_NS`] on average: shorter ones, and the
//! links beside them, stay where they are, for the handover would cost more
//! than their turn keeps a write waiting.
//!
//! Once they have left, the searches' tenth is enough for them to stay away,
//! and they count as long until they take less than two thirds of
//! [`LONG_NS`], so that a load near either line does not cross it back and
//! forth. The links count beside the searches because several writers' links
//! take the time searches would have: counted alone, the searches of a server
//! that is wholly busy came to a little less than half of it in one run and a
//! little more in the next. With as many writers as searchers at 1,536
//! dimensions the searches have a quarter of it, so the line for them alone
//! is well below that.
//!
//! With no vector written in the last [`WRITTEN_MS`], a search costs one
//! look at the clock more and runs where it did.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicU64, AtomicUsize};
use std::time::Instant;

/// How long after a vector was written the searches are still beside writes.
const WRITTEN_MS: u64 = 1000;
/// Over how long the searches' share of the workers' time is taken.
const WINDOW_MS: u64 = 50;
/// How long a window that found the workers busy speaks for.
const BUSY_MS: u64 = 250;
/// What a search takes on average for searches, and the links beside them, to
/// leave the workers. The handover costs what it costs, however short the
/// search: with 128 dimensions, where a search of all the documents takes
/// 0.12 ms and a link 0.35, the server did less of both beside eight writers
/// with the two away than with neither, and a write behind eight searches as
/// short is answered in a millisecond anyway.
const LONG_NS: u64 = 300_000;

/// Written by every vector write and read by every search: each on cache
/// lines of its own, apart from what the searches write.
#[repr(align(128))]
struct Padded(AtomicU64);

/// When a vector was last written, in [`now_ms`]; 0 for never.
static WRITTEN_AT: Padded = Padded(AtomicU64::new(0));
/// Until when the workers count as busy with searches.
static BUSY_UNTIL: Padded = Padded(AtomicU64::new(0));
/// Whether searches are long enough to leave.
static LONG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The window's start, and the searches that ended in it: their time, and
/// how many.
static WINDOW_FROM: Padded = Padded(AtomicU64::new(0));
static WINDOW_NS: AtomicU64 = AtomicU64::new(0);
static WINDOW_COUNT: AtomicU64 = AtomicU64::new(0);
/// The time links made in the writes took in it.
static WINDOW_LINKS_NS: AtomicU64 = AtomicU64::new(0);

/// The server's worker threads ([`configure`]).
static WORKERS: AtomicUsize = AtomicUsize::new(0);

/// Say how many worker threads serve the clients, at startup.
pub fn configure(workers: usize) {
    WORKERS.store(workers, Relaxed);
}

/// The server's worker threads, one at least.
pub(crate) fn workers() -> usize {
    WORKERS.load(Relaxed).max(1)
}

/// Milliseconds since the first call, from 1 up.
fn now_ms() -> u64 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// A command writes a vector to an index.
pub(crate) fn note_write() {
    let now = now_ms();
    if WRITTEN_AT.0.load(Relaxed) != now {
        WRITTEN_AT.0.store(now, Relaxed);
    }
}

/// A command writes a vector to a FLAT index: [`note_write`], but for one that
/// runs alone, which searches off the workers would only be stopped by.
pub(crate) fn note_flat_write() {
    if !crate::command_gate::alone_on_this_thread() {
        note_write();
    }
}

/// A write linked its own vector, in `took`.
pub(super) fn note_link(took: std::time::Duration) {
    WINDOW_LINKS_NS.fetch_add(took.as_nanos() as u64, Relaxed);
}

fn written_lately(now: u64) -> bool {
    let at = WRITTEN_AT.0.load(Relaxed);
    at != 0 && now.saturating_sub(at) <= WRITTEN_MS
}

/// Whether KNN searches and links beside them keep the workers busy, or would
/// if they had not left them.
pub(crate) fn busy() -> bool {
    LONG.load(Relaxed) && BUSY_UNTIL.0.load(Relaxed) > now_ms()
}

/// Whether a KNN search about to run is to leave its worker.
pub(crate) fn searches_leave() -> bool {
    let now = now_ms();
    written_lately(now) && BUSY_UNTIL.0.load(Relaxed) > now && LONG.load(Relaxed)
}

/// A KNN search beside writes, timed from here until it is dropped.
pub(crate) struct Timed(Instant);

/// Time the search that starts now, if vectors were written lately.
pub(crate) fn time_search() -> Option<Timed> {
    written_lately(now_ms()).then(|| Timed(Instant::now()))
}

impl Drop for Timed {
    fn drop(&mut self) {
        WINDOW_NS.fetch_add(self.0.elapsed().as_nanos() as u64, Relaxed);
        WINDOW_COUNT.fetch_add(1, Relaxed);
        let now = now_ms();
        let from = WINDOW_FROM.0.load(Relaxed);
        if now.saturating_sub(from) < WINDOW_MS
            || WINDOW_FROM
                .0
                .compare_exchange(from, now, Relaxed, Relaxed)
                .is_err()
        {
            return;
        }
        let took = WINDOW_NS.swap(0, Relaxed);
        let count = WINDOW_COUNT.swap(0, Relaxed).max(1);
        let links = WINDOW_LINKS_NS.swap(0, Relaxed);
        let long = LONG.load(Relaxed);
        if is_long(long, took / count) != long {
            LONG.store(!long, Relaxed);
        }
        let away = BUSY_UNTIL.0.load(Relaxed) > now;
        if keep_busy(away, took, links, now - from, workers()) {
            BUSY_UNTIL.0.store(now + BUSY_MS, Relaxed);
        }
    }
}

/// Whether searches of `average` ns are long enough to leave; `long`: they were
/// so far, and are until they take less than two thirds of [`LONG_NS`].
fn is_long(long: bool, average: u64) -> bool {
    average >= if long { LONG_NS / 3 * 2 } else { LONG_NS }
}

/// Whether searches that took `searches` ns in `window_ms`, and links that took
/// `links` in the writes, keep `workers` threads busy; `away`: they have left
/// them already.
fn keep_busy(away: bool, searches: u64, links: u64, window_ms: u64, workers: usize) -> bool {
    let all = u128::from(window_ms) * 1_000_000 * workers as u128;
    let (searches, links) = (u128::from(searches), u128::from(links));
    searches * 10 >= all && (away || (searches + links) * 2 >= all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_the_workers_time_is_busy() {
        // 50 ms of 4 workers: 200 ms, of which half is 100.
        let ms = 1_000_000;
        assert!(keep_busy(false, 100 * ms, 0, 50, 4));
        assert!(!keep_busy(false, 100 * ms - 1, 0, 50, 4));
        // Links in the writes count, beside a tenth of searches.
        assert!(keep_busy(false, 60 * ms, 40 * ms, 50, 4));
        assert!(keep_busy(false, 20 * ms, 80 * ms, 50, 4));
        assert!(!keep_busy(false, 19 * ms, 150 * ms, 50, 4));
        // Once away, a tenth is enough.
        assert!(keep_busy(true, 20 * ms, 0, 50, 4));
        assert!(!keep_busy(true, 19 * ms, 0, 50, 4));
        // A window that began long ago says nothing of now.
        assert!(!keep_busy(false, 50 * ms, 50 * ms, 60_000, 1));
    }

    #[test]
    fn searches_near_the_line_do_not_cross_it_back_and_forth() {
        assert!(!is_long(false, LONG_NS - 1));
        assert!(is_long(false, LONG_NS));
        assert!(is_long(true, LONG_NS / 3 * 2));
        assert!(!is_long(true, LONG_NS / 3 * 2 - 1));
    }
}
