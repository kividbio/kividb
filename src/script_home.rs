//! Which worker serves the connections of a busy hash tag
//! (`lua-connection-affinity`, on by default).
//!
//! Scripts on one hash tag (or one key) run one at a time (`tag_locks`),
//! whatever thread their connections are on. With those connections spread
//! over the io_uring workers, each script finds the values the one before it
//! changed in another CPU's cache, and nearly every reply is handed from the
//! thread that ran the script to the thread of its connection, which sleeps
//! and is woken for it: eight BullMQ workers on one queue got 20,000 jobs a
//! second out of four workers, and 26,000 out of one. And two connections
//! that are busy on different tags may share a worker while another idles:
//! a new connection goes to the worker with the fewest (`main`), and which
//! ones will be busy is not known then.
//!
//! Scripts that run alone run one at a time all together, whatever their
//! keys: they are as those of one tag here ([`ALONE`]).
//!
//! So a tag that scripts keep busy is given a home: the worker with the
//! fewest such tags, the one it was found on if that is one of them. A
//! connection that does little else than run scripts on that tag moves
//! there, between two turns of its loop, when it has nothing under way
//! (`server_uring::handle_client`).
//!
//! On one worker everything of the tag is done one after the other: its
//! scripts, and the reads and writes of their requests and replies. Of
//! scripts sent one at a time each pays for a read and a write (4 to 8 µs),
//! more than handing it between workers costs; of scripts sent several
//! together, each pays for a part of one. So only connections that send
//! several at a time move ([`PIPELINED`]), or long ones
//! ([`READ_BRINGS_US`]). A tag that one of them uses is on one worker
//! already, which is its home as it is found.
//!
//! But several such tags may be on one worker while another has time left:
//! eight queues with a worker process each are eight connections, and four
//! workers have three of them, two, two and one as soon as two each. A home
//! that has no time left and more than one tag gives one to a worker that
//! serves it better ([`Homes::balance`]).
//!
//! One worker is not always better than several ([`Homes::better_than`]).
//! What it spends its time on is told apart as the scripts that ran on it,
//! the requests and replies of the busy tags' connections, and the rest. A
//! tag whose requests and replies cost more than handing them between workers
//! would (large ones do) is served faster by several, as is one whose home and
//! every other worker are kept busy by other connections. Such a tag gives
//! its home up, and its connections go back to where they came from.
//!
//! What bounds it: a tag that gave its home up has none for [`SPREAD_FOR`],
//! twice as long each time after, and one given another keeps it for
//! [`KEPT_FOR`], likewise; a connection moves to a home once in
//! [`KEPT_FOR`] at most after the first time, and back from it once, and
//! never without having run [`LOOK_AT`] scripts of one tag in a row. One
//! that runs no scripts never gets here.

use std::cell::OnceCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::client_registry::Activity;

/// The stripe of the scripts that run alone.
const ALONE: u32 = u32::MAX;
/// Scripts of one connection between two looks at where it is served.
const LOOK_AT: u32 = 64;
/// One script in this many has its tag worked out: a connection that
/// several queues share is found to run scripts on more than one.
const SAMPLE_EVERY: u32 = 8;
/// A script shorter than this, on average, is not moved for: reading its
/// request and writing its reply is most of its cost, and connections on
/// several workers do that at the same time.
const SCRIPT_US: u64 = 8;
/// Scripts that a read of a connection brings, on average, before it moves
/// to a home. Measured with scripts of 9 to 25 µs on one tag, from 50 and
/// 500 connections: brought one at a time, they are served up to 15 % slower
/// by one worker than by four; two at a time, 15 to 30 % faster.
const PIPELINED: u64 = 2;
/// Or what the scripts of a read take together, in µs: beside that, a read
/// and a write are little.
const READ_BRINGS_US: u64 = 45;
/// One that has moved goes back when a read brings fewer scripts than this,
/// in halves, and they take less than this, at so many looks in a row. A
/// client that has many scripts under way sends a few by themselves now and
/// then.
const UNPIPELINED_HALVES: u64 = 3;
const READ_BRINGS_LITTLE_US: u64 = 30;
const UNPIPELINED_FOR: u32 = 8;
/// What part of a CPU a tag's scripts take before it has a home.
const BUSY_PERCENT: u64 = 10;
/// How long a tag is measured for before it is given a home.
const MEASURE_FOR: Duration = Duration::from_millis(20);
/// A tag without a look for this long has no home any more.
const FORGET_AFTER: Duration = Duration::from_secs(2);
/// How long the workers' use of their CPUs is measured for at a time.
const WINDOW: Duration = Duration::from_millis(100);
/// Without a look for this long, a window says nothing of now.
const WINDOW_MAX: Duration = Duration::from_secs(1);
/// A worker that spends this part of its time, or more, on other work than
/// the busy tags' is no tag's new home.
const ROOM_PERCENT: u64 = 40;
/// A home is looked at as one that may not be the best when it has no time
/// left: it uses this part of a CPU, or more.
const FULL_PERCENT: u64 = 90;
/// Its tags' requests and replies then take this long a script, or more, and
/// this part of what the script takes. That is what a script costs more with
/// its connections on several workers: 10 to 15 µs, measured with BullMQ. It
/// is worth paying for requests that take longer to read and to answer, which
/// several workers do at the same time: those of 30 KB and more, about.
const REQUEST_US: u64 = 11;
const REQUESTS_PERCENT: u64 = 25;
/// Or it spends this part of its time on other work, while another worker,
/// no tag's home, spends less than [`IDLE_PERCENT`] on any.
const CROWDED_PERCENT: u64 = 35;
const IDLE_PERCENT: u64 = 20;
/// Or every other worker spends this part on other work, and so would the
/// home but for the scripts: the tag is better off with its share of each.
const TAKEN_PERCENT: u64 = 60;
/// Windows in a row that say so, before the tag leaves.
const CROWDED_FOR: u32 = 5;
/// A home of several tags that uses this part of a CPU has little time left:
/// its tags wait for each other.
const TIGHT_PERCENT: u64 = 75;
/// One of them goes to a worker that has this much less to do, in percent of
/// its time, with the tag than the home has now; much less if the worker has
/// as many tags as the home, since what a tag would take of a worker with
/// time for it is not known.
const LESS_PERCENT: u64 = 10;
const MUCH_LESS_PERCENT: u64 = 25;
/// And then neither gives or is given another for this many windows: the
/// connection takes a while to move, and what the two do to show it.
const RESTS_FOR: u32 = 5;
/// How long a tag keeps a home before it is given another, the first time;
/// twice as long each time after, as with [`SPREAD_FOR`].
const KEPT_FOR: Duration = Duration::from_secs(10);
/// The first home a tag of several connections is given is a guess, made as
/// the tags are found one after the other: it is put right after this long.
const GUESSED_FOR: Duration = Duration::from_secs(1);
/// How long a tag that gave its home up goes without one, the first time,
/// and how often that is doubled at most.
const SPREAD_FOR: Duration = Duration::from_secs(10);
const DOUBLED: u32 = 6;

