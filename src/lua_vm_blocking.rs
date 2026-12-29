//! Run Lua VM commands on Tokio's blocking thread pool so core runtime workers keep polling
//! other TCP connections (`SCRIPT KILL`, `-BUSY`, etc.). Long-running `EVAL` on a worker would
//! otherwise starve every command scheduled on that same worker — including other connections'
//! control commands — matching Redis single-threaded behaviour only when Lua does not block async.
//!
//! That protection costs two thread hand-offs a script: to the pool, and back to the worker when
//! it is done. For the script that runs for seconds it is nothing. For the scripts a job queue
//! runs by the thousand — a few `redis.call`s, tens of microseconds — it was most of the time:
//! scripts ran at about a sixteenth of Redis's rate. So a script is offloaded only until it has
//! shown itself to be quick (`FAST_SCRIPTS`): after one run under `PROMOTE_US` it runs on the
//! worker, like any other command, and one run over `DEMOTE_US` there sends it back to the pool.
//!
//! Quick scripts that run alone take turns (`Turn`). Whoever has the turn also runs the ones that
//! came meanwhile (`Runner::run_queued`), one after another, in a run (`command_gate::for_a_run`):
//! the first of them to take the command gate alone closes it, and it stays closed for the next
//! ones until `RUN_FOR` has passed since it was closed and the script then running has ended.
//! The script-runner thread takes the ones left when nobody else has the turn (#880).
//!
//! A script that runs alone waits for the scripts running beside others (which hold the gate
//! shared for as long as they run) asleep, on its connection, as an `EXEC` does: one that finds
//! them in its way is sent back from the gate, not run, holding nothing
//! (`tag_locks::alone_after_scripts_beside`), and its connection waits and dispatches it again
//! (`WAITS_FOR_SCRIPTS_BESIDE`). Once a script has run for longer than `lua-time-limit`, the
//! scripts waiting are answered `BUSY`, as every other client's command is.

#[cfg(feature = "lua")]
use crate::commands::ctx::Ctx;
#[cfg(feature = "lua")]
use crate::commands::execute_command;
#[cfg(feature = "lua")]
use crate::cpus::BuilderExt as _;

pub(crate) use crate::deferred::{AofBridge, ClientExecEnv};
#[cfg(feature = "lua")]
use crate::tag_locks::Handed;

#[cfg(feature = "lua")]
impl ClientExecEnv {
    pub(crate) fn run_execute(
        self,
        owned_cmd: Vec<Vec<u8>>,
        selected_db: usize,
        aof_enabled: bool,
        client_resp: u8,
    ) -> (Vec<u8>, usize) {
        let cmd_refs: Vec<&[u8]> = owned_cmd.iter().map(|v| v.as_slice()).collect();
        self.run_execute_borrowed(cmd_refs, selected_db, aof_enabled, client_resp)
    }

    /// [`Self::run_execute`] on the caller's own thread, where the command
    /// can be used where it lies.
    ///
    /// `client_resp` is the protocol the client speaks: the command's `Ctx`
    /// says RESP2, which is what the commands a script calls must see, so
    /// the script's reply is shaped by this instead (`lua::with_client_resp`).
    pub(crate) fn run_execute_borrowed(
        &self,
        cmd_refs: Vec<&[u8]>,
        selected_db: usize,
        aof_enabled: bool,
        client_resp: u8,
    ) -> (Vec<u8>, usize) {
        let mut db = selected_db;
        let ctx = Ctx {
            cmd: cmd_refs,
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
            // What the commands a script calls see: Redis runs scripts on
            // RESP2 until `redis.setresp`. The script's reply is written in
            // `client_resp`. The connection's `CLIENT NO-TOUCH` rides along.
            resp: if self.no_touch {
                2 | crate::commands::ctx::RESP_NO_TOUCH
            } else {
                2
            },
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
        };
        let out = crate::commands::with_client_resp(client_resp, || execute_command(ctx));
        (out, db)
    }
}

/// Scripts that ran quickly the last time they were offloaded, and so run on
/// the worker thread: by a hash of what names them — the body for `EVAL`, the
/// digest for `EVALSHA`, the function for `FCALL`.
#[cfg(feature = "lua")]
static FAST_SCRIPTS: std::sync::LazyLock<parking_lot::RwLock<ahash::AHashSet<u64>>> =
    std::sync::LazyLock::new(Default::default);

/// An offloaded run that spent less than this in the VM makes its script one
/// that runs inline.
#[cfg(feature = "lua")]
const PROMOTE_US: u64 = 1_000;
/// A run that spent longer than this in the VM sends its script back to the
/// pool: a worker thread held that long is other connections kept waiting.
#[cfg(feature = "lua")]
const DEMOTE_US: u64 = 5_000;
/// Enough for every script of a large application; scripts written out anew
/// for each call (`EVAL` with its arguments pasted into the body) would
/// otherwise grow the set without end, so past this it starts again.
#[cfg(feature = "lua")]
const FAST_SCRIPTS_MAX: usize = 16_384;

/// What a script command is remembered by, or `None` for one that always
/// goes to the pool (`FUNCTION LOAD`).
#[cfg(feature = "lua")]
fn script_key(cmd: &[&[u8]]) -> Option<u64> {
    use std::hash::{BuildHasher, Hash, Hasher};
    static HASHER: std::sync::LazyLock<ahash::RandomState> =
        std::sync::LazyLock::new(ahash::RandomState::new);
    let name = cmd.first()?;
    if name.eq_ignore_ascii_case(b"FUNCTION") {
        return None;
    }
    let mut h = HASHER.build_hasher();
    // EVAL of a body and EVALSHA of its digest are remembered apart, as are
    // a script and a function of one name: each is learned on its own.
    name.len().hash(&mut h);
    cmd.get(1)?.hash(&mut h);
    Some(h.finish())
}

/// One quick script, ready to run on whichever thread gets to it.
#[cfg(feature = "lua")]
pub(crate) struct Job {
    env: ClientExecEnv,
    /// The command's arguments, each its length (8 bytes, little-endian) and
    /// then its bytes: one allocation, made on the connection's thread and
    /// freed by the thread that runs the script, whatever the number of
    /// arguments. `run` makes the list of them the command is run with.
    args: Vec<u8>,
    count: usize,
    db: usize,
    aof_enabled: bool,
    client_resp: u8,
    key: u64,
    /// What its connection waited with, if it was sent back before
    /// (`tag_locks::carrying`).
    waits: Option<std::sync::Arc<crate::tag_locks::ExecWaits>>,
    /// For one queued for a turn (`tag_locks::turn_or_queue`): whether it
    /// was to run under its key's lock, rather than its tag's.
    whole_keys: bool,
}

