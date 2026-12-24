//! Long work moved off an io_uring worker, its connection waiting for it (#762).
//!
//! On the io_uring I/O model each worker thread has its own ring and serves
//! its own connections. A command that runs for a long time on it (`KEYS`
//! over millions of keys, the free of a hash of millions of fields after
//! `DEL`) used to hold up every other connection of that thread for as
//! long: about one connection in N. `helpers::long_work` hands the Tokio
//! runtime's other tasks to another thread meanwhile (#754); a ring thread
//! has nobody to hand its connections to.
//!
//! So the work is moved instead, to a small pool of threads of its own, and
//! the connection waits for it (`server_uring`), while its thread serves the
//! others. The connection reads its next command, and writes the reply, only
//! once the work is done: each connection's replies keep their order, and a
//! client that has shut its side for writing gets every reply, as when the
//! command ran on its thread.
//!
//! What moves is the work, not the locks it holds: a command run on the
//! pool holds the command gate shared, and `HGETALL`, `SMEMBERS`, `LRANGE`
//! and `SORT` hold their key's shard and value for reading while they build
//! the reply, as they did on the ring thread. A write to that shard, or a
//! command that takes the command gate alone, still waits for them, and its
//! own ring thread with it. Two kinds of work move:
//!
//! - A command that only reads, and finds it is long before it has done
//!   anything ([`run_elsewhere`]): `KEYS`, `SCAN` with a huge `COUNT`,
//!   `HGETALL`, `SMEMBERS`, `LRANGE` and `SORT` without `STORE` over
//!   millions of elements. It stops, and is run again whole on the pool,
//!   with its connection's state, as a script that is sent to a thread of
//!   its own runs. What it is counted and timed as (`INFO commandstats`,
//!   `LATENCY`) is that run; the slow log has the whole wait.
//! - The free of a big value `DEL` let go of, of one key or several
//!   ([`free_weighed`]). The write is done, and
//!   propagated, where it ran, as before: only where the memory is freed
//!   changed. The reply waits for the free, as Redis frees before it
//!   replies (`lazyfree-lazy-user-del no`). On the Tokio I/O model the free
//!   runs the same way, out of the command's gates, as other long work does
//!   (`helpers::long_work`).
//!
//! Neither moves inside `MULTI`/`EXEC`, a script, or a command that holds
//! the command gate alone (a read that does), which have no connection to
//! wait (`Ctx::blocking` is `None`, or the gate is held): those run where
//! they are, as before. A read that names a key does not move in cluster
//! mode: it would be routed again, its `ASKING` already used up.

use crate::commands::blocking::BlockingCtl;
use crate::commands::ctx::{AofSender, Ctx};
use crate::cpus::BuilderExt as _;
use crate::types::KiviDBValue;
use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Duration;

thread_local! {
    /// Whether this thread is an io_uring worker: its connections wait for
    /// work sent to the pool.
    static RING: Cell<bool> = const { Cell::new(false) };
    /// Whether this thread is running a command sent to the pool.
    static ELSEWHERE: Cell<bool> = const { Cell::new(false) };
}

/// Called once by each io_uring worker thread, before it serves anyone.
pub fn mark_ring_thread() {
    RING.with(|ring| ring.set(true));
}

/// Whether this thread is an io_uring worker ([`mark_ring_thread`]).
pub(crate) fn on_ring_thread() -> bool {
    RING.with(|ring| ring.get())
}

/// Whether the command this thread runs was sent here to be run again
/// ([`run_elsewhere`]): it was shown to `MONITOR` when it arrived.
pub fn running_elsewhere() -> bool {
    ELSEWHERE.with(|elsewhere| elsewhere.get())
}

// ── The pool ────────────────────────────────────────────────────────────────

type Job = Box<dyn FnOnce() + Send>;

struct Pool {
    queue: parking_lot::Mutex<Queue>,
    ready: parking_lot::Condvar,
    /// Its threads' name, and the most it starts.
    name: &'static str,
    most: usize,
}

struct Queue {
    /// By kind: work a command sent here ([`SEARCH`], the only one on
    /// [`pool`]), and links of vectors ([`LINK`]).
    jobs: [VecDeque<Job>; 2],
    shares: Shares,
    /// Threads started, and of them those waiting for a job.
    threads: usize,
    idle: usize,
}