/// What a worker counts for [`Homes::measure`], on its own thread.
#[derive(Default)]
struct Counts {
    /// The scripts that ran on it, whoever sent them, and what they took.
    scripts: AtomicU64,
    script_us: AtomicU64,
    /// Reads of the busy tags' connections, of all it made
    /// (`stats::reads_here`).
    tag_reads: AtomicU64,
}

/// Add to a count that only this thread writes.
fn add(count: &AtomicU64, n: u64) {
    count.store(count.load(Ordering::Relaxed) + n, Ordering::Relaxed);
}

thread_local! {
    /// The io_uring worker this thread is, if it is one.
    static WORKER: OnceCell<(usize, Arc<Counts>)> = const { OnceCell::new() };
}

static HOMES: OnceLock<Mutex<Homes>> = OnceLock::new();

/// This thread's worker, or `None`.
fn here() -> Option<usize> {
    WORKER.with(|worker| worker.get().map(|(at, _)| *at))
}

/// Said once by each io_uring worker as it starts: this thread is `worker`
/// of `workers`. (By `main`: the library has no workers.)
#[allow(dead_code)]
pub fn this_is(worker: usize, workers: usize) {
    // One worker serves every connection already.
    if workers < 2 {
        return;
    }
    let mut clock: libc::clockid_t = 0;
    // SAFETY: this thread's own id, and a place for the clock.
    if unsafe { libc::pthread_getcpuclockid(libc::pthread_self(), &mut clock) } != 0 {
        return;
    }
    let counts = Arc::new(Counts::default());
    let gauges = Gauges {
        clock,
        counts: Arc::clone(&counts),
        reads: crate::stats::reads_here(),
    };
    let homes = HOMES.get_or_init(|| Mutex::new(Homes::new(workers)));
    homes.lock().workers[worker] = Some(Worker::new(Some(gauges)));
    WORKER.with(|here| {
        let _ = here.set((worker, counts));
    });
}

/// A quick script ran on this thread for `us`, for one of its connections or
/// another's (`lua_vm_blocking::ran_quick`).
#[inline]
pub fn ran_here(us: u64) {
    if crate::tag_locks::connections_move() {
        WORKER.with(|worker| {
            if let Some((_, counts)) = worker.get() {
                add(&counts.scripts, 1);
                add(&counts.script_us, us);
            }
        });
    }
}

/// Where a worker's figures are read.
struct Gauges {
    /// Of its thread's CPU time. The thread runs for as long as the process.
    clock: libc::clockid_t,
    counts: Arc<Counts>,
    reads: Arc<crate::stats::Slot>,
}

/// A worker's figures, each counted since it started.
#[derive(Clone, Copy, Default)]
struct Figures {
    used_us: u64,
    scripts: u64,
    script_us: u64,
    reads: u64,
    tag_reads: u64,
}

impl Gauges {
    fn read(&self) -> Figures {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: a place for the time.
        unsafe { libc::clock_gettime(self.clock, &mut time) };
        Figures {
            used_us: time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1_000,
            scripts: self.counts.scripts.load(Ordering::Relaxed),
            script_us: self.counts.script_us.load(Ordering::Relaxed),
            reads: self.reads.count(),
            tag_reads: self.counts.tag_reads.load(Ordering::Relaxed),
        }
    }
}

/// A connection's last scripts, and its last move.
#[derive(Default)]
pub struct Scripts {
    /// The stripe of their tag (`ScriptTags::stripe`), plus one; 0 for
    /// several, or before the first; [`ALONE`].
    stripe: u32,
    ran: u32,
    us: u64,
    /// `Activity::sent_commands` and `reads_made` when the first of them had
    /// run.
    sent: u64,
    reads: u64,
    /// Looks in a row that found them sent one at a time, at a home.
    unpipelined: u32,
    /// The worker it left for the home of its tag.
    came_from: Option<usize>,
    /// When it was last told where to go.
    told: Option<Instant>,
    /// It moves to no home before; and whether it has moved to one, which
    /// does not count the first time ([`GUESSED_FOR`]).
    not_before: Option<Instant>,
    been_moved: bool,
}

impl Scripts {
    /// `cmd`, a script, has run and took `us`: the worker its connection is
    /// better served by, if that is another than this thread.
    #[inline]
    pub fn ran(&mut self, cmd: &[&[u8]], us: u64, activity: &Activity) -> Option<usize> {
        if !crate::tag_locks::connections_move() {
            return self.back();
        }
        self.us += us;
        self.ran += 1;
        if !self.ran.is_multiple_of(SAMPLE_EVERY) {
            return None;
        }
        self.sample(cmd, activity)
    }

    /// Where it was, if it has moved.
    #[inline]
    fn back(&mut self) -> Option<usize> {
        // It is there.
        if self.came_from.is_some() && self.came_from == here() {
            self.came_from = None;
        }
        self.came_from
    }

    /// Start again, with scripts of `stripe`.
    fn start(&mut self, stripe: u32, activity: &Activity) {
        (self.stripe, self.ran, self.us) = (stripe, 0, 0);
        (self.sent, self.reads) = (activity.sent_commands(), activity.reads_made());
    }