/// The reply, the database selected afterwards, and how long it took (µs).
#[cfg(feature = "lua")]
type Done = (Vec<u8>, usize, u64);

#[cfg(feature = "lua")]
fn resp_error(message: &str) -> Vec<u8> {
    format!("-{message}\r\n").into_bytes()
}

#[cfg(feature = "lua")]
impl Job {
    /// A job for `cmd`, its arguments copied into one buffer.
    fn new(
        env: ClientExecEnv,
        cmd: &[&[u8]],
        db: usize,
        aof_enabled: bool,
        client_resp: u8,
        key: u64,
        waits: Option<std::sync::Arc<crate::tag_locks::ExecWaits>>,
    ) -> Self {
        let mut args = Vec::with_capacity(cmd.iter().map(|arg| arg.len() + 8).sum());
        for arg in cmd {
            args.extend_from_slice(&(arg.len() as u64).to_le_bytes());
            args.extend_from_slice(arg);
        }
        Job {
            env,
            args,
            count: cmd.len(),
            db,
            aof_enabled,
            client_resp,
            key,
            waits,
            whole_keys: false,
        }
    }

    /// The arguments, as `new` was given them.
    fn cmd(&self) -> Vec<&[u8]> {
        let mut cmd = Vec::with_capacity(self.count);
        let mut rest = self.args.as_slice();
        while let Some((len, tail)) = rest.split_first_chunk::<8>() {
            let len = u64::from_le_bytes(*len) as usize;
            let (arg, tail) = tail.split_at(len);
            cmd.push(arg);
            rest = tail;
        }
        cmd
    }

    fn run(&self) -> Done {
        let (key, db, aof_enabled, resp) = (self.key, self.db, self.aof_enabled, self.client_resp);
        let cmd = self.cmd();
        ran_quick(key, db, || {
            run_alone(db, self.waits.clone(), || {
                self.env.run_execute_borrowed(cmd, db, aof_enabled, resp)
            })
        })
    }
}

/// The reply of a script that runs alone, sent back from the command gate to
/// wait for the scripts running beside others
/// (`tag_locks::sending_back_for_scripts_beside`): it has not run. Its
/// connection waits for them asleep, as for an `EXEC`, reading what its
/// client sends meanwhile, and dispatches it again; a client gone or killed
/// meanwhile has nothing run. Never sent to a client; no reply begins with a
/// 0 byte.
#[cfg(feature = "lua")]
const WAITS_FOR_SCRIPTS_BESIDE: &[u8] = b"\0waits for the scripts running beside others\0";

/// Whether `reply` is [`WAITS_FOR_SCRIPTS_BESIDE`]: the connection is to
/// wait with the [`crate::tag_locks::ExecWaits`] [`run_lua_vm_blocking`] left
/// it (`tag_locks::scripts_beside_done`), and dispatch the script again
/// with it.
#[cfg(feature = "lua")]
#[inline]
pub(crate) fn waits_for_scripts_beside(reply: &[u8]) -> bool {
    reply.first() == Some(&0) && reply == WAITS_FOR_SCRIPTS_BESIDE
}

/// Run a script command for a client's connection, by `run`, with a take of
/// the gate alone that would wait for the scripts running beside others
/// sent back instead: its reply is then [`WAITS_FOR_SCRIPTS_BESIDE`], with
/// `db`, the database it was to run in. `waits`: what its connection waited
/// with, let go of once the script has the gate (`tag_locks::carrying`).
#[cfg(feature = "lua")]
fn run_alone(
    db: usize,
    waits: Option<std::sync::Arc<crate::tag_locks::ExecWaits>>,
    run: impl FnOnce() -> (Vec<u8>, usize),
) -> (Vec<u8>, usize) {
    let (out, sent_back) = crate::tag_locks::carrying(waits, || {
        crate::tag_locks::sending_back_for_scripts_beside(run)
    });
    if sent_back {
        return (WAITS_FOR_SCRIPTS_BESIDE.to_vec(), db);
    }
    out
}

/// Called from the hook of a script that has run for longer than
/// `lua-time-limit`: the scripts queued to run alone (`Runner`) are answered
/// `BUSY`, as every other client's command is now, rather than left waiting
/// for whoever holds the turn, which may be this script.
#[cfg(feature = "lua")]
pub(crate) fn answer_queued_scripts_busy() {
    use std::sync::atomic::Ordering;
    let Some(runner) = RUNNER.get() else {
        return;
    };
    if runner.waiting.load(Ordering::Relaxed) == 0 {
        return;
    }
    let busy = crate::commands::script_busy_reply();
    loop {
        let next = runner.queue.lock().pop_front();
        let Some((job, reply)) = next else { break };
        runner.waiting.fetch_sub(1, Ordering::SeqCst);
        let _ = reply.send((busy.clone(), job.db, 0));
    }
}

/// `KIVIDB_TEST_KEEP_FAST_SCRIPTS`, never set otherwise, and read in debug
/// builds only: a script is made a quick one by its first run, and never
/// sent back to the pool, however long a run of it took. For tests whose
/// scripts must run beside others on a loaded machine, where one slow run
/// would otherwise make the next one run alone.
#[cfg(all(feature = "lua", debug_assertions))]
fn test_keeps_fast_scripts() -> bool {
    static KEEP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KEEP.get_or_init(|| std::env::var_os("KIVIDB_TEST_KEEP_FAST_SCRIPTS").is_some())
}

#[cfg(all(feature = "lua", not(debug_assertions)))]
#[inline(always)]
fn test_keeps_fast_scripts() -> bool {
    false
}

/// Run a quick script, by `run`, and see whether it was one.
#[cfg(feature = "lua")]
fn ran_quick(key: u64, db: usize, run: impl FnOnce() -> (Vec<u8>, usize)) -> Done {
    {
        let t0 = std::time::Instant::now();
        // A panic must not take the runner thread, or a worker, with it.
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        let elapsed_us = t0.elapsed().as_micros() as u64;
        #[cfg(target_os = "linux")]
        crate::script_home::ran_here(elapsed_us);
        // By the time it ran for, not the time it took: a quick script that
        // waited for the gate behind other commands is still a quick script.
        // Sent to the pool for that, it would wait there with a thread of its
        // own, next to others doing the same — and the scripts of a busy
        // server would never be quick again.
        if crate::commands::take_last_vm_run_us() > DEMOTE_US && !test_keeps_fast_scripts() {
            FAST_SCRIPTS.write().remove(&key);
        }
        match ran {
            Ok((resp, db)) => (resp, db, elapsed_us),
            Err(_) => (
                resp_error("ERR the script failed unexpectedly"),
                db,
                elapsed_us,
            ),
        }
    }
}