/// At most one thread for each CPU, started as they are needed and kept:
/// a thread that runs commands takes a slot of the command gate and of the
/// write gate for good (#757), so they are not made anew.
fn max_threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().max(2))
}

fn pool() -> &'static Pool {
    static POOL: std::sync::OnceLock<Pool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| Pool::new("kividb-long", max_threads()))
}

/// The threads KNN searches and links go to while both keep the workers busy
/// (`vector::beside`): as many as there are workers, so that the searches
/// take no more CPUs than `--threads` gives them on the workers. Apart from
/// [`pool`], whose jobs do not wait behind searches.
fn search_pool() -> &'static Pool {
    static POOL: std::sync::OnceLock<Pool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| Pool::new("kividb-search", crate::vector::beside::workers()))
}

/// Of a thread's time, in hundredths, what links get while searches wait
/// ([`Shares`]): a third. On 4 threads at 1,536 dimensions, where a link takes
/// 2 ms, that is some 600 writes a second beside any number of searches; with
/// a quarter, a writer that asks for 500 falls short beside searches of 6 ms.
/// It does not depend on whether writers wait for room: a share that shrank
/// when they do would keep them waiting, so that a writer that asked for a
/// little more got much less.
const LINKS_SHARE: i64 = 33;
/// How far one kind may fall behind the other in time given, in ns of
/// [`Shares`]' reckoning, and still be made up for: what it did not ask for
/// while it had nothing queued is not kept for it beyond this.
const KEPT: i64 = 20_000_000;
/// How far ahead links made by the writes themselves can put the links:
/// past this, one of the pool's runs again.
const MOST_AHEAD: i64 = 4 * KEPT;

/// How links and searches share a pool's threads: by the time they take, not
/// by how many there are, for a link may take many times as long as a search,
/// or less. Each kind has the time it was given, divided by its share, and
/// where both wait the one with less of it runs. So while searches wait, links
/// have [`LINKS_SHARE`] of the time, on one thread as on many; where only one
/// kind waits, it has all of it; and neither waits for ever, since the
/// other's figure goes up with each of its jobs.
#[derive(Default)]
struct Shares {
    /// The time given, divided by the share, of searches and of links.
    given: [i64; 2],
    /// What one took on average: charged when it starts, and put right when
    /// it ends, so that the other threads see it meanwhile.
    average: [i64; 2],
}

const SEARCH: usize = 0;
const LINK: usize = 1;

impl Shares {
    fn weighed(kind: usize, ns: i64) -> i64 {
        ns * 100 / [100 - LINKS_SHARE, LINKS_SHARE][kind]
    }

    /// The first of `kind` is queued, where none waited.
    fn back(&mut self, kind: usize) {
        self.given[kind] = self.given[kind].max(self.given[1 - kind] - KEPT);
    }

    /// Which kind runs next, both waiting.
    fn next(&self) -> usize {
        usize::from(self.given[LINK] < self.given[SEARCH])
    }

    /// One of `kind` starts: what it is charged.
    fn start(&mut self, kind: usize) -> i64 {
        let charged = self.average[kind];
        self.given[kind] += Self::weighed(kind, charged);
        charged
    }

    /// It ended, after `took` ns.
    fn end(&mut self, kind: usize, charged: i64, took: i64) {
        self.given[kind] += Self::weighed(kind, took - charged);
        self.average[kind] += (took - self.average[kind]) / 8;
    }

    /// A write linked its own vector, in `took` ns of its worker's time.
    fn linked_in_a_write(&mut self, took: i64) {
        self.given[LINK] = (self.given[LINK] + Self::weighed(LINK, took))
            .min(self.given[SEARCH] + MOST_AHEAD)
            .max(self.given[LINK]);
    }
}

impl Queue {
    /// The next job to run, its kind, and what it is charged.
    fn next(&mut self) -> Option<(Job, usize, i64)> {
        let kind = match (self.jobs[SEARCH].is_empty(), self.jobs[LINK].is_empty()) {
            (false, false) => self.shares.next(),
            (true, _) => LINK,
            (_, true) => SEARCH,
        };
        let job = self.jobs[kind].pop_front()?;
        let charged = self.shares.start(kind);
        Some((job, kind, charged))
    }
}