    #[cold]
    #[inline(never)]
    fn sample(&mut self, cmd: &[&[u8]], activity: &Activity) -> Option<usize> {
        let here = here()?;
        let tags =
            crate::tag_locks::script_tags(cmd).filter(|_| crate::tag_locks::parallel_scripts());
        let stripe = match &tags {
            None => ALONE,
            Some(tags) => tags.stripe().map_or(0, |stripe| stripe as u32 + 1),
        };
        if stripe == 0 || stripe != self.stripe {
            self.start(stripe, activity);
            return None;
        }
        if self.ran < LOOK_AT {
            return None;
        }
        let among = activity.sent_commands().wrapping_sub(self.sent);
        let reads = activity.reads_made().wrapping_sub(self.reads);
        let (ran, us) = (u64::from(self.ran), self.us);
        self.start(stripe, activity);
        let costs = test_costs();
        let (took, us, reads) = costs.as_ref().map_or((us, us, reads), |costs| {
            let reads = costs.reads.map_or(reads, |reads| reads * ran / 64);
            (us, costs.script_us * ran, reads)
        });
        // Its scripts are counted among them.
        if among > ran + ran / 4 || us < SCRIPT_US * ran {
            return None;
        }
        if self.came_from.is_none() {
            if ran < reads * PIPELINED && us < reads * READ_BRINGS_US {
                return None;
            }
        } else if ran * 2 >= reads * UNPIPELINED_HALVES || us >= reads * READ_BRINGS_LITTLE_US {
            self.unpipelined = 0;
        } else {
            self.unpipelined += 1;
            if self.unpipelined >= UNPIPELINED_FOR {
                self.unpipelined = 0;
                // By itself on its tag it is as well served here.
                let homes = HOMES.get()?.lock();
                return homes.gathered(stripe).then(|| self.back()).flatten();
            }
        }
        WORKER.with(|worker| {
            if let Some((_, counts)) = worker.get() {
                add(&counts.tag_reads, reads);
            }
        });
        let (look, now) = {
            let mut homes = HOMES.get()?.lock();
            let now = homes.now();
            let by = std::ptr::from_ref(activity) as usize;
            // What the tag's scripts take of a CPU. In a test they keep half
            // of one busy since the last look, short as they may be and
            // however many others are looked at in between.
            let busy = costs.map_or(took, |_| {
                let since = self.told.map_or(WINDOW, |told| now.duration_since(told));
                since.max(WINDOW).as_micros() as u64 / 2
            });
            (homes.look(stripe, busy, here, by, now), now)
        };
        self.told = Some(now);
        let to = match look {
            Look::Stay => None,
            Look::Home(home) => self
                .not_before
                .is_none_or(|time| now >= time)
                .then_some(home),
            Look::Back => self.came_from,
        };
        to.filter(|to| *to != here)
    }

    /// Its connection leaves this worker for `to`, as [`Scripts::ran`] said
    /// this turn; later scripts of the turn may have been told otherwise.
    pub fn moved(&mut self, to: usize) {
        let back = self.came_from == Some(to);
        *self = Scripts {
            // Where it was first, however many homes its tag has had.
            came_from: if back {
                None
            } else {
                self.came_from.or(here())
            },
            not_before: if back || !self.been_moved {
                self.not_before
            } else {
                self.told.map(|told| told + KEPT_FOR)
            },
            been_moved: true,
            ..Scripts::default()
        };
    }
}

/// Where a connection is to be served, by what its tag has.
#[derive(Debug, PartialEq, Eq)]
enum Look {
    Stay,
    Home(usize),
    /// The tag has given its home up: where it was before it moved there.
    Back,
}

struct Tag {
    stripe: u32,
    home: Option<usize>,
    /// When it was given the home, if that is not where it was found; and
    /// how often it has been given another.
    given: Option<Instant>,
    changed: u32,
    /// What it takes of a CPU, in percent, and what its scripts have taken
    /// since the last window.
    load: u64,
    window_us: u64,
    /// Its scripts since `since` took `us`.
    since: Instant,
    us: u64,
    looked: Instant,
    /// It gave its home up, and has none until then; and how often it has.
    spread_until: Option<Instant>,
    spread: u32,
    /// The connection that looked last, and whether another has.
    by: usize,
    several: bool,
}

struct Worker {
    gauges: Option<Gauges>,
    /// How many tags have their home here.
    tags: u32,
    /// Its figures as the window began.
    then: Figures,
    last: Option<Window>,
    /// Windows in a row after which a tag would be better off elsewhere.
    crowded: u32,
    /// Windows until another tag may be given from it or to it.
    rests: u32,
}

/// What a worker did in the last window, in percent of it.
#[derive(Clone, Copy, Default)]
struct Window {
    used: u64,
    /// The scripts that ran on it.
    scripts: u64,
    /// The rest, by whose reads it made: the busy tags' connections', and
    /// others'.
    requests: u64,
    other: u64,
    /// Not in percent: what the requests took, in µs a script.
    request_us: u64,
}

impl Worker {
    #[allow(dead_code)]
    fn new(gauges: Option<Gauges>) -> Self {
        Worker {
            gauges,
            tags: 0,
            then: Figures::default(),
            last: None,
            crowded: 0,
            rests: 0,
        }
    }

    /// The window that ends with `now` and took `wall`, if it says anything.
    fn window(&mut self, now: Figures, wall: Option<Duration>) {
        let then = std::mem::replace(&mut self.then, now);
        self.last = wall.map(|wall| {
            let wall = wall.as_micros() as u64;
            let used = now.used_us.saturating_sub(then.used_us);
            // Timed by the clock on the wall, a script that waited took more
            // than it used.
            let scripts = now.script_us.saturating_sub(then.script_us).min(used);
            let reads = now.reads.saturating_sub(then.reads).max(1);
            let tag_reads = now.tag_reads.saturating_sub(then.tag_reads).min(reads);
            let rest = used - scripts;
            let requests = rest * tag_reads / reads;
            let ran = now.scripts.saturating_sub(then.scripts).max(1);
            Window {
                used: used * 100 / wall,
                scripts: scripts * 100 / wall,
                requests: requests * 100 / wall,
                other: (rest - requests) * 100 / wall,
                request_us: requests / ran,
            }
        });
    }
}

/// The busy tags. A handful: found by going through them.
struct Homes {
    /// `None` for one that has not started, or could not.
    workers: Vec<Option<Worker>>,
    tags: Vec<Tag>,
    window: Option<Instant>,
}

impl Homes {
    #[allow(dead_code)]
    fn new(workers: usize) -> Self {
        Homes {
            workers: (0..workers).map(|_| None).collect(),
            tags: Vec::new(),
            window: None,
        }
    }

    /// The time; for a test that says what the workers do, one window after
    /// the last look.
    fn now(&self) -> Instant {
        match (test_costs(), self.window) {
            (Some(_), Some(last)) => last + WINDOW,
            _ => Instant::now(),
        }
    }