/// Whether a quick script is running, here or on the runner thread: they take
/// turns, so that the command gate — which each of them takes alone — is
/// never fought over by several threads at once. Whoever has the turn also
/// runs the scripts that came meanwhile (`Runner::run_queued`).
#[cfg(feature = "lua")]
static SCRIPT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The turn to run a quick script, given up when dropped.
#[cfg(feature = "lua")]
struct Turn;

#[cfg(feature = "lua")]
impl Turn {
    fn take() -> Option<Turn> {
        use std::sync::atomic::Ordering;
        SCRIPT_RUNNING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
            // Not `then_some(Turn)`: that would make a `Turn` either way, and
            // dropping it gives up a turn — somebody else's.
            .then(|| Turn)
    }
}

#[cfg(feature = "lua")]
impl Drop for Turn {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        // Given up, and then the queue looked at; `Runner::submit` does the
        // two the other way round, so one of them sees the other: a script
        // queued as the turn is given up is never left with nobody to run it.
        SCRIPT_RUNNING.store(false, Ordering::SeqCst);
        // Scripts left, or that arrived as it ended, are the runner's. Got
        // by `runner()`, which waits for a runner being made and sees one
        // made, not by a look at `RUNNER` that could miss the runner the
        // first script queued made on another thread as this turn ran.
        let runner = runner();
        if runner.waiting.load(Ordering::SeqCst) > 0 {
            runner.thread.unpark();
        }
    }
}

/// How long the gate, once closed for a run, stays closed for the scripts
/// that came while the one that closed it ran: they run under one close, not
/// one each. Counted from when the gate is had, not from when it was asked
/// for, and a close always runs at least the script that closed it. Once it
/// has passed, the gate opens when the script then running has ended; a run
/// that ends with scripts left wakes the runner thread (`Turn`'s drop).
/// Measured with four workers on four CPUs (#880): at 50 us runs ended with
/// scripts left too often, and the runner's wakes, a fifth busy thread,
/// brought the waits back; 100, 200 and 400 us gave the same latencies.
#[cfg(feature = "lua")]
const RUN_FOR: std::time::Duration = std::time::Duration::from_micros(200);

/// `RUN_FOR`, or in debug builds `KIVIDB_TEST_RUN_FOR_US` (never set
/// otherwise): a tiny one makes nearly every run end with scripts left, for
/// the tests of what becomes of them.
#[cfg(feature = "lua")]
fn run_for() -> std::time::Duration {
    #[cfg(debug_assertions)]
    {
        static FOR: std::sync::OnceLock<std::time::Duration> = std::sync::OnceLock::new();
        *FOR.get_or_init(|| {
            std::env::var("KIVIDB_TEST_RUN_FOR_US")
                .ok()
                .and_then(|v| v.parse().ok())
                .map_or(RUN_FOR, std::time::Duration::from_micros)
        })
    }
    #[cfg(not(debug_assertions))]
    {
        RUN_FOR
    }
}

/// The queue of quick scripts that came while another one was running, and
/// the thread that runs them when nobody else has the turn: one after
/// another, with nothing to wait for between them.
#[cfg(feature = "lua")]
struct Runner {
    queue:
        parking_lot::Mutex<std::collections::VecDeque<(Job, tokio::sync::oneshot::Sender<Done>)>>,
    /// How many are queued, for the runner to look at without the lock.
    waiting: std::sync::atomic::AtomicUsize,
    thread: std::thread::Thread,
}

#[cfg(feature = "lua")]
static RUNNER: std::sync::OnceLock<&'static Runner> = std::sync::OnceLock::new();

#[cfg(feature = "lua")]
fn runner() -> &'static Runner {
    RUNNER.get_or_init(|| {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<&'static Runner>();
        let handle = std::thread::Builder::new()
            .name("script-runner".into())
            .spawn_released(move || {
                let runner = ready_rx.recv().expect("the script runner is given itself");
                runner.run();
            })
            .expect("could not start the script runner thread");
        let runner: &'static Runner = Box::leak(Box::new(Runner {
            queue: Default::default(),
            waiting: Default::default(),
            thread: handle.thread().clone(),
        }));
        let _ = ready_tx.send(runner);
        runner
    })
}

#[cfg(feature = "lua")]
impl Runner {
    /// Queue a script. Whoever has the turn runs it; the runner thread is
    /// woken only when nobody has (see `Turn`'s drop for the other side).
    fn submit(&self, job: Job, reply: tokio::sync::oneshot::Sender<Done>) {
        use std::sync::atomic::Ordering;
        self.queue.lock().push_back((job, reply));
        self.waiting.fetch_add(1, Ordering::SeqCst);
        if !SCRIPT_RUNNING.load(Ordering::SeqCst) {
            self.thread.unpark();
        }
    }

    /// Run queued scripts, by the thread that has the turn, in its run
    /// (`command_gate::for_a_run`), until none is left, or the gate has been
    /// closed for the run for `RUN_FOR` (it is then opened again), or — while
    /// the gate is open — `RUN_FOR` has passed since `since`. The first
    /// script to find the gate open closes it, so each close runs a script:
    /// called with the gate open and `since` now, this runs one at least.
    ///
    /// On a worker thread (`on_worker`), which serves other connections, no
    /// queued script may wait out a handoff or a move of its keys: none is
    /// taken while either is under way (two relaxed loads), and one that is
    /// sent back to wait all the same (it began as they did) is not run but
    /// put back at the front of the queue, and the run ends: the runner
    /// thread, woken as the turn is given up, runs it and waits there.
    fn run_queued(&self, since: std::time::Instant, on_worker: bool) {
        use std::sync::atomic::Ordering;
        loop {
            if crate::command_gate::reopen_between_scripts(run_for()).is_none()
                && since.elapsed() >= run_for()
            {
                break;
            }
            if on_worker && (crate::pause::handoff() || crate::pause::keys_moving()) {
                break;
            }
            let next = self.queue.lock().pop_front();
            let Some((job, reply)) = next else { break };
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            if on_worker {
                let (done, handed_back) = crate::pause::handing_back_waits(|| job.run());
                if handed_back {
                    // Not run: it waits on the runner thread, first in line.
                    crate::command_gate::reopen_for_a_wait();
                    self.queue.lock().push_front((job, reply));
                    self.waiting.fetch_add(1, Ordering::SeqCst);
                    break;
                }
                let _ = reply.send(done);
                continue;
            }
            // The client may have gone; its script has run all the same.
            let _ = reply.send(job.run());
        }
    }