impl Pool {
    fn new(name: &'static str, most: usize) -> Self {
        Pool {
            queue: parking_lot::Mutex::new(Queue {
                jobs: [VecDeque::new(), VecDeque::new()],
                shares: Shares::default(),
                threads: 0,
                idle: 0,
            }),
            ready: parking_lot::Condvar::new(),
            name,
            most,
        }
    }

    fn submit(&'static self, job: Job, kind: usize) {
        let mut queue = self.queue.lock();
        if queue.jobs[kind].is_empty() {
            queue.shares.back(kind);
        }
        queue.jobs[kind].push_back(job);
        // An idle thread for each job: one woken for a job before this is
        // counted as idle until it runs.
        if queue.idle >= queue.jobs[SEARCH].len() + queue.jobs[LINK].len() {
            drop(queue);
            self.ready.notify_one();
            return;
        }
        if queue.threads < self.most {
            let started = std::thread::Builder::new()
                .name(self.name.into())
                .spawn_released(move || self.work());
            match started {
                Ok(_) => queue.threads += 1,
                // The job waits for a thread that is busy, if there is one.
                Err(e) if queue.threads > 0 => {
                    crate::log_warn!("could not start a thread for long commands: {e}");
                }
                // None: it runs here, as it would have without the pool.
                Err(e) => {
                    crate::log_warn!("could not start a thread for long commands: {e}");
                    let job = queue.jobs[kind].pop_back().expect("pushed above");
                    drop(queue);
                    job();
                }
            }
        }
    }

    fn work(&self) {
        let mut queue = self.queue.lock();
        loop {
            match queue.next() {
                Some((job, kind, charged)) => {
                    drop(queue);
                    let started = std::time::Instant::now();
                    // A panic is the command's, and its connection is told
                    // (the reply's sender is dropped): the thread goes on.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    let took = started.elapsed().as_nanos() as i64;
                    queue = self.queue.lock();
                    queue.shares.end(kind, charged, took);
                }
                None => {
                    queue.idle += 1;
                    self.ready.wait(&mut queue);
                    queue.idle -= 1;
                }
            }
        }
    }
}

/// Run `f` on the pool. What it returns comes back through the receiver;
/// if it panicked, the receiver says so.
pub fn spawn<R: Send + 'static>(
    f: impl FnOnce() -> R + Send + 'static,
) -> tokio::sync::oneshot::Receiver<R> {
    spawn_on(pool(), f)
}

fn spawn_on<R: Send + 'static>(
    pool: &'static Pool,
    f: impl FnOnce() -> R + Send + 'static,
) -> tokio::sync::oneshot::Receiver<R> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    pool.submit(
        Box::new(move || {
            let _ = tx.send(f());
        }),
        SEARCH,
    );
    rx
}

/// Run `link`, of a vector that waits in its graph's backlog, on the threads
/// searches run on meanwhile (`vector::beside`), in the links' share of their
/// time ([`Shares`]).
pub(crate) fn link_beside_searches(link: impl FnOnce() + Send + 'static) {
    search_pool().submit(Box::new(link), LINK);
}

/// Run `link` here, in a write that can neither leave its vector to
/// [`link_beside_searches`] nor wait for room: its time comes off the links'
/// share.
pub(crate) fn link_in_a_write(link: impl FnOnce()) {
    let started = std::time::Instant::now();
    link();
    let took = started.elapsed().as_nanos() as i64;
    search_pool().queue.lock().shares.linked_in_a_write(took);
}

/// Whether a command left what [`beside`] waits for.
pub(crate) fn is_beside(offload: &Offload) -> bool {
    matches!(offload, Offload::Search(_) | Offload::Room(_))
}

/// Wait for what a command beside searches left: the reply of a search run
/// elsewhere, with `env` and `at` as [`run_search`] takes them, or room in a
/// graph's backlog, for a write whose reply is `response`.
pub(crate) async fn beside(
    offload: Offload,
    env: impl FnOnce() -> ClientExecEnv,
    at: (usize, bool, u8),
    response: Vec<u8>,
) -> Vec<u8> {
    match offload {
        Offload::Search(cmd) => run_search(cmd, env(), at).await,
        Offload::Room(room) => {
            room.wait().await;
            response
        }
        _ => response,
    }
}