    /// Scripts of `stripe` that took `us` have run for the connection `by`,
    /// served by `here`.
    fn look(&mut self, stripe: u32, us: u64, here: usize, by: usize, now: Instant) -> Look {
        self.measure(now);
        let Some(tag) = self.tags.iter_mut().find(|tag| tag.stripe == stripe) else {
            self.tags.push(Tag {
                stripe,
                home: None,
                given: None,
                changed: 0,
                load: 0,
                window_us: us,
                since: now,
                us: 0,
                looked: now,
                spread_until: None,
                spread: 0,
                by,
                several: false,
            });
            return Look::Stay;
        };
        tag.looked = now;
        tag.window_us += us;
        if tag.by != by && !tag.several {
            tag.several = true;
            // Found where its one connection is, which may not be the best
            // place for several.
            if tag.given.is_none()
                && let Some(home) = tag.home.take()
                && let Some(worker) = &mut self.workers[home]
            {
                worker.tags -= 1;
            }
        }
        tag.by = by;
        if let Some(home) = tag.home {
            return Look::Home(home);
        }
        if tag.spread_until.is_some_and(|until| now < until) {
            (tag.since, tag.us) = (now, 0);
            return Look::Back;
        }
        tag.us += us;
        let measured = now.duration_since(tag.since);
        if measured < MEASURE_FOR {
            return Look::Stay;
        }
        let several = tag.several;
        let busy = tag.us * 100 >= measured.as_micros() as u64 * BUSY_PERCENT;
        (tag.since, tag.us) = (now, 0);
        if !busy {
            return Look::Stay;
        }
        let home = if several {
            self.with_room(here)
        } else {
            Some(here).filter(|here| self.workers[*here].is_some())
        };
        let Some(home) = home else {
            return Look::Stay;
        };
        if let Some(worker) = &mut self.workers[home] {
            worker.tags += 1;
        }
        if let Some(tag) = self.tags.iter_mut().find(|tag| tag.stripe == stripe) {
            tag.home = Some(home);
            tag.given = several.then_some(now);
        }
        Look::Home(home)
    }

    /// The workers with what they did last: number, tags, window.
    fn measured(&self) -> impl Iterator<Item = (usize, u32, Window)> {
        self.workers
            .iter()
            .enumerate()
            .filter_map(|(at, worker)| Some((at, worker.as_ref()?)))
            .filter_map(|(at, worker)| Some((at, worker.tags, worker.last?)))
    }

    /// The worker with the fewest busy tags of those with room for one: `here`
    /// if it is one of them.
    fn with_room(&self, here: usize) -> Option<usize> {
        self.measured()
            .filter(|(_, _, last)| last.other < ROOM_PERCENT)
            .min_by_key(|(at, tags, last)| (*tags, *at != here, last.other))
            .map(|(at, _, _)| at)
    }

    /// Once a window: what each worker did in it, and a tag taken from each
    /// home that is not the best for it.
    fn measure(&mut self, now: Instant) {
        let wall = self.window.map(|began| now.duration_since(began));
        if wall.is_some_and(|wall| wall < WINDOW) {
            return;
        }
        self.window = Some(now);
        let wall = wall.filter(|wall| *wall < WINDOW_MAX);
        let costs = test_costs();
        for (at, worker) in self.workers.iter_mut().enumerate() {
            let Some(worker) = worker else { continue };
            let figures = match (&costs, &worker.gauges) {
                (Some(costs), _) => costs.figures(at, worker.then, wall.unwrap_or(WINDOW)),
                (None, Some(gauges)) => gauges.read(),
                (None, None) => worker.then,
            };
            worker.window(figures, wall);
        }
        self.settle(now);
    }

    /// Whether several connections were sent to the home of `stripe`.
    fn gathered(&self, stripe: u32) -> bool {
        self.tags
            .iter()
            .find(|tag| tag.stripe == stripe)
            .is_none_or(|tag| tag.several)
    }

    /// After a window: see [`Homes::measure`].
    fn settle(&mut self, now: Instant) {
        self.forget_quiet(now);
        self.weigh();
        for worker in self.workers.iter_mut().flatten() {
            worker.rests = worker.rests.saturating_sub(1);
        }
        for at in 0..self.workers.len() {
            let better = self.better_than(at);
            if better.is_none()
                && let Some((stripe, to)) = self.balance(at, now)
            {
                let Some(worker) = &mut self.workers[at] else {
                    continue;
                };
                worker.crowded += 1;
                if worker.crowded >= CROWDED_FOR {
                    self.give(stripe, to, now);
                }
                continue;
            }
            let Some(worker) = &mut self.workers[at] else {
                continue;
            };
            worker.crowded = if better.is_some() {
                worker.crowded + 1
            } else {
                0
            };
            if let Some(to) = better
                && worker.crowded >= CROWDED_FOR
            {
                self.leave(at, to, now);
            }
        }
    }

    /// What each tag took of a CPU, its requests with its scripts: a mean
    /// that forgets half with each window.
    fn weigh(&mut self) {
        let Homes { workers, tags, .. } = self;
        for tag in tags {
            let us = std::mem::take(&mut tag.window_us);
            let last = tag
                .home
                .and_then(|home| workers[home].as_ref()?.last)
                .unwrap_or_default();
            let with_requests = (last.scripts + last.requests) * 100 / last.scripts.max(1);
            let load = us * with_requests.clamp(100, 200) / WINDOW.as_micros() as u64;
            tag.load = (tag.load + load.min(100)) / 2;
        }
    }

    /// The busy tag of `at` that another worker serves better, and which:
    /// when `at` has little time left, and another has less to do with the
    /// tag than `at` has now, or two tags fewer and little else to do.
    fn balance(&self, at: usize, now: Instant) -> Option<(u32, usize)> {
        let (_, _, home) = self.measured().find(|(i, _, _)| *i == at)?;
        // One that has just gone quiet takes nothing.
        let of = |at: usize| {
            let homed = move |tag: &&Tag| tag.home == Some(at) && tag.load > 0;
            self.tags.iter().filter(homed)
        };
        let count = of(at).count();
        let rests = |at: usize| {
            let worker = self.workers[at].as_ref();
            worker.is_none_or(|worker| worker.rests > 0)
        };
        if count < 2 || home.used < TIGHT_PERCENT || rests(at) {
            return None;
        }
        let to_less = |load: u64| {
            self.measured()
                .map(|(i, _, last)| (i, of(i).count(), last))
                .filter(|(i, _, _)| *i != at && !rests(*i))
                .filter(|(i, tags, last)| {
                    let tags_take: u64 = of(*i).map(|tag| tag.load).sum();
                    let less = if *tags < count {
                        LESS_PERCENT
                    } else {
                        MUCH_LESS_PERCENT
                    };
                    last.used + load + less <= home.used
                        || tags + 2 <= count && last.used < tags_take + ROOM_PERCENT
                })
                .min_by_key(|(_, tags, last)| (last.used, *tags))
        };
        let may_go = |tag: &&Tag| {
            let kept = match tag.changed.checked_sub(1) {
                None => GUESSED_FOR,
                Some(times) => KEPT_FOR * (1 << times.min(DOUBLED)),
            };
            tag.given
                .is_none_or(|given| now.duration_since(given) >= kept)
        };
        // The one that leaves the two most alike.
        of(at)
            .filter(may_go)
            .filter_map(|tag| {
                let (to, _, last) = to_less(tag.load)?;
                let apart = (home.used - last.used.min(home.used)).abs_diff(2 * tag.load);
                Some((apart, tag.stripe, to))
            })
            .min()
            .map(|(_, stripe, to)| (stripe, to))
    }