    fn run(&self) {
        use std::sync::atomic::Ordering;
        loop {
            // Asleep until there is work and nobody else to do it: a submit
            // with no turn taken, or a turn given up with scripts left, wakes
            // it. `unpark` before this `park` makes it return at once.
            if self.waiting.load(Ordering::SeqCst) == 0 {
                std::thread::park();
                continue;
            }
            // Whoever has the turn runs what is queued, or wakes this thread
            // when it gives the turn up with scripts left.
            let Some(turn) = Turn::take() else {
                std::thread::park();
                continue;
            };
            // One run after another, the gate opened between two of them.
            // Each script closes the gate as it would on its own if it finds
            // it open, after its checks; one held up by a script elsewhere
            // past its time limit is told `BUSY`, as it would have been.
            let run = crate::command_gate::for_a_run();
            while self.waiting.load(Ordering::SeqCst) > 0 {
                self.run_queued(std::time::Instant::now(), false);
                crate::command_gate::reopen_between_scripts(std::time::Duration::ZERO);
            }
            drop(run);
            // Not through `Drop`: that would wake this very thread. A script
            // queued as the turn is given up is found by the look at the top.
            std::mem::forget(turn);
            SCRIPT_RUNNING.store(false, Ordering::SeqCst);
        }
    }
}

/// How long a connection whose script was queued looks for its reply, between
/// turns of its thread's loop, before it waits to be woken for it.
#[cfg(feature = "lua")]
const LOOK_FOR: std::time::Duration = std::time::Duration::from_micros(400);

/// While connections on an io_uring thread look, how often at most the thread
/// hands the kernel what its ring has to send (see `queued_reply`).
#[cfg(all(feature = "lua", target_os = "linux"))]
const SUBMIT_EVERY: std::time::Duration = std::time::Duration::from_micros(20);

/// Looks in a row on one thread that end without a reply before the thread
/// stops looking for a while (`LOOK_BACKOFF_FIRST`, doubling to
/// `LOOK_BACKOFF_MAX`; a look that finds its reply ends the back-off).
#[cfg(feature = "lua")]
const LOOK_MISSES: u32 = 8;
#[cfg(feature = "lua")]
const LOOK_BACKOFF_FIRST: std::time::Duration = std::time::Duration::from_millis(1);
#[cfg(feature = "lua")]
const LOOK_BACKOFF_MAX: std::time::Duration = std::time::Duration::from_millis(100);