/// Run a search that left its worker ([`Offload::Search`]) with its
/// connection's `env`, database, `aof_enabled` and protocol: its reply.
pub(crate) async fn run_search(
    cmd: Vec<Vec<u8>>,
    env: ClientExecEnv,
    (db, aof_enabled, resp): (usize, bool, u8),
) -> Vec<u8> {
    spawn_on(search_pool(), move || {
        crate::command_gate::after_takers(Duration::from_millis(50));
        env.run_sent_here(cmd, db, aof_enabled, resp)
    })
    .await
    .unwrap_or_else(|_| crate::resp::write::resp_error("ERR the command could not be run"))
}

// ── What a command hands its connection ────────────────────────────────────

/// Work a command left for its connection to have done elsewhere, and to
/// wait for, before its reply (`BlockingWait::offload`).
pub enum Offload {
    /// Run the command again, whole, on the pool: its reply is that run's.
    /// The command as it was sent.
    Rerun(Vec<Vec<u8>>),
    /// [`Self::Rerun`], on a thread of its own: a command that waits (a slot
    /// takeover waits up to seconds for the AOF and the replicas), and is not
    /// to hold up a thread of the pool, which other commands' work shares.
    RerunAlone(Vec<Vec<u8>>),
    /// [`Self::Rerun`] of a KNN search, on the threads kept for searches
    /// beside writes ([`search_elsewhere`]).
    Search(Vec<Vec<u8>>),
    /// The write has run: its reply waits until the graph's backlog, which it
    /// found with enough in it, has room (`vector::backlog`).
    Room(crate::vector::backlog::Room),
    /// Free these values on the pool: the reply is the command's own.
    Free(Freeing),
    /// The command has run, and its reply is what comes here once other nodes
    /// have answered (`cluster::ddl::spread`).
    Answer(tokio::sync::oneshot::Receiver<Vec<u8>>),
    /// Not work for another thread: a `GET` has run, and its connection
    /// writes this value after its reply (`big_reply`), having taken it with
    /// `BlockingWait::take_value`.
    Value(crate::types::SharedBytes),
}

impl Offload {
    /// Whether the command is to be run again elsewhere: it has not run here.
    pub fn runs_again(&self) -> bool {
        matches!(self, Self::Rerun(_) | Self::RerunAlone(_) | Self::Search(_))
    }
}

/// Values a write let go of, to be freed before its reply.
pub struct Freeing {
    values: Vec<KiviDBValue>,
    effort: u64,
    /// The values' memory, not counted against `maxmemory` from the moment
    /// their keys were deleted until they are freed: they are gone, and no
    /// key is evicted, nor any write refused, for them meanwhile.
    held: crate::memory_use::NotCounted,
}

impl Freeing {
    /// Free here and now: on Tokio, as long work (`helpers::long_work`).
    pub fn free_here(self) {
        let Freeing {
            values,
            effort,
            held,
        } = self;
        // For a test: a free held until `failpoint.deferred-free-held.<n>`
        // is removed (`KIVIDB_TEST_FAILPOINTS`).
        crate::aof::failpoint("deferred-free-held");
        crate::commands::helpers::long_work(effort as usize, move || {
            drop(values);
            drop(held);
        });
    }

    /// Free on the pool; the receiver says when it is done.
    pub fn free_elsewhere(self) -> tokio::sync::oneshot::Receiver<()> {
        let Freeing { values, held, .. } = self;
        spawn(move || {
            crate::aof::failpoint("deferred-free-held");
            drop(values);
            drop(held);
        })
    }
}

/// On the Tokio I/O model, what a command left for its connection: values
/// to free, freed here as long work (`helpers::long_work`), and the time
/// that took counted with the command ([`count_freed`]). A command is sent
/// to be run again only from an io_uring worker ([`run_elsewhere`]), but for
/// a search ([`search_elsewhere`]), which its connection waits for itself
/// ([`beside`]); should one come here, it is told it could not be run.
///
/// `response` is the command's reply; the reply to send is returned.
pub async fn finish_on_tokio(offload: Offload, response: Vec<u8>) -> Vec<u8> {
    let could_not = || crate::resp::write::resp_error("ERR the command could not be run");
    match offload {
        Offload::Free(freeing) => {
            let started = std::time::Instant::now();
            freeing.free_here();
            count_freed(started.elapsed());
            response
        }
        Offload::Answer(answer) => answer.await.unwrap_or_else(|_| could_not()),
        Offload::Rerun(_)
        | Offload::RerunAlone(_)
        | Offload::Search(_)
        | Offload::Room(_)
        | Offload::Value(_) => {
            debug_assert!(false, "a command sent to be run again on Tokio");
            could_not()
        }
    }
}