    /// `stripe` goes from its home to `to`.
    fn give(&mut self, stripe: u32, to: usize, now: Instant) {
        let Some(tag) = self.tags.iter_mut().find(|tag| tag.stripe == stripe) else {
            return;
        };
        let from = tag.home.replace(to);
        tag.given = Some(now);
        tag.changed += 1;
        self.count(from, Some(to));
        for at in [from, Some(to)].into_iter().flatten() {
            if let Some(worker) = &mut self.workers[at] {
                worker.rests = RESTS_FOR;
            }
        }
    }

    /// A tag has gone `from` a home `to` another.
    fn count(&mut self, from: Option<usize>, to: Option<usize>) {
        for (worker, by) in [(from, -1), (to, 1)] {
            if let Some(worker) = worker.and_then(|at| self.workers[at].as_mut()) {
                worker.tags = worker.tags.saturating_add_signed(by);
                worker.crowded = 0;
            }
        }
    }

    /// What is better for a tag than its home `at`, which has no time left:
    /// another (`Some(Some(_))`), or none (`Some(None)`). `None` if nothing
    /// is.
    fn better_than(&self, at: usize) -> Option<Option<usize>> {
        let (_, tags, home) = self.measured().find(|(i, _, _)| *i == at)?;
        if tags == 0 || home.used < FULL_PERCENT {
            return None;
        }
        // A tag of one connection is on one worker wherever it is.
        let gathered = self
            .tags
            .iter()
            .any(|tag| tag.home == Some(at) && tag.several);
        if gathered
            && home.request_us >= REQUEST_US
            && home.requests * 100 >= home.scripts * REQUESTS_PERCENT
        {
            return Some(None);
        }
        let others = || self.measured().filter(|(i, _, _)| *i != at);
        let idle = others().find(|(_, tags, last)| *tags == 0 && last.used < IDLE_PERCENT);
        if let Some((to, _, _)) = idle {
            return (home.other >= CROWDED_PERCENT).then_some(Some(to));
        }
        let taken = others().all(|(_, _, last)| last.other >= TAKEN_PERCENT);
        (gathered && taken && others().next().is_some()).then_some(None)
    }

    /// A tag whose home is `at` goes to `to`, or has none.
    fn leave(&mut self, at: usize, to: Option<usize>, now: Instant) {
        let may_leave = |tag: &&mut Tag| {
            let kept = |given| now.duration_since(given) >= KEPT_FOR;
            tag.home == Some(at)
                && if to.is_some() {
                    tag.given.is_none_or(kept)
                } else {
                    tag.several
                }
        };
        let Some(tag) = self.tags.iter_mut().find(may_leave) else {
            return;
        };
        tag.home = to;
        tag.given = Some(now);
        if to.is_none() {
            let times = 1 << tag.spread.min(DOUBLED);
            tag.spread_until = Some(now + SPREAD_FOR * times);
            tag.spread += 1;
        }
        self.count(Some(at), to);
    }

    /// Let go of the tags without a look for [`FORGET_AFTER`]; one that has
    /// given its home up, not before it may have one again.
    fn forget_quiet(&mut self, now: Instant) {
        let Homes { workers, tags, .. } = self;
        tags.retain(|tag| {
            let kept = now.duration_since(tag.looked) < FORGET_AFTER
                || tag.spread_until.is_some_and(|until| now < until);
            if !kept
                && let Some(home) = tag.home
                && let Some(worker) = &mut workers[home]
            {
                worker.tags -= 1;
            }
            kept
        });
    }
}

/// Debug builds, for tests: what a script takes and the workers do, as said
/// in the file `KIVIDB_TEST_AFFINITY` names, in place of what is measured,
/// with a window's time between two looks. What moves then, and when, does
/// not depend on the machine. The file: the µs a script takes, the reads that
/// bring 64 of them (0: as they are counted), and then for each worker the percent of its time that go to scripts, to the busy tags'
/// requests and to other work, as if a script took it 20 µs. Read at every
/// look: a test changes it as the server runs.
struct TestCosts {
    script_us: u64,
    reads: Option<u64>,
    percent: Vec<u64>,
}

impl TestCosts {
    /// The figures of worker `at` a window of `wall` after `then`: a window
    /// ends when a connection is looked at, which slow clients put off.
    fn figures(&self, at: usize, then: Figures, wall: Duration) -> Figures {
        let of = |which: usize| self.percent.get(at * 3 + which).copied().unwrap_or(0);
        let (scripts, requests, other) = (of(0), of(1), of(2));
        let us = |percent: u64| percent * wall.as_micros() as u64 / 100;
        Figures {
            used_us: then.used_us + us(scripts + requests + other),
            scripts: then.scripts + us(scripts) / 20,
            script_us: then.script_us + us(scripts),
            reads: then.reads + requests + other,
            tag_reads: then.tag_reads + requests,
        }
    }
}

#[cfg(debug_assertions)]
fn test_costs() -> Option<TestCosts> {
    static FILE: OnceLock<Option<std::ffi::OsString>> = OnceLock::new();
    let file = FILE.get_or_init(|| std::env::var_os("KIVIDB_TEST_AFFINITY"));
    let said = std::fs::read_to_string(file.as_ref()?).ok()?;
    let mut numbers = said.split_whitespace().filter_map(|n| n.parse().ok());
    Some(TestCosts {
        script_us: numbers.next()?,
        reads: numbers.next().filter(|reads| *reads > 0),
        percent: numbers.collect(),
    })
}

#[cfg(not(debug_assertions))]
#[inline(always)]
fn test_costs() -> Option<TestCosts> {
    None
}