/// The worker threads the server runs (`--threads`, resolved), told once at
/// start (`workers_are`).
#[cfg(feature = "lua")]
static WORKERS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Called once at start with the number of worker threads (by `main`:
/// the library has none).
#[cfg(feature = "lua")]
#[allow(dead_code)]
pub(crate) fn workers_are(workers: usize) {
    let _ = WORKERS.set(workers);
}

/// Whether a connection whose script was queued may look for its reply at
/// all: only when the CPUs the process may use (its mask and its quota,
/// `cpus::available_parallelism`) leave one beyond the workers and the
/// script-runner thread. A look keeps its thread busy; on a server whose
/// workers have the CPUs to themselves, or fewer, a looking thread would take
/// CPU from the thread running the scripts.
#[cfg(feature = "lua")]
fn looking_pays() -> bool {
    static PAYS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PAYS.get_or_init(|| {
        if test_always_looks() {
            return true;
        }
        let Some(&workers) = WORKERS.get() else {
            return false;
        };
        let cpus = crate::cpus::available_parallelism().map_or(1, |n| n.get());
        workers + 1 < cpus
    })
}

/// `KIVIDB_TEST_LOOK`, never set otherwise, and read in debug builds only:
/// queued scripts' connections look for their replies whatever the CPUs, so
/// that the tests of a machine with few run the looks too.
#[cfg(all(feature = "lua", debug_assertions))]
fn test_always_looks() -> bool {
    static LOOK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOOK.get_or_init(|| std::env::var_os("KIVIDB_TEST_LOOK").is_some())
}

#[cfg(all(feature = "lua", not(debug_assertions)))]
#[inline(always)]
fn test_always_looks() -> bool {
    false
}

/// A thread's record of its last looks (see `LOOK_MISSES`).
#[cfg(feature = "lua")]
#[derive(Clone, Copy)]
struct Looks {
    /// Looks in a row that ended without a reply.
    misses: u32,
    /// No looks before this.
    off_until: Option<std::time::Instant>,
    /// How long the next back-off is.
    backoff: std::time::Duration,
}

#[cfg(feature = "lua")]
thread_local! {
    static LOOKS: std::cell::Cell<Looks> = const {
        std::cell::Cell::new(Looks { misses: 0, off_until: None, backoff: LOOK_BACKOFF_FIRST })
    };
    /// When the thread last handed its ring's work to the kernel for a look.
    #[cfg(target_os = "linux")]
    static SUBMITTED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

#[cfg(feature = "lua")]
impl Looks {
    fn looking_now(&self, now: std::time::Instant) -> bool {
        self.off_until.is_none_or(|until| now >= until)
    }

    /// After a look: found its reply, or not.
    fn after(mut self, found: bool, now: std::time::Instant) -> Self {
        if found {
            return Looks {
                misses: 0,
                off_until: None,
                backoff: LOOK_BACKOFF_FIRST,
            };
        }
        self.misses += 1;
        if self.misses >= LOOK_MISSES {
            self.misses = 0;
            self.off_until = Some(now + self.backoff);
            self.backoff = (self.backoff * 2).min(LOOK_BACKOFF_MAX);
        }
        self
    }
}

/// The reply to a queued script, or `None` if it will not come.
///
/// Where it pays (`looking_pays`) and the thread is not backing off (`Looks`),
/// looked for between turns of the thread's loop for `LOOK_FOR`, and then
/// waited for; elsewhere waited for at once. The thread serves its other
/// connections meanwhile and does not sleep, so whoever runs the script sends
/// the reply to nobody's waker and the connection finds it at its next look.
/// Waited for with a waker, each queued script wakes its connection's thread
/// from its sleep: a write to the thread's eventfd by the thread running the
/// scripts, one at a time, and a task switch on the thread woken. With one
/// script of a connection in flight at a time, and the connections on other
/// workers, the scripts' turn goes unused while that happens (#900).
#[cfg(feature = "lua")]
async fn queued_reply(done: tokio::sync::oneshot::Receiver<Done>) -> Option<Done> {
    let now = std::time::Instant::now();
    let looks = LOOKS.with(|l| l.get());
    if !(looking_pays() && looks.looking_now(now)) {
        return done.await.ok();
    }
    let (reply, found) = look_then_wait(done, now).await;
    let after = LOOKS
        .with(|l| l.get())
        .after(found, std::time::Instant::now());
    LOOKS.with(|l| l.set(after));
    reply
}

/// `queued_reply`'s look: the reply and whether it came within `LOOK_FOR`.
///
/// A look gives the other tasks of the thread their turn. On an io_uring
/// thread their reads and writes are handed to the kernel only when the
/// thread is about to sleep, which a task that gives its turn back does not
/// make it do: once every `SUBMIT_EVERY` on a thread, whatever the number of
/// connections looking on it, the look is a no-op on the ring instead, which
/// does.
#[cfg(feature = "lua")]
async fn look_then_wait(
    mut done: tokio::sync::oneshot::Receiver<Done>,
    since: std::time::Instant,
) -> (Option<Done>, bool) {
    use tokio::sync::oneshot::error::TryRecvError;
    #[cfg(target_os = "linux")]
    let ring = crate::deferred::on_ring_thread();
    // Held for the whole look, so that every way out of it wakes the runner
    // for scripts left with nobody running them: the reply, a closed channel,
    // the end of the look, and the future dropped at one of its awaits (the
    // client gone, the connection closed) or unwound by a panic.
    let looking = StopsLooking;
    loop {
        match done.try_recv() {
            Ok(reply) => return (Some(reply), true),
            Err(TryRecvError::Closed) => return (None, true),
            Err(TryRecvError::Empty) => {}
        }
        let now = std::time::Instant::now();
        if now.duration_since(since) >= LOOK_FOR {
            drop(looking);
            return (done.await.ok(), false);
        }
        run_the_queue_if_nobody_does();
        #[cfg(target_os = "linux")]
        if ring
            && SUBMITTED.with(|s| {
                s.get()
                    .is_none_or(|at| now.duration_since(at) >= SUBMIT_EVERY)
            })
        {
            SUBMITTED.with(|s| s.set(Some(now)));
            // In a task of its own, which is all the thread holds of the op
            // across the wait: the connection's future stays `Send`.
            let _ = tokio_uring::spawn(async {
                let _ = tokio_uring::no_op().await;
            })
            .await;
            continue;
        }
        tokio::task::yield_now().await;
    }
}

/// Take the turn, if nobody has it and scripts are queued, and run them, as
/// the thread that has run its own script does (`Runner::run_queued`, on a
/// worker: none of them waits here for a handoff or a move of its keys).
#[cfg(feature = "lua")]
fn run_the_queue_if_nobody_does() {
    use std::sync::atomic::Ordering;
    if SCRIPT_RUNNING.load(Ordering::Relaxed)
        || runner().waiting.load(Ordering::Relaxed) == 0
        || crate::pause::handoff()
        || crate::pause::keys_moving()
    {
        return;
    }
    let Some(turn) = Turn::take() else {
        return;
    };
    let run = crate::command_gate::for_a_run();
    if run.is_some() {
        runner().run_queued(std::time::Instant::now(), true);
    }
    drop(run);
    // Scripts left are run by whoever looks next (this connection, a moment
    // from now, among them), and the runner thread is not woken for them:
    // unless a handoff or a move of keys is under way, when only the runner
    // may run them; and whoever stops looking with scripts left and nobody
    // running them wakes it (`wake_the_runner_if_left`).
    if crate::pause::handoff() || crate::pause::keys_moving() {
        drop(turn);
    } else {
        std::mem::forget(turn);
        SCRIPT_RUNNING.store(false, Ordering::SeqCst);
    }
}

/// A connection's look, from start to end (see `look_then_wait`): its end,
/// however it comes, leaves scripts queued with nobody running them to the
/// runner thread.
///
/// Why that is enough. Scripts are left queued with the turn free and the
/// runner not woken only by `run_the_queue_if_nobody_does`, and only a
/// connection that looks runs it, holding one of these. Its drop reads the
/// queue and the turn after its own run has given the turn up (both
/// `SeqCst`). If another looker takes the turn after that read, the drop
/// sees it taken and wakes nobody; but that looker holds one of these too,
/// and the same holds when its run ends: the chain of lookers ends with the
/// last one, whose drop sees the turn free and wakes the runner. A script
/// queued as the last look ends is woken for by `Runner::submit` itself:
/// it counts the queue and then looks at the turn (`SeqCst`), and wakes the
/// runner when the turn is free, as before; and `Turn`'s drop wakes it for a
/// holder that is not a looker.
#[cfg(feature = "lua")]
struct StopsLooking;

#[cfg(feature = "lua")]
impl Drop for StopsLooking {
    fn drop(&mut self) {
        wake_the_runner_if_left();
    }
}

/// Scripts queued and nobody running them are the runner's (see
/// `StopsLooking`).
#[cfg(feature = "lua")]
fn wake_the_runner_if_left() {
    use std::sync::atomic::Ordering;
    let runner = runner();
    if runner.waiting.load(Ordering::SeqCst) > 0 && !SCRIPT_RUNNING.load(Ordering::SeqCst) {
        runner.thread.unpark();
    }
}

/// Run the scripts queued for `turn` (`tag_locks::turn_or_queue`), on the
/// thread whose script has just run holding it: one after another, in the
/// order they were queued, each as it would have run on its own connection's
/// thread, and its reply sent there. Scripts on one key or one tag run one
/// at a time in any case; run here, no thread is woken between two of them
/// to take the turn (#1167).
///
/// For `RUN_FOR` at most, as the quick scripts that run alone are run
/// (`Runner::run_queued`): the thread's own connections wait meanwhile.
/// It stops sooner for whatever a script waits for on its connection, and
/// must not wait for here: a client's command or a script of several tags
/// waiting on the turn (they come first), a walk of the keyspace, an `EXEC`
/// waiting for the scripts beside others, a handoff or a move of keys. The
/// turn is then let go of, and goes to the first script still queued
/// (`tag_locks::OneTurn`), which runs on its own connection, waiting there
/// for what it must.
#[cfg(feature = "lua")]
fn run_queued_for_turn(turn: crate::tag_locks::OneTurn) {
    let stripe = turn.stripe();
    let since = std::time::Instant::now();
    let mut turn = turn;
    loop {
        if since.elapsed() >= run_for()
            || crate::tag_locks::turn_wanted(stripe)
            || crate::tag_locks::walks_under_way()
            || crate::tag_locks::execs_waiting()
            || crate::pause::handoff()
            || crate::pause::keys_moving()
        {
            drop(turn);
            return;
        }
        // None left: the turn has been let go of.
        let Some((held, next)) = crate::tag_locks::next_queued(turn) else {
            return;
        };
        turn = held;
        let (job, reply) = next.into_parts();
        let cmd = job.cmd();
        // As its connection found it: on its one key, or its one tag, on
        // this stripe; still run beside others. Otherwise (switched off
        // since it was queued) it is dispatched again, as if it had just
        // come. The command reads again whether keys are locked.
        let first = cmd.get(3).copied();
        let tags = if !crate::tag_locks::parallel_scripts() {
            None
        } else if job.whole_keys {
            first.map(crate::tag_locks::ScriptTags::Key)
        } else {
            first
                .and_then(crate::tag_locks::tag_of)
                .map(crate::tag_locks::ScriptTags::One)
        }
        .filter(|tags| tags.stripe() == Some(stripe));
        let Some(tags) = tags else {
            let _ = reply.send(Handed::Again);
            continue;
        };
        let keys_only = crate::tag_locks::count_keys_only(&tags);
        let Some(running) = crate::tag_locks::try_run_beside_others() else {
            // An `EXEC` has come to wait for the scripts beside others: this
            // one is handed the turn, and waits for it on its connection.
            drop(keys_only);
            crate::tag_locks::hand_turn(turn, reply);
            return;
        };
        #[cfg(debug_assertions)]
        crate::tag_locks::test_hold_counted(&cmd);
        crate::tag_locks::allow_next_script();
        let (key, db, aof_enabled, client_resp) =
            (job.key, job.db, job.aof_enabled, job.client_resp);
        let (done, handed_back) = crate::pause::handing_back_waits(|| {
            let _walks_out = crate::tag_locks::keep_walks_out();
            running.here(|| {
                ran_quick(key, db, || {
                    job.env
                        .run_execute_borrowed(cmd, db, aof_enabled, client_resp)
                })
            })
        });
        crate::tag_locks::take_next_script_allowed();
        drop(running);
        drop(keys_only);
        if handed_back {
            // Not run: it waits out the handoff or the move on its own
            // connection, and this run ends at the next look.
            let _ = reply.send(Handed::Again);
            continue;
        }
        // Counted once it has run: one held by `CLIENT PAUSE` has not, and
        // its connection sends it again.
        if !crate::pause::is_held(&done.0) {
            crate::stats::scripts::run_for_another();
        }
        // The client may have gone; its script has run all the same.
        let _ = reply.send(Handed::Ran(done));
    }
}

/// Run a script command (`EVAL`, `EVALSHA`, `FCALL`, ...) for a client's
/// connection.
///
/// `waited`: what the connection holds from an earlier dispatch of this
/// command that was sent back to wait for the scripts running beside others
/// (`None` otherwise). A script sent back is answered
/// [`WAITS_FOR_SCRIPTS_BESIDE`] and leaves `waited` holding what it waits
/// with; any other answer leaves it `None`.
#[cfg(feature = "lua")]
pub(crate) async fn run_lua_vm_blocking(
    cmd: &[&[u8]],
    selected_db: &mut usize,
    env: &ClientExecEnv,
    aof_enabled: bool,
    client_resp: u8,
    waited: &mut Option<ScriptWait>,
) -> (Vec<u8>, u64) {
    let key = script_key(cmd);
    let sel = *selected_db;
    match waited {
        // It is not to wait for the disk twice: a value that has gone there
        // since is read as it runs.
        Some(ScriptWait::Read(Err(e))) => {
            let reply = crate::commands::handler::not_read(&env.client_registry, env.client_id, e);
            *waited = None;
            // One call, which failed, though it was not dispatched.
            crate::stats::record_command_processed();
            let name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();
            crate::cmdstats::record(&name, cmd, &reply, std::time::Duration::ZERO);
            return (reply, 0);
        }
        Some(_) => {}
        None => {
            if crate::store::promote::on() {
                let reads = needs_the_disk(cmd, sel, env);
                let room = room_for(cmd, env);
                if reads || room.is_some() {
                    let mut waits = crate::store::promote::begin(&env.store);
                    if reads {
                        waits = waits.with_the_others(&env.store, sel, cmd);
                    }
                    if let Some(until) = room {
                        waits = waits.and_room(0, until);
                    }
                    *waited = Some(ScriptWait::Disk(waits));
                    return (WAITS_FOR_SCRIPTS_BESIDE.to_vec(), 0);
                }
            }
        }
    }
    let beside = match waited {
        Some(ScriptWait::Beside(waits, _)) => Some(waits.clone()),
        _ => None,
    };
    // `ASKING` is used up by the dispatch that routes the command: one sent
    // back is given it again, as a command sent back to wait out a handoff
    // is (`handler::checked_in_gate`).
    let asking = env.cluster_state.enabled && env.client_registry.get_asking(env.client_id);
    let (resp, elapsed_us, counted) = run_script(
        cmd,
        selected_db,
        env,
        aof_enabled,
        client_resp,
        key,
        beside.clone(),
    )
    .await;
    if waits_for_scripts_beside(&resp) {
        if asking {
            env.client_registry
                .update(env.client_id, |info| info.asking = true);
        }
        let waits = beside.unwrap_or_else(crate::tag_locks::alone_waits);
        waits.rearm();
        waits.note_counted(counted);
        // What was read back for it is held on.
        let pins = match waited.take() {
            Some(ScriptWait::Read(Ok(pins)) | ScriptWait::Beside(_, pins)) => pins,
            _ => Default::default(),
        };
        *waited = Some(ScriptWait::Beside(waits, pins));
        *selected_db = sel;
        return (resp, 0);
    }
    // Let go of once it has run: the scripts beside others held back for it
    // go on.
    *waited = None;
    (resp, elapsed_us)
}

/// What a script sent back waits for ([`waits_for_scripts_beside`]), and what
/// it waited for, for its dispatch again.
#[cfg(feature = "lua")]
pub(crate) enum ScriptWait {
    /// The scripts running beside others, for one that runs alone.
    Beside(
        std::sync::Arc<crate::tag_locks::ExecWaits>,
        crate::store::promote::Pins,
    ),
    /// The values on disk of the keys it declares. A script has no
    /// connection to wait once it runs, and may hold a worker thread.
    Disk(crate::store::promote::Reads),
    /// They are back, or could not be read.
    Read(std::io::Result<crate::store::promote::Pins>),
}

#[cfg(feature = "lua")]
impl ScriptWait {
    /// It holds no script back meanwhile (`tag_locks::ExecWaits::release`).
    pub(crate) fn release(&self) {
        if let ScriptWait::Beside(waits, _) = self {
            waits.release();
        }
    }
}

/// Until when a script waits for room at `maxmemory` before it runs, if it is to:
/// one that may write, as a write does.
#[cfg(feature = "lua")]
fn room_for(cmd: &[&[u8]], env: &ClientExecEnv) -> Option<tokio::time::Instant> {
    if !crate::store::demote::makes_room()
        || !crate::store::demote::short_of(0)
        || env.repl_state.is_slave()
        || crate::pause::expiry_deferred()
        || !crate::pause::queued_may_replicate(cmd)
    {
        return None;
    }
    let activity = env.client_registry.activity(env.client_id)?;
    crate::store::demote::deadline(&activity, 0)
}

/// Whether the keys a script declares have values on disk, noted for
/// `store::promote::begin`.
#[cfg(feature = "lua")]
#[cold]
fn needs_the_disk(cmd: &[&[u8]], db: usize, env: &ClientExecEnv) -> bool {
    let name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();
    if !crate::store::promote::needed_first(&env.store, db, &name, cmd) {
        return false;
    }
    // One its user may not run is refused when it is dispatched, and has
    // nothing read for it.
    let refused = env
        .acl_store
        .read()
        .get(&*env.authenticated_user)
        .is_some_and(|user| crate::acl::check_permission(user, &name, cmd).is_err());
    if refused {
        crate::store::promote::forget_met();
    }
    !refused
}

/// `INFO` counts of a script made by [`run_script`], once for the script
/// however often it is dispatched (`tag_locks::ExecWaits::counted_once`).
#[cfg(feature = "lua")]
const COUNTED_HANDED: u8 = 1;
#[cfg(feature = "lua")]
const COUNTED_OFFLOADED: u8 = 2;

/// Whether `what` is counted for the script now: the first time it happens
/// to it ([`COUNTED_HANDED`], [`COUNTED_OFFLOADED`]).
#[cfg(feature = "lua")]
fn first_count(waits: Option<&std::sync::Arc<crate::tag_locks::ExecWaits>>, what: u8) -> bool {
    waits.is_none_or(|w| w.counted_once(what))
}

/// One dispatch of [`run_lua_vm_blocking`]: the reply, the time it took,
/// and what it counted in `INFO` (bits).
#[cfg(feature = "lua")]
async fn run_script(
    cmd: &[&[u8]],
    selected_db: &mut usize,
    env: &ClientExecEnv,
    aof_enabled: bool,
    client_resp: u8,
    key: Option<u64>,
    waited: Option<std::sync::Arc<crate::tag_locks::ExecWaits>>,
) -> (Vec<u8>, u64, u8) {
    let sel = *selected_db;
    // Copied only to be handed to another thread.
    let owned = || -> Vec<Vec<u8>> { cmd.iter().map(|c| c.to_vec()).collect() };

    if let Some(key) = key
        && FAST_SCRIPTS.read().contains(&key)
    {
        // A script that will run under its tags' locks (`tag_locks`) runs
        // here and now, beside whatever scripts other threads are running:
        // it has no turn to wait for.
        if crate::tag_locks::parallel_scripts()
            && let Some(tags) = crate::tag_locks::script_tags(cmd)
        {
            // What it waited with, from a dispatch that ran alone and was
            // sent back, is let go of first: it would hold back this very
            // script, and the scripts holding the turns it waits for below.
            if let Some(waits) = &waited {
                waits.release();
            }
            // Its turn among the scripts of its tags is waited for here, by
            // the connection, and not inside the command: while another
            // thread's script runs, this thread serves its other
            // connections — which may be on tags nobody holds. Not past
            // `lua-time-limit`: `BUSY` then, as for every other client.
            //
            // A script on one tag or one key that finds the turn held is
            // queued for it instead, and run by whoever holds the turn
            // (`run_queued_for_turn`), or handed the turn (#1167).
            let mut one_turn = None;
            let mut _turns = None;
            match tags.stripe() {
                Some(stripe) => {
                    let queued = crate::tag_locks::turn_or_queue(stripe, || {
                        let mut job =
                            Job::new(env.clone(), cmd, sel, aof_enabled, client_resp, key, None);
                        job.whole_keys = tags.whole_keys();
                        job
                    });
                    match queued {
                        Ok(turn) => one_turn = Some(turn),
                        Err(wait) => match wait.answer().await {
                            Handed::Busy => return (crate::commands::script_busy_reply(), 0, 0),
                            Handed::Ran((resp, sel_out, elapsed_us)) => {
                                *selected_db = sel_out;
                                return (resp, elapsed_us, 0);
                            }
                            Handed::Turn(turn) => one_turn = Some(turn),
                            // Not run: as if it had just come.
                            Handed::Again => {
                                return Box::pin(run_script(
                                    cmd,
                                    selected_db,
                                    env,
                                    aof_enabled,
                                    client_resp,
                                    Some(key),
                                    None,
                                ))
                                .await;
                            }
                        },
                    }
                }
                None => {
                    let Some(turns) = crate::tag_locks::script_turn_unless_busy(&tags).await else {
                        return (crate::commands::script_busy_reply(), 0, 0);
                    };
                    _turns = Some(turns);
                }
            }
            let (resp, sel_out, elapsed_us) = {
                // And the end of a walk of the keyspace under way (`KEYS`,
                // `SCAN`), which keeps such scripts out while it runs: here
                // too, and not inside the command (#772).
                crate::tag_locks::walks_done().await;
                // One under its keys' locks counted as such, before the
                // command reads again whether keys are locked
                // (`tag_locks::whole_keys`): keys stay locked while it runs.
                let _keys_only = crate::tag_locks::count_keys_only(&tags);
                // Counted among the scripts running beside others, which an
                // `EXEC` waits for asleep; or, while one does, waiting for it
                // here, asleep (#882).
                let running = crate::tag_locks::run_beside_others().await;
                #[cfg(debug_assertions)]
                crate::tag_locks::test_hold_counted(cmd);
                crate::tag_locks::allow_next_script();
                let done = {
                    // A walk that started since is waited for here, on the
                    // thread: one at most. Before the command, as a walk
                    // takes its locks before the command gate.
                    let _walks_out = crate::tag_locks::keep_walks_out();
                    running.here(|| {
                        ran_quick(key, sel, || {
                            env.run_execute_borrowed(cmd.to_vec(), sel, aof_enabled, client_resp)
                        })
                    })
                };
                // Not left for another script if this one was turned away
                // before it got as far as asking.
                crate::tag_locks::take_next_script_allowed();
                done
            };
            // The scripts that came for the turn meanwhile, run here.
            if let Some(turn) = one_turn {
                run_queued_for_turn(turn);
            }
            *selected_db = sel_out;
            return (resp, elapsed_us, 0);
        }
        let mut counted = 0;
        let (resp, sel_out, elapsed_us) = match Turn::take() {
            // No other script is running: run this one here, on the command
            // where it lies, and then the ones that came meanwhile, in a run
            // (`Runner::run_queued`): the gate this one closes, after its
            // checks, as it would on its own, stays closed for them. If a
            // script elsewhere is past its time limit, this one is told
            // `BUSY`, as it would have been. If scripts running beside
            // others hold the gate, it is sent back.
            Some(turn) => {
                let started = std::time::Instant::now();
                let run = crate::command_gate::for_a_run();
                let done = ran_quick(key, sel, || {
                    run_alone(sel, waited.clone(), || {
                        env.run_execute_borrowed(cmd.to_vec(), sel, aof_enabled, client_resp)
                    })
                });
                if run.is_some() && !waits_for_scripts_beside(&done.0) {
                    runner().run_queued(started, true);
                }
                // The gate opens, and then the turn is given up.
                drop(run);
                drop(turn);
                done
            }
            // One is. Scripts run one at a time, and a worker thread that
            // waited for its turn would be woken for it — a thread hand-off
            // for every script, which is what made scripts slow under load.
            // So it is queued: whoever has the turn runs it before giving
            // the turn up, or the runner thread does, and this connection
            // waits without holding its worker (`queued_reply`).
            None => {
                // Counted where it is handed to the runner: once, however
                // often it is dispatched.
                if first_count(waited.as_ref(), COUNTED_HANDED) {
                    crate::stats::scripts::handed_to_runner();
                    counted |= COUNTED_HANDED;
                }
                let job = Job::new(env.clone(), cmd, sel, aof_enabled, client_resp, key, waited);
                let (reply, done) = tokio::sync::oneshot::channel();
                runner().submit(job, reply);
                queued_reply(done)
                    .await
                    .unwrap_or_else(|| (resp_error("ERR the script could not be run"), sel, 0))
            }
        };
        *selected_db = sel_out;
        return (resp, elapsed_us, counted);
    }

    let owned = owned();
    let env = env.clone();
    // Not `FUNCTION LOAD`, which always goes there and is not a script run.
    let mut counted = 0;
    if key.is_some() && first_count(waited.as_ref(), COUNTED_OFFLOADED) {
        crate::stats::scripts::offloaded_to_pool();
        counted |= COUNTED_OFFLOADED;
    }
    // As on a worker: sent back while scripts running beside others hold
    // the gate.
    let (resp, sel_out, elapsed_us, ran_us) = crate::cpus::spawn_blocking(move || {
        let t0 = std::time::Instant::now();
        let (r, db) = run_alone(sel, waited, || {
            env.run_execute(owned, sel, aof_enabled, client_resp)
        });
        let elapsed_us = t0.elapsed().as_micros() as u64;
        (r, db, elapsed_us, crate::commands::take_last_vm_run_us())
    })
    .await
    .expect("Lua VM offload thread panicked");
    if !waits_for_scripts_beside(&resp)
        && (ran_us < PROMOTE_US || test_keeps_fast_scripts())
        && let Some(key) = key
    {
        let mut fast = FAST_SCRIPTS.write();
        if fast.len() >= FAST_SCRIPTS_MAX {
            fast.clear();
        }
        fast.insert(key);
    }
    *selected_db = sel_out;
    (resp, elapsed_us, counted)
}

#[cfg(all(test, feature = "lua"))]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_remembered_by_what_names_it() {
        let key = |cmd: &[&[u8]]| script_key(cmd);
        let eval = key(&[b"EVAL", b"return 1", b"0"]);
        assert!(eval.is_some());
        // The same script, whatever its keys and arguments.
        assert_eq!(eval, key(&[b"eval", b"return 1", b"1", b"k"]));
        assert_ne!(eval, key(&[b"EVAL", b"return 2", b"0"]));
        // A digest is not a body, and a function is not a script.
        assert_ne!(
            key(&[b"EVALSHA", b"abc", b"0"]),
            key(&[b"FCALL", b"abc", b"0"])
        );
        assert_eq!(key(&[b"FUNCTION", b"LOAD", b"#!lua name=x"]), None);
        assert_eq!(key(&[b"EVAL"]), None);
    }

    fn reply(n: u8) -> Done {
        (vec![b':', b'0' + n, b'\r', b'\n'], 0, 0)
    }

    /// A `since` whose look is over at its first turn: what the sender does
    /// later is then after the look however long the machine takes over a
    /// turn of it.
    fn look_over() -> std::time::Instant {
        std::time::Instant::now() - LOOK_FOR
    }

    /// Long after the first turn of a look.
    const LATER: std::time::Duration = std::time::Duration::from_millis(50);

    #[tokio::test]
    async fn a_reply_sent_during_the_look_is_found_by_it() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let sender = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_micros(50));
            let _ = tx.send(reply(1));
        });
        let (got, found) = look_then_wait(rx, std::time::Instant::now()).await;
        sender.join().unwrap();
        assert_eq!(got.map(|r| r.0), Some(reply(1).0));
        // Unless the machine stalled the sender past the look.
        let _ = found;
    }

    #[tokio::test]
    async fn a_reply_sent_after_the_look_is_waited_for() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let sender = std::thread::spawn(move || {
            std::thread::sleep(LATER);
            let _ = tx.send(reply(2));
        });
        let (got, found) = look_then_wait(rx, look_over()).await;
        sender.join().unwrap();
        assert_eq!(got.map(|r| r.0), Some(reply(2).0));
        assert!(!found, "the reply came after the look");
    }

    #[tokio::test]
    async fn a_dropped_sender_ends_the_look_and_the_wait() {
        let (tx, rx) = tokio::sync::oneshot::channel::<Done>();
        drop(tx);
        let (got, _) = look_then_wait(rx, std::time::Instant::now()).await;
        assert!(got.is_none());
        let (tx, rx) = tokio::sync::oneshot::channel::<Done>();
        let sender = std::thread::spawn(move || {
            std::thread::sleep(LATER);
            drop(tx);
        });
        let (got, found) = look_then_wait(rx, look_over()).await;
        sender.join().unwrap();
        assert!(got.is_none() && !found);
    }

    #[test]
    fn a_thread_backs_off_after_looks_that_miss() {
        let t0 = std::time::Instant::now();
        let mut looks = Looks {
            misses: 0,
            off_until: None,
            backoff: LOOK_BACKOFF_FIRST,
        };
        for _ in 0..LOOK_MISSES - 1 {
            looks = looks.after(false, t0);
            assert!(looks.looking_now(t0));
        }
        looks = looks.after(false, t0);
        assert!(!looks.looking_now(t0));
        assert!(looks.looking_now(t0 + LOOK_BACKOFF_FIRST));
        // Each back-off doubles, up to the most.
        for _ in 0..20 {
            for _ in 0..LOOK_MISSES {
                looks = looks.after(false, t0);
            }
        }
        assert_eq!(looks.backoff, LOOK_BACKOFF_MAX);
        assert!(!looks.looking_now(t0 + LOOK_BACKOFF_MAX - std::time::Duration::from_micros(1)));
        // One look that finds its reply ends it.
        looks = looks.after(true, t0);
        assert!(looks.looking_now(t0));
        assert_eq!((looks.misses, looks.backoff), (0, LOOK_BACKOFF_FIRST));
    }
}