/// The time a `DEL`'s free took after the command ([`Freeing`]), added to
/// what `INFO commandstats` has for `DEL`: the call was counted, with its
/// own time, as any command's is (`execute_command`). Only `DEL` leaves
/// values to free (`lazyfree::release_deleted`). On the thread the command
/// ran on, whose counters those are.
pub fn count_freed(took: Duration) {
    crate::cmdstats::add_time("DEL", took);
}

/// Whether the command running with `blocking` can be sent to the pool,
/// its connection waiting for it: on an io_uring worker, for a client
/// connection's own command (not `EXEC`'s, a script's, a replica's), that
/// does not hold the command gate alone and has parked nothing.
#[inline]
pub fn may_run_elsewhere(blocking: &Option<&mut BlockingCtl>) -> bool {
    blocking
        .as_ref()
        .is_some_and(|slot| slot.awaitable && slot.parked.is_none())
        && on_ring_thread()
        && !crate::command_gate::alone_on_this_thread()
}

/// For a command that only reads, whose work over `units` keys or elements
/// is long (`helpers::LONG_WORK`), and has done nothing yet: whether it is
/// to stop here, to be run again on the pool ([`Offload::Rerun`]). If so,
/// it returns `pause::HELD_IN_GATE`, which `execute_command` takes for a
/// command that has not run: not counted, nor timed. The connection runs it
/// again, and replies with what that run replies.
#[cold]
#[inline(never)]
pub fn run_elsewhere(blocking: &mut Option<&mut BlockingCtl>, cmd: &[&[u8]], units: usize) -> bool {
    if units < crate::commands::helpers::LONG_WORK || !may_run_elsewhere(blocking) {
        return false;
    }
    let Some(slot) = blocking.as_mut() else {
        return false;
    };
    let cmd = cmd.iter().map(|arg| arg.to_vec()).collect();
    slot.parked = Some(crate::commands::blocking::BlockingWait::offload(
        Offload::Rerun(cmd),
    ));
    true
}

/// For a command that waits, from an io_uring worker: whether it is to stop
/// here, to be run again on a thread of its own ([`Offload::RerunAlone`]),
/// as [`run_elsewhere`] has a command run again on the pool.
#[cold]
#[inline(never)]
pub fn run_alone_elsewhere(blocking: &mut Option<&mut BlockingCtl>, cmd: &[&[u8]]) -> bool {
    if !may_run_elsewhere(blocking) {
        return false;
    }
    let Some(slot) = blocking.as_mut() else {
        return false;
    };
    let cmd = cmd.iter().map(|arg| arg.to_vec()).collect();
    slot.parked = Some(crate::commands::blocking::BlockingWait::offload(
        Offload::RerunAlone(cmd),
    ));
    true
}

/// For a KNN search that is to leave its thread to the writes beside it
/// (`vector::beside`): whether it stops here, to be run again on the threads
/// kept for that ([`Offload::Search`]), as [`run_elsewhere`] has a command
/// run again on the pool, and on either I/O model.
#[cold]
#[inline(never)]
pub fn search_elsewhere(blocking: &mut Option<&mut BlockingCtl>, cmd: &[&[u8]]) -> bool {
    let Some(slot) = blocking
        .as_mut()
        .filter(|slot| slot.awaitable && slot.parked.is_none())
    else {
        return false;
    };
    if crate::command_gate::alone_on_this_thread() {
        return false;
    }
    let cmd = cmd.iter().map(|arg| arg.to_vec()).collect();
    slot.parked = Some(crate::commands::blocking::BlockingWait::offload(
        Offload::Search(cmd),
    ));
    true
}