/// Debug builds, for tests: a connection on its way to another worker takes
/// `KIVIDB_TEST_MOVE_MS`.
#[allow(dead_code)]
pub async fn on_its_way() {
    #[cfg(debug_assertions)]
    {
        static TAKES: OnceLock<Option<u64>> = OnceLock::new();
        let takes = TAKES.get_or_init(|| std::env::var("KIVIDB_TEST_MOVE_MS").ok()?.parse().ok());
        if let Some(ms) = takes {
            tokio::time::sleep(Duration::from_millis(*ms)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server, what its workers do (percent of scripts, requests of busy
    /// tags, other work) and the time.
    struct Server {
        homes: Homes,
        does: Vec<[u64; 3]>,
        now: Instant,
    }

    const IDLE: [u64; 3] = [0, 0, 0];

    impl Server {
        fn new(workers: usize) -> Self {
            let mut homes = Homes::new(workers);
            homes.workers.fill_with(|| Some(Worker::new(None)));
            Server {
                homes,
                does: vec![IDLE; workers],
                now: Instant::now(),
            }
        }

        /// Scripts of `stripe` take `percent` of a CPU for `windows`, on
        /// connections of worker `here`, looked at once in each: what the
        /// last look says.
        fn run(&mut self, stripe: u32, percent: u64, here: usize, windows: u32) -> Look {
            let mut last = Look::Stay;
            for by in 0..windows as usize {
                self.window();
                last = self.look(stripe, percent, here, by);
            }
            last
        }

        /// A window goes by.
        fn window(&mut self) {
            self.now += WINDOW;
            self.homes.window = Some(self.now);
            let costs = TestCosts {
                script_us: 0,
                reads: None,
                percent: self.does.concat(),
            };
            for (at, worker) in self.homes.workers.iter_mut().enumerate() {
                if let Some(worker) = worker {
                    worker.window(costs.figures(at, worker.then, WINDOW), Some(WINDOW));
                }
            }
            self.homes.settle(self.now);
        }

        fn look(&mut self, stripe: u32, percent: u64, here: usize, by: usize) -> Look {
            let us = percent * WINDOW.as_micros() as u64 / 100;
            self.homes.look(stripe, us, here, by, self.now)
        }

        fn tags(&self) -> Vec<Option<u32>> {
            let tags = |worker: &Option<Worker>| worker.as_ref().map(|worker| worker.tags);
            self.homes.workers.iter().map(tags).collect()
        }
    }

    /// In windows.
    fn windows(time: Duration) -> u32 {
        (time.as_millis() / WINDOW.as_millis()) as u32
    }

    #[test]
    fn busy_tags_are_spread_over_the_workers_and_keep_their_homes() {
        let mut server = Server::new(4);
        // All found on worker 2: the first stays there.
        let mut homes = Vec::new();
        for stripe in 1..=8 {
            let Look::Home(home) = server.run(stripe, 50, 2, 2) else {
                panic!("tag {stripe} has no home")
            };
            homes.push(home);
        }
        assert_eq!(homes[0], 2);
        assert_eq!(server.tags(), vec![Some(2); 4]);
        // Looked at from anywhere, busier or not, each keeps its home.
        for (stripe, home) in (1..=8).zip(&homes) {
            assert_eq!(server.run(stripe, 1, 0, 1), Look::Home(*home));
        }
    }

    #[test]
    fn a_tag_that_is_not_busy_has_no_home() {
        let mut server = Server::new(4);
        assert_eq!(server.run(1, 5, 0, 10), Look::Stay);
        assert_eq!(server.tags(), vec![Some(0); 4]);
    }

    /// Queues of one connection each: `at` where they are, `wants` what each
    /// takes of a CPU if it gets it, in percent. A worker gives each its part.
    struct Queues {
        server: Server,
        at: Vec<usize>,
        wants: Vec<u64>,
        moves: usize,
    }

    impl Queues {
        fn new(workers: usize, at: &[usize], wants: &[u64]) -> Self {
            Queues {
                server: Server::new(workers),
                at: at.to_vec(),
                wants: wants.to_vec(),
                moves: 0,
            }
        }

        /// For `time`: how many moves there were, and how many queues each
        /// worker has.
        fn run(&mut self, time: Duration) -> (usize, Vec<usize>) {
            let before = self.moves;
            for _ in 0..windows(time) {
                let on = |at: usize| -> u64 {
                    let here = self.at.iter().zip(&self.wants).filter(|(a, _)| **a == at);
                    here.map(|(_, wants)| wants).sum()
                };
                let all: Vec<u64> = (0..self.server.does.len()).map(on).collect();
                let gets = |queue: usize| self.wants[queue] * 100 / all[self.at[queue]].max(100);
                let got: Vec<u64> = (0..self.at.len()).map(gets).collect();
                // A tenth of it is requests.
                for (at, does) in self.server.does.iter_mut().enumerate() {
                    let used = all[at].min(100);
                    *does = [used * 9 / 10, used - used * 9 / 10, 0];
                }
                self.server.window();
                for (queue, got) in got.iter().enumerate().filter(|(_, got)| **got > 0) {
                    let look =
                        self.server
                            .look(queue as u32 + 1, got * 9 / 10, self.at[queue], queue);
                    if let Look::Home(home) = look
                        && home != self.at[queue]
                    {
                        self.at[queue] = home;
                        self.moves += 1;
                    }
                }
            }
            let count = |at: usize| self.at.iter().filter(|a| **a == at).count();
            let counts = (0..self.server.does.len()).map(count).collect();
            (self.moves - before, counts)
        }
    }

    const MINUTE: Duration = Duration::from_secs(60);

    /// Queues of one connection each, more of them on one worker than on
    /// another, are spread as evenly as they go, and stay then.
    #[test]
    fn tags_of_one_connection_leave_a_full_worker_for_one_with_room() {
        for (at, evenly, moves) in [
            (&[0, 0, 0, 1, 1, 2, 2, 3][..], [2, 2, 2, 2], 1),
            (&[0, 0, 0, 0, 0, 0, 0, 0], [2, 2, 2, 2], 6),
            (&[0, 0, 0], [1, 1, 1, 0], 2),
            (&[0, 0, 1, 1, 1], [2, 1, 1, 1], 2),
        ] {
            let mut queues = Queues::new(4, at, &vec![90; at.len()]);
            let (moved, mut on) = queues.run(MINUTE);
            on.sort_by(|a, b| b.cmp(a));
            assert_eq!((on.as_slice(), moved), (&evenly[..], moves), "from {at:?}");
            assert_eq!(queues.run(60 * MINUTE).0, 0, "from {at:?}");
        }
    }

    /// Where they are is as good as anywhere: a worker that is not full, one
    /// queue that fills it, two equal ones when the others have as many.
    #[test]
    fn tags_of_one_connection_stay_where_a_move_gains_nothing() {
        for (at, wants) in [
            (&[0, 0, 1][..], &[35, 35, 10][..]),
            (&[0, 1], &[100, 5]),
            (&[0, 0, 1, 1, 2, 2, 3, 3], &[90; 8]),
            (&[0, 0, 1, 2, 3], &[90; 5]),
            (&[0, 0, 1, 1, 2, 2, 3, 3], &[90, 80, 70, 95, 60, 99, 75, 85]),
        ] {
            let mut queues = Queues::new(4, at, wants);
            assert_eq!(queues.run(30 * MINUTE).0, 0, "{at:?} {wants:?}");
        }
    }

    /// The connection moves a while after its tag was given a home, and what
    /// the workers do shows it later still: no more is given meanwhile than
    /// is right.
    #[test]
    fn what_is_on_its_way_is_not_made_up_for_twice() {
        let mut server = Server::new(2);
        let mut at = [0, 0, 0, 1];
        let mut told = [None; 4];
        for window in 0..3000 {
            let on = [0, 1].map(|w| at.iter().filter(|a| **a == w).count() as u64);
            let used = on.map(|on| (on * 60).min(100));
            server.does = used.map(|u| [u, 0, 0]).to_vec();
            server.window();
            for queue in 0..4 {
                let got = 60.min(100 / on[at[queue]]);
                let look = server.look(queue as u32 + 1, got, at[queue], queue);
                if let Look::Home(home) = look
                    && home != at[queue]
                {
                    let since = *told[queue].get_or_insert(window);
                    if window - since >= 3 {
                        at[queue] = home;
                        told[queue] = None;
                    }
                }
            }
        }
        assert_eq!(at.iter().sum::<usize>(), 2, "{at:?}");
        let changed: u32 = server.homes.tags.iter().map(|tag| tag.changed).sum();
        assert_eq!(changed, 1);
    }

    /// A queue that has ended leaves its place at once: the worker it was on
    /// is given another.
    #[test]
    fn a_tag_gone_quiet_does_not_stand_in_the_way() {
        let mut queues = Queues::new(2, &[0, 0, 0, 1, 1], &[90, 90, 90, 90, 90]);
        queues.run(MINUTE);
        assert_eq!(queues.at, [0, 0, 0, 1, 1]);
        queues.wants[4] = 0;
        assert_eq!(queues.run(Duration::from_millis(1800)).0, 1);
        assert_eq!(queues.server.homes.tags.len(), 5);
        queues.run(MINUTE);
        assert_eq!(queues.server.homes.tags.len(), 4);
    }

    /// Tags of two connections each, found one after the other: homes that
    /// come out uneven are put right soon.
    #[test]
    fn the_first_homes_are_put_right() {
        let mut server = Server::new(2);
        // As if more were on the other worker when these came.
        for stripe in 1..=4 {
            for by in 0..2 {
                server.window();
                server.look(stripe, 40, 0, by);
            }
        }
        for tag in &mut server.homes.tags {
            tag.home = Some(0);
        }
        server.homes.workers[0].as_mut().unwrap().tags = 4;
        server.homes.workers[1].as_mut().unwrap().tags = 0;
        for _ in 0..windows(Duration::from_secs(4)) {
            let used = server
                .homes
                .workers
                .iter()
                .flatten()
                .map(|w| w.tags.min(2) as u64 * 50);
            server.does = used.map(|used| [used, 0, 0]).collect();
            server.window();
            for stripe in 1..=4 {
                for by in 0..2 {
                    server.look(stripe, 12, 0, by);
                }
            }
        }
        assert_eq!(server.tags(), vec![Some(2), Some(2)]);
    }

    /// Two queues of unlike size on one worker, and a small one on another:
    /// the smaller of the two goes there.
    #[test]
    fn unequal_tags_are_spread_by_what_they_take() {
        let mut queues = Queues::new(2, &[0, 0, 1], &[80, 40, 10]);
        assert_eq!(queues.run(30 * MINUTE).0, 1);
        assert_eq!(queues.at, [0, 1, 1]);
    }

    /// One that goes quiet and comes back, for longer or shorter than it is
    /// remembered: the moves stay few.
    #[test]
    fn a_tag_that_comes_and_goes_moves_the_others_seldom() {
        for quiet in [Duration::from_secs(1), Duration::from_secs(5)] {
            let mut queues = Queues::new(4, &[0, 0, 0, 1, 1, 2, 2, 3], &[90; 8]);
            queues.run(MINUTE);
            let mut moves = 0;
            for _ in 0..60 {
                queues.wants[3] = 0;
                moves += queues.run(quiet).0;
                queues.wants[3] = 90;
                moves += queues.run(quiet).0;
            }
            assert!(moves <= 60, "{moves} moves with {quiet:?}");
            queues.run(10 * MINUTE);
            assert_eq!(queues.run(10 * MINUTE), (0, vec![2; 4]));
        }
    }

    /// Other connections' work counts: a worker busy with it is given none.
    #[test]
    fn a_tag_of_one_connection_does_not_go_to_a_busy_worker() {
        let mut server = Server::new(2);
        server.does = vec![[90, 10, 0], [10, 0, 75]];
        for window in 0..3000 {
            server.window();
            for stripe in 1..=3 {
                let look = server.look(stripe, 30, 0, stripe as usize);
                assert!(matches!(look, Look::Stay | Look::Home(0)), "{window}");
            }
        }
    }

    /// Another connection of its tag comes: the tag has the home it would
    /// have had with both from the start.
    #[test]
    fn a_tag_of_one_connection_that_gets_another_is_placed_anew() {
        let mut server = Server::new(2);
        for stripe in 1..=2 {
            for _ in 0..3 {
                server.window();
                assert!(matches!(
                    server.look(stripe, 40, 0, 7),
                    Look::Stay | Look::Home(0)
                ));
            }
        }
        assert_eq!(server.tags(), vec![Some(2), Some(0)]);
        for by in 7..10 {
            server.window();
            server.look(2, 40, 0, by);
        }
        assert_eq!(server.tags(), vec![Some(1), Some(1)]);
    }

    #[test]
    fn a_tag_gone_quiet_gives_its_place_back() {
        let mut server = Server::new(2);
        assert_eq!(server.run(1, 50, 0, 2), Look::Home(0));
        assert_eq!(server.run(2, 50, 0, 2), Look::Home(1));
        server.now += 2 * FORGET_AFTER;
        assert_eq!(server.run(3, 50, 1, 2), Look::Home(1));
        assert_eq!(server.tags(), vec![Some(0), Some(1)]);
        assert_eq!(server.homes.tags.len(), 1);
    }

    #[test]
    fn a_worker_that_did_not_start_is_nobodys_home() {
        let mut server = Server::new(3);
        server.homes.workers[1] = None;
        for stripe in 1..=6 {
            assert_ne!(server.run(stripe, 50, 0, 2), Look::Home(1));
        }
        assert_eq!(server.tags(), vec![Some(3), None, Some(3)]);
    }

    /// A worker that other work keeps busy is no home; with all of them so,
    /// there is none.
    #[test]
    fn a_tag_has_no_home_on_a_busy_worker() {
        let mut server = Server::new(3);
        server.does = vec![[20, 0, 80], [0, 0, 90], [0, 0, 10]];
        assert_eq!(server.run(1, 20, 0, 2), Look::Home(2));
        assert_eq!(server.run(2, 20, 1, 2), Look::Home(2));
        let mut server = Server::new(3);
        server.does = vec![[20, 0, 70], [0, 0, 80], [0, 0, 50]];
        assert_eq!(server.run(1, 20, 0, 10), Look::Stay);
        assert_eq!(server.tags(), vec![Some(0); 3]);
    }

    /// A home with no time left for its scripts and the few requests they
    /// come in is the best one: they run one at a time anywhere.
    #[test]
    fn a_home_full_of_its_tags_scripts_is_kept() {
        let mut server = Server::new(3);
        assert_eq!(server.run(1, 60, 0, 2), Look::Home(0));
        server.does = vec![[70, 30, 0], IDLE, IDLE];
        assert_eq!(server.run(1, 60, 0, 1000), Look::Home(0));
    }

    /// One whose tags' requests and replies take longer than handing them
    /// between workers would is given up: they can be read and written on
    /// several at once. Not while it has time for them; and for longer each
    /// time.
    #[test]
    fn a_home_whose_tags_requests_take_its_time_is_given_up() {
        let mut server = Server::new(3);
        assert_eq!(server.run(1, 40, 0, 2), Look::Home(0));
        server.does[0] = [40, 45, 0];
        assert_eq!(server.run(1, 40, 0, 1000), Look::Home(0));
        let mut spread = SPREAD_FOR;
        for _ in 0..4 {
            server.does[0] = [50, 50, 0];
            assert_eq!(server.run(1, 40, 0, CROWDED_FOR - 1), Look::Home(0));
            assert_eq!(server.run(1, 40, 0, 1), Look::Back);
            assert_eq!(server.tags(), vec![Some(0); 3]);
            server.does[0] = [40, 0, 0];
            assert_eq!(server.run(1, 40, 0, windows(spread) - 1), Look::Back);
            assert_eq!(server.run(1, 40, 0, 1), Look::Home(0));
            spread *= 2;
        }
    }

    /// Other work on every worker: a home is given up, unless it has time
    /// for it, or for a moment only.
    #[test]
    fn a_home_is_given_up_when_other_work_takes_every_worker() {
        let mut server = Server::new(2);
        assert_eq!(server.run(1, 30, 0, 2), Look::Home(0));
        server.does = vec![[30, 5, 50], [0, 0, 90]];
        assert_eq!(server.run(1, 30, 0, 100), Look::Home(0));
        server.does = vec![[60, 10, 30], [0, 0, 97]];
        assert_eq!(server.run(1, 60, 0, CROWDED_FOR - 1), Look::Home(0));
        server.does = vec![[60, 10, 0], [0, 0, 97]];
        assert_eq!(server.run(1, 60, 0, 1), Look::Home(0));
        server.does = vec![[60, 10, 30], [0, 0, 97]];
        assert_eq!(server.run(1, 60, 0, CROWDED_FOR), Look::Back);
        assert_eq!(server.tags(), vec![Some(0); 2]);
    }

    /// Other work on the home, and an idle worker: that is the tag's home
    /// then, and for a while whatever comes.
    #[test]
    fn a_crowded_home_is_changed_for_an_idle_one() {
        let mut server = Server::new(3);
        assert_eq!(server.run(1, 60, 0, 2), Look::Home(0));
        server.does = vec![[50, 10, 40], [0, 0, 40], IDLE];
        let kept = windows(KEPT_FOR);
        assert_eq!(server.run(1, 60, 0, kept - 1), Look::Home(0));
        assert_eq!(server.run(1, 60, 0, 1), Look::Home(2));
        assert_eq!(server.tags(), vec![Some(0), Some(0), Some(1)]);
        server.does = vec![IDLE, [0, 0, 40], [50, 10, 40]];
        assert_eq!(server.run(1, 60, 2, kept - 1), Look::Home(2));
        assert_eq!(server.run(1, 60, 2, 1), Look::Home(0));
        assert_eq!(server.tags(), vec![Some(1), Some(0), Some(0)]);
    }

    /// The rest of a worker's time is shared out by whose reads it made.
    #[test]
    fn a_window_tells_requests_from_other_work() {
        let mut worker = Worker::new(None);
        let figures = Figures {
            used_us: 100_000,
            scripts: 1_000,
            script_us: 40_000,
            reads: 300,
            tag_reads: 100,
        };
        worker.window(figures, Some(WINDOW));
        let last = worker.last.unwrap();
        let got = [last.used, last.scripts, last.requests, last.other];
        assert_eq!(got, [100, 40, 20, 40]);
        assert_eq!(last.request_us, 20);
    }

    /// A connection that has moved to a home moves to no other for a while.
    #[test]
    fn a_connection_moves_to_a_home_once_in_a_while() {
        let now = Instant::now();
        let mut scripts = Scripts {
            told: Some(now),
            ..Scripts::default()
        };
        // The first may be to a home that is put right.
        scripts.moved(2);
        assert_eq!(scripts.not_before, None);
        scripts.told = Some(now);
        scripts.moved(3);
        assert_eq!(scripts.not_before, Some(now + KEPT_FOR));
        scripts.came_from = Some(1);
        scripts.told = Some(now + WINDOW);
        scripts.moved(1);
        assert_eq!(scripts.came_from, None);
        assert_eq!(scripts.not_before, Some(now + KEPT_FOR));
    }

    /// This thread is worker `at`.
    fn on_worker(at: usize) {
        WORKER.with(|here| assert!(here.set((at, Arc::default())).is_ok()));
    }

    /// Told to go to a home, and then, in the same turn, that the tag has
    /// given it up: it goes to the home, and from there it goes back.
    #[test]
    fn a_move_to_a_home_is_one_whatever_was_said_after() {
        std::thread::spawn(|| {
            on_worker(1);
            let mut scripts = Scripts {
                told: Some(Instant::now()),
                ..Scripts::default()
            };
            // The last look said `Back`; the turn goes by the first, home 2.
            scripts.moved(2);
            assert_eq!(scripts.came_from, Some(1));
            // A second home, and back to where it was first.
            scripts.moved(3);
            assert_eq!(scripts.came_from, Some(1));
            scripts.moved(1);
            assert_eq!(scripts.came_from, None);
        })
        .join()
        .unwrap();
    }

    /// Switched off, a connection is sent back to where it was, and not to
    /// the worker it is on.
    #[test]
    fn switched_off_a_connection_goes_back_once() {
        std::thread::spawn(|| {
            on_worker(1);
            let mut scripts = Scripts::default();
            assert_eq!(scripts.back(), None);
            scripts.came_from = Some(2);
            assert_eq!(scripts.back(), Some(2));
            assert_eq!(scripts.back(), Some(2));
            scripts.came_from = Some(1);
            assert_eq!(scripts.back(), None);
            assert_eq!(scripts.came_from, None);
        })
        .join()
        .unwrap();
    }
}