/// The memory a value waiting to be freed is not counted for (`Freeing::held`),
/// in O(1): its free's effort, which a collection keeps (elements, or
/// nodes), times a figure no element of its kind takes less than. Short of
/// what it takes, never over it: holding too little only leaves its memory
/// counted, as it was before #762, while holding too much would hide other
/// memory from `maxmemory`. And never more than half of what is counted
/// now, whatever the figure says.
fn held_for(value: &KiviDBValue, effort: u64) -> usize {
    let per = match value {
        // An integer of a set's array, a sample of a series: 8 or 16 bytes.
        KiviDBValue::Set(_) | KiviDBValue::SetEx(_) | KiviDBValue::TimeSeries(_) => 8,
        // A field and its value, a member and its score, a node of a
        // list or a stream, an item of a document, an element of an array.
        _ => 32,
    };
    (effort as usize)
        .saturating_mul(per)
        .min(crate::memory_use::counted() / 2)
}

/// Free `value`, which a write has let go of, and whose freeing is
/// `effort` ([`crate::lazyfree::effort`]): before the reply, as Redis frees
/// it. If it is long work and the command's connection can wait, the
/// connection frees it after the command, out of its gates — on the pool on
/// io_uring — before it replies ([`Offload::Free`]); else here.
pub fn free_weighed(blocking: &mut Option<&mut BlockingCtl>, value: KiviDBValue, effort: u64) {
    if effort < crate::commands::helpers::LONG_WORK as u64 {
        drop(value);
        return;
    }
    if let Some(slot) = blocking.as_mut().filter(|slot| slot.awaitable) {
        let bytes = held_for(&value, effort);
        // Beside the slot's wait, not in it: the command has run, and
        // finishes as any command that has (`BlockingCtl::freeing`).
        let freeing = slot.freeing.get_or_insert_with(|| {
            Box::new(Freeing {
                values: Vec::new(),
                effort: 0,
                held: crate::memory_use::NotCounted::default(),
            })
        });
        freeing.values.push(value);
        freeing.effort += effort;
        freeing.held.add(bytes);
        slot.after = true;
        return;
    }
    crate::commands::helpers::long_work(effort as usize, move || drop(value));
}

// ── What a command run elsewhere runs with ─────────────────────────────────

/// The AOF queue, as a script run on another thread holds it. Both server
/// paths queue on a tokio channel.
#[derive(Clone)]
pub(crate) enum AofBridge {
    Tokio(crate::aof::AofTx),
}

impl AofSender for AofBridge {
    // Same contract as the inherent impls in `commands::ctx`: a record handed
    // here is never dropped. Writes issued from Lua are as durable as any
    // other; discarding them would tear a hole in the AOF that is invisible
    // until a recovery silently comes back short.
    fn send_aof(&self, data: Vec<u8>) {
        match self {
            Self::Tokio(tx) => tx.send_aof(data),
        }
    }
}

/// What a connection's scripts run with, made once for the connection, and
/// what a command of its sent to the pool runs with ([`run_elsewhere`]).
///
/// Shared, not copied: a script handed to the runner thread takes the
/// connection's env with it, and copying it was twenty-odd reference counts
/// moved, and two strings made, on one thread and let go of on another, for
/// every script (#901).
#[derive(Clone)]
pub(crate) struct ClientExecEnv(std::sync::Arc<ClientExecEnvParts>);

impl std::ops::Deref for ClientExecEnv {
    type Target = ClientExecEnvParts;
    fn deref(&self) -> &ClientExecEnvParts {
        &self.0
    }
}

pub(crate) struct ClientExecEnvParts {
    pub store: crate::store::Store,
    pub lastsave: std::sync::Arc<parking_lot::RwLock<i64>>,
    pub aof_bridge: AofBridge,
    pub config: std::sync::Arc<crate::config::Config>,
    pub started_at: std::sync::Arc<std::time::Instant>,
    pub index_store: crate::vector::IndexStore,
    pub dict_store: crate::vector::DictStore,
    pub wait_table: std::sync::Arc<crate::wait_table::WaitTable>,
    pub ts_index: crate::store::SharedTsIndex,
    pub pubsub: crate::pubsub::PubSubHub,
    pub hub_tx: crate::replication::HubTx,
    pub repl_state: std::sync::Arc<crate::replication::ReplState>,
    pub watch_registry: crate::watch::WatchRegistry,
    pub client_registry: crate::client_registry::ClientRegistry,
    pub acl_store: crate::acl::AclStore,
    pub acl_log: crate::acl::SharedAclLog,
    pub slowlog: crate::slowlog::SharedSlowLog,
    pub latency: crate::latency::SharedLatencyTracker,
    pub compaction_tx: crate::vector::CompactionTx,
    pub cluster_state: std::sync::Arc<crate::cluster::ClusterState>,
    pub monitor_registry: crate::monitor::SharedMonitorRegistry,
    pub tracking_table: crate::tracking::TrackingTable,
    pub peer_addr: String,
    /// Whether the client is connected over IPv6 (#847), worked out once.
    pub peer_ipv6: bool,
    pub client_id: u64,
    /// The connection's `CLIENT NO-TOUCH` flag when this env was made: a
    /// script's own commands take it as their client's flag (`Ctx::resp`'s `RESP_NO_TOUCH`).
    /// A copy, not a borrow: the env outlives the loop local, the flag
    /// cannot be set from inside a script anyway, and the loop remakes the
    /// env when the flag changes (#566).
    #[cfg_attr(not(feature = "lua"), allow(dead_code))]
    pub no_touch: bool,
    pub authenticated_user: String,
}

impl ClientExecEnv {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn snapshot(
        store: &crate::store::Store,
        lastsave: &std::sync::Arc<parking_lot::RwLock<i64>>,
        aof_bridge: AofBridge,
        config: &std::sync::Arc<crate::config::Config>,
        started_at: &std::sync::Arc<std::time::Instant>,
        index_store: &crate::vector::IndexStore,
        dict_store: &crate::vector::DictStore,
        wait_table: &std::sync::Arc<crate::wait_table::WaitTable>,
        ts_index: &crate::store::SharedTsIndex,
        pubsub: &crate::pubsub::PubSubHub,
        hub_tx: &crate::replication::HubTx,
        repl_state: &std::sync::Arc<crate::replication::ReplState>,
        watch_registry: &crate::watch::WatchRegistry,
        client_registry: &crate::client_registry::ClientRegistry,
        acl_store: &crate::acl::AclStore,
        acl_log: &crate::acl::SharedAclLog,
        slowlog: &crate::slowlog::SharedSlowLog,
        latency: &crate::latency::SharedLatencyTracker,
        compaction_tx: &crate::vector::CompactionTx,
        cluster_state: &std::sync::Arc<crate::cluster::ClusterState>,
        monitor_registry: &crate::monitor::SharedMonitorRegistry,
        tracking_table: &crate::tracking::TrackingTable,
        peer_addr: &str,
        client_id: u64,
        no_touch: bool,
        authenticated_user: &str,
    ) -> Self {
        Self(std::sync::Arc::new(ClientExecEnvParts {
            store: store.clone(),
            lastsave: lastsave.clone(),
            aof_bridge,
            config: config.clone(),
            started_at: started_at.clone(),
            index_store: index_store.clone(),
            dict_store: dict_store.clone(),
            wait_table: wait_table.clone(),
            ts_index: ts_index.clone(),
            pubsub: pubsub.clone(),
            hub_tx: hub_tx.clone(),
            repl_state: repl_state.clone(),
            watch_registry: watch_registry.clone(),
            client_registry: client_registry.clone(),
            acl_store: acl_store.clone(),
            acl_log: acl_log.clone(),
            slowlog: slowlog.clone(),
            latency: latency.clone(),
            compaction_tx: compaction_tx.clone(),
            cluster_state: cluster_state.clone(),
            monitor_registry: monitor_registry.clone(),
            tracking_table: tracking_table.clone(),
            peer_addr: peer_addr.to_string(),
            peer_ipv6: crate::cluster::is_ipv6_peer(peer_addr),
            client_id,
            no_touch,
            authenticated_user: authenticated_user.to_string(),
        }))
    }
}

impl ClientExecEnv {
    /// Run `cmd`, which stopped on its connection's thread to be run here
    /// ([`run_elsewhere`]), as that connection would have run it: with its
    /// database, its protocol (`resp`, flags included), and nothing to park
    /// on, so that it runs whole, here. Its reply.
    pub(crate) fn run_sent_here(
        &self,
        cmd: Vec<Vec<u8>>,
        selected_db: usize,
        aof_enabled: bool,
        resp: u8,
    ) -> Vec<u8> {
        struct Back;
        impl Drop for Back {
            fn drop(&mut self) {
                ELSEWHERE.with(|elsewhere| elsewhere.set(false));
            }
        }
        ELSEWHERE.with(|elsewhere| elsewhere.set(true));
        let _back = Back;
        let mut db = selected_db;
        crate::commands::execute_command(Ctx {
            cmd: cmd.iter().map(Vec::as_slice).collect(),
            store: &self.store,
            lastsave: &self.lastsave,
            selected_db: &mut db,
            aof_tx: &self.aof_bridge,
            aof_enabled,
            config: &self.config,
            started_at: &self.started_at,
            index_store: &self.index_store,
            dict_store: &self.dict_store,
            wait_table: &self.wait_table,
            ts_index: &self.ts_index,
            pubsub: &self.pubsub,
            hub_tx: &self.hub_tx,
            repl_state: &self.repl_state,
            watch_registry: self.watch_registry.as_ref(),
            client_id: self.client_id,
            client_registry: &self.client_registry,
            resp,
            acl_store: &self.acl_store,
            acl_log: &self.acl_log,
            slowlog: &self.slowlog,
            latency: &self.latency,
            compaction_tx: &self.compaction_tx,
            cluster: &self.cluster_state,
            bypass_cluster_check: false,
            apply_replication: false,
            skip_write_side_effects: false,
            peer_addr: &self.peer_addr,
            peer_ipv6: self.peer_ipv6,
            monitor_registry: &self.monitor_registry,
            authenticated_user: &self.authenticated_user,
            tracking_table: &self.tracking_table,
            blocking: None,
        })
    }
}

#[cfg(test)]
mod share_tests {
    use super::*;

    /// What links had of the time, in hundredths, on `threads` threads with
    /// both kinds always waiting, a search taking `search` ns and a link
    /// `link`.
    fn links_had(threads: usize, search: i64, link: i64) -> i64 {
        let mut shares = Shares::default();
        // Each thread's job: when it ends, its kind, and what it was charged.
        let mut running: Vec<(i64, usize, i64)> = Vec::new();
        let mut had = [0i64; 2];
        let mut now = 0;
        while had[SEARCH] + had[LINK] < 5_000 * (search + link) {
            while running.len() < threads {
                let kind = shares.next();
                let took = [search, link][kind];
                running.push((now + took, kind, shares.start(kind)));
                had[kind] += took;
            }
            let first = (0..threads).min_by_key(|&n| running[n].0).unwrap();
            let (ended, kind, charged) = running.swap_remove(first);
            now = ended;
            shares.end(kind, charged, [search, link][kind]);
        }
        had[LINK] * 100 / (had[SEARCH] + had[LINK])
    }

    #[test]
    fn links_have_their_share_of_the_time_whatever_one_takes() {
        for threads in [1, 2, 4, 16] {
            for (search, link) in [
                (600_000, 2_000_000),
                (6_000_000, 2_000_000),
                (100_000, 10_000_000),
                (10_000_000, 20_000),
            ] {
                let had = links_had(threads, search, link);
                assert!(
                    (LINKS_SHARE - 3..=LINKS_SHARE + 3).contains(&had),
                    "{threads} threads, search {search}, link {link}: links had {had}%"
                );
            }
        }
    }

    #[test]
    fn time_not_asked_for_is_not_saved_up() {
        let mut shares = Shares::default();
        // Ten seconds of searches alone.
        for _ in 0..10_000 {
            let charged = shares.start(SEARCH);
            shares.end(SEARCH, charged, 1_000_000);
        }
        shares.back(LINK);
        let mut links = 0;
        while shares.next() == LINK {
            let charged = shares.start(LINK);
            shares.end(LINK, charged, 1_000_000);
            links += 1;
        }
        assert!((1..=10).contains(&links), "{links} links before a search");
    }

    #[test]
    fn links_go_on_beside_writes_that_link_their_own() {
        let mut shares = Shares::default();
        for _ in 0..1_000 {
            shares.linked_in_a_write(10_000_000);
        }
        let mut searches = 0;
        while shares.next() == SEARCH {
            let charged = shares.start(SEARCH);
            shares.end(SEARCH, charged, 1_000_000);
            searches += 1;
        }
        assert!((1..=100).contains(&searches), "{searches} before a link");
    }
}
