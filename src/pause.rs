// src/pause.rs
use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};

/// Global pause expiry in Unix milliseconds.
/// 0 = not paused. Positive = writes are paused until this timestamp.
/// [`ENDING`]: ended, and the clients it held are still being let go.
pub static PAUSE_UNTIL_MS: AtomicI64 = AtomicI64::new(0);

/// `PAUSE_UNTIL_MS` from `CLIENT UNPAUSE` until the last client the pause
/// held has gone on. Nothing is paused, but every other command waits for
/// them (see [`gate`]): in Redis the clients a pause held run before the
/// next command is read, so a `CLIENT UNBLOCK` sent straight after
/// `CLIENT UNPAUSE` finds the `BLPOP` the pause held blocked on its key.
const ENDING: i64 = -1;

/// Clients held by the pause now, and the ones an ended pause let go
/// whose command has not yet run or blocked ([`LETTING_GO`]).
static HELD: AtomicUsize = AtomicUsize::new(0);

/// The ids of the clients an ended pause let go, until their command has
/// run or blocked.
static LETTING_GO: parking_lot::Mutex<Vec<u64>> = parking_lot::const_mutex(Vec::new());

/// How many there are in [`LETTING_GO`]: one load for a client that blocks.
static LETTING_GO_LEN: AtomicUsize = AtomicUsize::new(0);

// 0 = ALL (default), 1 = WRITE only
static PAUSE_MODE_WRITE_ONLY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Set while the pause in force is a *handoff*: this node is giving slots to
/// another (atomic slot migration) or its role to its replica (manual
/// failover), and has paused writes to do it.
///
/// The pause is checked in the connection loop, long before a write enters
/// the write gate. A handoff sets the pause, waits out the writes in flight
/// (`write_gate::cut`) and then takes what has been written as everything
/// there is. A write that passed the pause check an instant before the pause
/// was set, and reaches the gate after the cut, would run behind the
/// handoff's back: applied here, acknowledged, and never sent to the node
/// taking over. So a write looks at this flag *inside* the gate
/// (`handoff`), steps out again and waits for the handoff to end
/// (`wait_out_handoff`) — and is then answered by whoever owns the key.
///
/// Not set for `CLIENT PAUSE`, which lasts as long as its client asks: a
/// write waiting it out there would hold its worker thread for all that
/// time. A `CLIENT PAUSE` has a bit of its own instead ([`CLIENT_PAUSE`]),
/// for the same reason: a switchover pauses writes, reads
/// `master_repl_offset`, waits for the replica to reach it and promotes the
/// replica, and a write that got past the pause check before the pause was
/// set, and was applied after that reading, was acknowledged and lost with
/// the promotion (#629). Such a write steps out of the gate and goes back to
/// its connection, which holds it as it holds any write while writes are
/// paused ([`held_in_gate`]).
///
/// The same flag, a second bit of it, is up while a `MIGRATE` holds keys
/// here ([`KEYS_MOVING`], see `key_moves`): one load still tells a write
/// whether it has anything to look at ([`writes_must_check`]).
///
/// Above those bits, in a cluster, it counts the times keys have left
/// this node or a slot here has changed state ([`routes_moved`]): a
/// `MIGRATE` deleted what it moved, or `CLUSTER SETSLOT` ran. A command is
/// routed ("is its key here?") before it enters the write gate, and a whole
/// `MIGRATE` of its key can run in between. It then ran here, on a key that
/// had left, and made it again (#331). So a command routed in a cluster
/// takes the count before it looks for its keys ([`routes_now`]), and a
/// write compares the whole flag with that inside the gate: the same one
/// load, against its own number instead of 0. Outside a cluster the count
/// stays 0.
static HANDOFF: AtomicU64 = AtomicU64::new(0);

/// [`HANDOFF`]: a handoff's pause is in force.
const HANDOFF_PAUSE: u64 = 1;
/// [`HANDOFF`]: a `MIGRATE` is moving keys (`key_moves`).
const KEYS_MOVING: u64 = 2;
/// [`HANDOFF`]: a `CLIENT PAUSE` may be in force ([`pause_clients`]).
const CLIENT_PAUSE: u64 = 4;
/// [`HANDOFF`]: the AOF holds records the disk would not take, or a sync of
/// it failed that no checkpoint has cleared, and writes are refused
/// (`aof::refused_while_failing`): the same one load in the write gate
/// finds it.
const AOF_FAILING: u64 = 8;
/// [`HANDOFF`]: one more time keys left here or a slot changed state.
const ROUTES_MOVED: u64 = 16;
/// [`HANDOFF`]: the bits below the count.
const BITS: u64 = ROUTES_MOVED - 1;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Whether clients are paused, and if they are, whether it is only the ones
/// that write (`Some(true)`) or all of them (`Some(false)`).
pub fn active() -> Option<bool> {
    let until = PAUSE_UNTIL_MS.load(Ordering::Relaxed);
    if until <= 0 {
        return None;
    }
    if now_ms() >= until {
        if PAUSE_UNTIL_MS
            .compare_exchange(until, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            // A handoff that ran out of time is over, like its pause.
            end_handoff_flag();
        }
        return None;
    }
    Some(PAUSE_MODE_WRITE_ONLY.load(Ordering::Relaxed))
}

/// Whether a pause is in force, or the clients an ended one held are still
/// being let go: read without changing anything, for the active defrag
/// thread, which takes a paused server for a busy one.
pub fn in_force() -> bool {
    let until = PAUSE_UNTIL_MS.load(Ordering::Relaxed);
    until < 0 || (until > 0 && now_ms() < until)
}

/// `CLIENT PAUSE timeout [WRITE | ALL]`.
///
/// A pause given while clients are already paused does not shorten the
/// pause or narrow it: the later of the two ends holds, and all clients stay
/// paused if either pause was of all of them.
/// Whether keys whose time has passed are to stay where they are for now:
/// while writes are paused, by `CLIENT PAUSE` (`WRITE` or `ALL`), a slot
/// handoff or a manual failover. Redis does the same (`PAUSE_ACTION_EXPIRE`):
/// a read takes such a key as gone, but it is not deleted, counted in
/// `expired_keys` or announced until the pause is over, and the background
/// sweeps of keys and of hash fields wait as well. One load when nothing is
/// paused.
#[inline]
pub fn expiry_deferred() -> bool {
    #[cfg(test)]
    if crate::expiry::undisturbed() {
        return false;
    }
    PAUSE_UNTIL_MS.load(Ordering::Relaxed) != 0 && active().is_some()
}

/// Moved on by every [`set_pause`] and [`clear_pause`], under
/// [`FLAG_LOCK`]: a `CLIENT PAUSE` that failed undoes its pause only if no
/// other has been set or ended since. Comparing `PAUSE_UNTIL_MS` alone took
/// a pause set meanwhile that ended no later than its own for its own, and
/// undid it: that pause's caller had been answered OK for a pause that was
/// gone (#634).
static PAUSE_GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn set_pause(duration_ms: i64, write_only: bool) {
    let _flag = FLAG_LOCK.lock();
    set_pause_held(duration_ms, write_only);
}

/// [`set_pause`], with [`FLAG_LOCK`] held.
fn set_pause_held(duration_ms: i64, write_only: bool) {
    PAUSE_GENERATION.fetch_add(1, Ordering::SeqCst);
    let end = now_ms().saturating_add(duration_ms);
    let (end, write_only) = match active() {
        Some(was_write_only) => (
            end.max(PAUSE_UNTIL_MS.load(Ordering::Relaxed)),
            write_only && was_write_only,
        ),
        None => (end, write_only),
    };
    PAUSE_MODE_WRITE_ONLY.store(write_only, Ordering::Relaxed);
    PAUSE_UNTIL_MS.store(end, Ordering::Relaxed); // gate last
}

/// What [`set_pause_undoable`] found, and set: what [`undo_pause`] needs to
/// take back that pause and that pause only.
#[derive(Debug)]
pub struct Undo {
    /// The pause in force before: its end and whether it held only writers.
    before: Option<(i64, bool)>,
    /// [`PAUSE_GENERATION`] once this pause was set.
    generation: u64,
}

/// [`set_pause`], for a pause that may have to be taken back (a shutdown
/// that fails or is aborted): [`undo_pause`] then leaves what was in force
/// before it, a `CLIENT PAUSE`, a failover's or a slot migration's hold of
/// writes, as it was.
pub fn set_pause_undoable(duration_ms: i64, write_only: bool) -> Undo {
    let _flag = FLAG_LOCK.lock();
    let before =
        active().map(|was_write_only| (PAUSE_UNTIL_MS.load(Ordering::SeqCst), was_write_only));
    set_pause_held(duration_ms, write_only);
    Undo {
        before,
        generation: PAUSE_GENERATION.load(Ordering::SeqCst),
    }
}

/// Take back the pause of [`set_pause_undoable`]: back to the pause that was
/// in force before it, or to none. Only that pause: one ended since (by
/// `CLIENT UNPAUSE`) stays ended, and the hold of a handoff or a
/// `CLIENT PAUSE` set since stays until `clear_pause` lifts it, a hold of
/// writers alone, as `hold_writes` holds them.
pub fn undo_pause(undo: Undo) {
    let _flag = FLAG_LOCK.lock();
    if PAUSE_UNTIL_MS.load(Ordering::SeqCst) <= 0 {
        // Ended meanwhile (`CLIENT UNPAUSE`), and stays so.
        return;
    }
    let set_since = PAUSE_GENERATION.load(Ordering::SeqCst) != undo.generation;
    if set_since {
        // A handoff or a `CLIENT PAUSE` paused writes meanwhile, merged into
        // ours. Whoever set it was told the writes are held, so they stay
        // held: until the handoff's `clear_pause`, or `CLIENT UNPAUSE` (a
        // `CLIENT PAUSE` set meanwhile no longer ends at its own time). Only
        // the readers ours held go on.
        PAUSE_GENERATION.fetch_add(1, Ordering::SeqCst);
        let write_only = undo.before.is_none_or(|(_, was_write_only)| was_write_only);
        PAUSE_MODE_WRITE_ONLY.store(write_only, Ordering::Relaxed);
    } else if let Some((until, was_write_only)) = undo.before {
        PAUSE_GENERATION.fetch_add(1, Ordering::SeqCst);
        PAUSE_MODE_WRITE_ONLY.store(was_write_only, Ordering::Relaxed);
        PAUSE_UNTIL_MS.store(until, Ordering::SeqCst);
    } else {
        clear_pause_held();
        return;
    }
    // The clients held may now go on (the readers, under a pause of writers).
    CHANGED.notify_waiters();
}

/// How long `CLIENT PAUSE` waits at most for the writes that are in the
/// write gate when it pauses clients: the default `busy-reply-threshold`,
/// past which a command still running is taken to be stuck. They are
/// normally gone in microseconds. In debug builds a test may set it
/// (`KIVIDB_TEST_IN_FLIGHT_WAIT_MS`).
fn in_flight_wait_max() -> std::time::Duration {
    #[cfg(debug_assertions)]
    {
        static SET: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
        if let Some(ms) = *SET.get_or_init(|| {
            std::env::var("KIVIDB_TEST_IN_FLIGHT_WAIT_MS")
                .ok()
                .and_then(|ms| ms.parse().ok())
        }) {
            return std::time::Duration::from_millis(ms);
        }
    }
    std::time::Duration::from_secs(5)
}

/// Held while `CLIENT PAUSE` raises [`CLIENT_PAUSE`] with its pause, and
/// while the flag is taken down: a pause ending must not take down the flag
/// of one being set (see [`end_client_pause_flag`]).
static FLAG_LOCK: parking_lot::Mutex<()> = parking_lot::const_mutex(());

/// What `CLIENT PAUSE` answers when the writes in progress did not finish in
/// time ([`pause_clients`]).
pub const PAUSE_DID_NOT_TAKE_HOLD: &str =
    "ERR writes in progress did not finish before the pause could take hold";

/// `CLIENT PAUSE timeout [WRITE | ALL]`: pause clients ([`set_pause`]), and
/// return once every write that got past the pause before it was set has
/// either been applied (counted in `master_repl_offset` and queued for the
/// replicas) or is going to be held.
///
/// A write checks the pause in its connection loop, before it enters the
/// write gate. One that passed that check an instant before the pause was
/// set is either in the gate now, and waited out here, or not there yet: it
/// then finds [`CLIENT_PAUSE`] up once it is in the gate
/// ([`held_in_gate`]), steps out again and is held with the others. So when
/// this returns nothing more is written until the pause ends, and the
/// master's offset covers every write a client has been told is done: a
/// switchover may promote a replica that has reached it (#629). Redis has
/// nothing to wait for: it runs one command at a time.
///
/// The wait is for the writes in the gate, which take microseconds, and not
/// for one held up before it, however long: behind a script or a
/// transaction, on a stalled thread, parked in a blocking command. It does
/// not wait for itself: inside a transaction or a script, which hold the
/// gate, the slot of this thread is passed over (their writes are done
/// before they reply, and nothing runs beside them).
///
/// A write still in the gate after [`in_flight_wait_max`] (a `FLUSHALL`, a
/// `DEL` of a huge key, a long script), or a pause (not of no time) that
/// ended before the writes did, fails it with [`PAUSE_DID_NOT_TAKE_HOLD`]: the write would
/// be acknowledged after the offset a switchover reads. What this call
/// paused is then undone, if nothing has changed the pause since, so a
/// `CLIENT PAUSE` that failed has paused nothing.
pub fn pause_clients(duration_ms: i64, write_only: bool) -> Result<(), &'static str> {
    pause_clients_within(duration_ms, write_only, in_flight_wait_max())
}

fn pause_clients_within(
    duration_ms: i64,
    write_only: bool,
    limit: std::time::Duration,
) -> Result<(), &'static str> {
    let (before, ours, generation) = {
        let _flag = FLAG_LOCK.lock();
        let before =
            active().map(|was_write_only| (PAUSE_UNTIL_MS.load(Ordering::SeqCst), was_write_only));
        set_pause_held(duration_ms, write_only);
        // After the pause, before the wait: a write that enters the gate once
        // the wait has passed its slot sees both.
        HANDOFF.fetch_or(CLIENT_PAUSE, Ordering::SeqCst);
        (
            before,
            PAUSE_UNTIL_MS.load(Ordering::SeqCst),
            PAUSE_GENERATION.load(Ordering::SeqCst),
        )
    };
    let deadline = std::time::Instant::now() + limit;
    // A pause of no time is over at once: its writes are waited out all the
    // same, and it answers OK, as in Redis. Nothing to wait for in a
    // transaction or a script that runs alone: no other command is running,
    // and the ones waiting for the command gate find the flag in the write
    // gate. (A wait from there could also wait for a cut, of a full sync
    // say, that is itself waiting for this thread's slot.)
    let waited_out = crate::command_gate::alone_on_this_thread()
        || crate::cluster::migration::off_the_runtime(|| {
            crate::write_gate::wait_out_writes(deadline, || duration_ms == 0 || active().is_some())
        });
    if waited_out {
        return Ok(());
    }
    log_warn!(
        "CLIENT PAUSE refused: a write in progress when clients were paused had not finished \
         after {} ms, or the pause ended first; nothing is paused by it",
        limit.as_millis()
    );
    let _flag = FLAG_LOCK.lock();
    if PAUSE_GENERATION.load(Ordering::SeqCst) == generation
        && PAUSE_UNTIL_MS.load(Ordering::SeqCst) == ours
    {
        match before {
            Some((until, was_write_only)) => {
                PAUSE_MODE_WRITE_ONLY.store(was_write_only, Ordering::Relaxed);
                PAUSE_UNTIL_MS.store(until, Ordering::SeqCst);
            }
            None => clear_pause_held(),
        }
    }
    Err(PAUSE_DID_NOT_TAKE_HOLD)
}

/// What a write that got past a `CLIENT PAUSE` before it was set returns
/// from inside the write gate in place of a reply, when its connection
/// cannot be asked to hold it as a parked command is
/// (`blocking::hold_for_pause`): a script, which runs on the runner thread
/// or off the runtime, or a command on the connection's slow path. The
/// connection sends no reply for it: it reads the command again, and its
/// pause check holds it (an `EXEC`, which the connection runs itself, goes
/// back the same way: `exec_held_in_gate`). No reply begins with a 0 byte.
pub const HELD_IN_GATE: &[u8] = b"\0held by CLIENT PAUSE\0";

/// Whether `reply` is [`HELD_IN_GATE`].
#[inline]
pub fn is_held(reply: &[u8]) -> bool {
    reply.first() == Some(&0) && reply == HELD_IN_GATE
}

thread_local! {
    /// What a command run on this thread does when it is sent back from its
    /// gates to wait out a handoff or a move of its keys: 0, it waits here
    /// (`handler::dispatched_again_after_waiting`); 1, it is handed back
    /// instead, not run, for a thread that may wait to run it again (a
    /// queued script run on a worker thread: `lua_vm_blocking`); 2, one
    /// was.
    static HAND_BACK: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Run `run` with every wait out of the gates handed back instead of waited
/// out on this thread ([`hands_back_a_wait`]); and whether one was.
#[cfg_attr(not(feature = "lua"), allow(dead_code))]
pub fn handing_back_waits<T>(run: impl FnOnce() -> T) -> (T, bool) {
    let before = HAND_BACK.with(|h| h.replace(1));
    let out = run();
    let handed = HAND_BACK.with(|h| h.replace(before)) == 2;
    (out, handed)
}

/// For a command sent back from its gates to wait: whether it is to be
/// handed back instead of waiting on this thread ([`handing_back_waits`]).
/// Its reply is then [`HELD_IN_GATE`], which `execute_command` takes as a
/// command that has not run.
#[cold]
pub fn hands_back_a_wait() -> bool {
    HAND_BACK.with(|h| {
        if h.get() == 0 {
            return false;
        }
        h.set(2);
        true
    })
}

/// Whether a write that has just entered the write gate, `cmd` (an `EXEC`
/// of `queued`), got past a `CLIENT PAUSE` before it was set, and is to step
/// out of the gate again and be held (see [`pause_clients`]). Asked when
/// [`writes_must_check`] has said there is something to look at, and not
/// during a handoff, which has its own way ([`handoff`]). A flag left up
/// after its pause has ended is taken down here.
#[cold]
#[inline(never)]
pub fn held_in_gate<Q: AsRef<[u8]>>(cmd: &[&[u8]], queued: &[Vec<Q>]) -> bool {
    if HANDOFF.load(Ordering::Acquire) & CLIENT_PAUSE == 0 {
        return false;
    }
    if holds(cmd, queued) {
        return true;
    }
    if active().is_none() {
        end_client_pause_flag();
    }
    false
}

/// [`held_in_gate`], for a command outside a transaction.
#[inline]
pub fn write_held_in_gate(cmd: &[&[u8]]) -> bool {
    held_in_gate::<Vec<u8>>(cmd, &[])
}

/// [`held_in_gate`], for an `EXEC` of `queued` that has taken its gates,
/// where a handoff refuses it instead (`routing::exec_refusal_in_gate`).
pub fn exec_held_in_gate(queued: &[Vec<Vec<u8>>]) -> bool {
    !handoff() && held_in_gate(&[b"EXEC"], queued)
}

/// Take [`CLIENT_PAUSE`] down: the pause has ended. Under [`FLAG_LOCK`],
/// and only if no pause runs on: a `CLIENT PAUSE` being set holds the lock
/// from its pause to its flag, so the flag is never down, even for an
/// instant, while a pause that raised it is in force. (A write that entered
/// a slot its sweep had passed would otherwise find nothing, run, and be
/// acknowledged after the reply.) Not waited for: a `CLIENT PAUSE` holding
/// the lock raises the flag itself, and so does one that is being undone
/// take it down. A flag left up while nothing is paused costs every write a
/// look at it in the gate, until a write takes it down ([`held_in_gate`]).
fn end_client_pause_flag() {
    if HANDOFF.load(Ordering::Relaxed) & CLIENT_PAUSE == 0 {
        return;
    }
    let Some(_flag) = FLAG_LOCK.try_lock() else {
        return;
    };
    lower_client_pause_flag();
}

/// [`end_client_pause_flag`], with [`FLAG_LOCK`] held.
fn lower_client_pause_flag() {
    if PAUSE_UNTIL_MS.load(Ordering::SeqCst) <= now_ms() {
        HANDOFF.fetch_and(!CLIENT_PAUSE, Ordering::SeqCst);
    }
}

/// `KIVIDB_TEST_PRE_GATE_DELAY_MS`, never set otherwise, and read in debug
/// builds only: the first write with an argument that begins with
/// `stalled:` (a key, or a key of a script or of a transaction's command)
/// waits this long once it is past the pause check, before it enters the
/// write gate, as a write can be held up there on a busy machine. A test's
/// window to pause clients meanwhile (#629).
#[cfg(debug_assertions)]
pub fn test_stall_before_the_gate(cmd: &[&[u8]]) {
    static DELAY: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    static TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let delay = DELAY.get_or_init(|| {
        std::env::var("KIVIDB_TEST_PRE_GATE_DELAY_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
            .map(std::time::Duration::from_millis)
    });
    if let Some(delay) = *delay
        && cmd.iter().skip(1).any(|arg| arg.starts_with(b"stalled:"))
        && !TAKEN.swap(true, Ordering::Relaxed)
    {
        // Before the gate, so with it open (`command_gate::for_a_run`).
        crate::command_gate::reopen_for_a_wait();
        crate::cluster::migration::off_the_runtime(|| std::thread::sleep(delay));
    }
}

/// `KIVIDB_TEST_CLOCK_AHEAD_MS`, never set otherwise, and read in debug
/// builds only: a write on a master with an argument that begins with
/// `clock-ahead:` finds the clock this far ahead once it has looked for
/// the keys it names that are past their time
/// (`handler::expire_named_keys_first`), until it ends. A test's window
/// for a key's deadline to fall between that look and the command's own
/// lookups, with no wait: the command goes by the time it read first
/// (`script_clock::command`, #632).
#[cfg(debug_assertions)]
pub fn test_move_clock_after_the_expiry_check(cmd: &[&[u8]]) {
    static AHEAD: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    let ahead = AHEAD.get_or_init(|| {
        std::env::var("KIVIDB_TEST_CLOCK_AHEAD_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
    });
    if let Some(ms) = *ahead
        && cmd
            .iter()
            .skip(1)
            .any(|arg| arg.starts_with(b"clock-ahead:"))
    {
        crate::script_clock::test_move_clock_ahead(ms);
    }
}

/// `KIVIDB_TEST_SCRIPT_STALL_MS`, never set otherwise, and read in debug
/// builds only: a command a script calls with an argument that begins with
/// `script-stall:` (`redis.call('ECHO', 'script-stall:1')`) waits this long,
/// every time, holding what the script holds. A test's window into a script
/// part-way through what it does, without a loop sized to the machine. For
/// as long as it waits, the file `script-stall.held` is in the server's
/// working directory: a test knows from it that the script has got there,
/// and that it is still there.
#[cfg(debug_assertions)]
pub fn test_stall_in_script(cmd: &[&[u8]]) {
    static DELAY: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    let delay = DELAY.get_or_init(|| {
        std::env::var("KIVIDB_TEST_SCRIPT_STALL_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
            .map(std::time::Duration::from_millis)
    });
    if let Some(delay) = *delay
        && cmd
            .iter()
            .skip(1)
            .any(|arg| arg.starts_with(b"script-stall:"))
    {
        let _ = std::fs::write("script-stall.held", b"");
        // Off the runtime, as `test_stall_before_the_gate` waits: on a
        // worker of the Tokio runtime, the worker's other tasks go to
        // another thread, the one it had queued to run next among them
        // (tokio's LIFO slot, which no other worker takes). A script that
        // computes for as long holds them the same way; this hook is to
        // hold the script, not those.
        crate::cluster::migration::off_the_runtime(|| std::thread::sleep(delay));
        let _ = std::fs::remove_file("script-stall.held");
    }
}

pub fn clear_pause() {
    let _flag = FLAG_LOCK.lock();
    clear_pause_held();
}

/// [`clear_pause`], with [`FLAG_LOCK`] held.
fn clear_pause_held() {
    PAUSE_GENERATION.fetch_add(1, Ordering::SeqCst);
    PAUSE_MODE_WRITE_ONLY.store(false, Ordering::Relaxed);
    let held = HELD.load(Ordering::SeqCst) > 0;
    PAUSE_UNTIL_MS.store(if held { ENDING } else { 0 }, Ordering::SeqCst);
    // The last of them may have gone between the two.
    if held && HELD.load(Ordering::SeqCst) == 0 {
        let _ = PAUSE_UNTIL_MS.compare_exchange(ENDING, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
    end_handoff_flag();
    // `end_handoff_flag` cannot take the `CLIENT PAUSE` flag down itself
    // here: the lock it would try is ours.
    lower_client_pause_flag();
    CHANGED.notify_waiters();
}

/// Take the flag of a handoff's pause down, and if it was up, move the
/// routes ([`routes_moved`]) in the same change. A write that finds the
/// flag down then finds the routes moved too, and is routed again in the
/// gate, however the pause ended: the handoff's end, a hold let go,
/// `CLIENT UNPAUSE`, or its time running out. A handoff that moved slots
/// still moves the routes itself first, before `PAUSE_UNTIL_MS` is cleared,
/// for a write that sees the pause over with the flag still up
/// ([`handoff_pause_in_force`]). The flag is up only in a cluster, so the
/// count still stays 0 outside one.
fn end_handoff_flag() {
    let mut now = HANDOFF.load(Ordering::Relaxed);
    while now & HANDOFF_PAUSE != 0 {
        let ended = (now & !HANDOFF_PAUSE).wrapping_add(ROUTES_MOVED);
        match HANDOFF.compare_exchange_weak(now, ended, Ordering::SeqCst, Ordering::Relaxed) {
            Ok(_) => break,
            Err(seen) => now = seen,
        }
    }
    end_client_pause_flag();
}

/// Woken when a pause is ended, and when the last client it held goes on.
static CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// What client `id`'s command does when `PAUSE_UNTIL_MS` is not 0, before
/// it runs: wait for the clients an ended pause held to go on (at most
/// 100 ms: they are a step from it), then wait while `cmd` is held (see
/// [`holds`]). What it returns is to be kept until the command has run.
///
/// `None`: the client went while its command was held — `gone`, made only
/// then, resolved — and the command is not to run, as in Redis, which goes on
/// reading a client a pause holds and frees it (#384). Only while it is held:
/// a command the pause does not hold runs, though its client has gone, as a
/// fire-and-forget `LPUSH` sent just as a pause ends runs in Redis.
pub async fn gate<Q: AsRef<[u8]>, G: std::future::Future<Output = ()>>(
    cmd: &[&[u8]],
    queued: &[Vec<Q>],
    id: u64,
    already_blocked: bool,
    gone: impl FnOnce() -> G,
) -> Option<Option<Ran>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(100);
    while PAUSE_UNTIL_MS.load(Ordering::SeqCst) == ENDING {
        if std::time::Instant::now() >= deadline {
            // Not to wait on them again: whatever kept them, nothing is
            // paused.
            let _ = PAUSE_UNTIL_MS.compare_exchange(ENDING, 0, Ordering::SeqCst, Ordering::SeqCst);
            break;
        }
        wait_for_change(|| PAUSE_UNTIL_MS.load(Ordering::SeqCst) == ENDING).await;
    }
    if !holds(cmd, queued) {
        return Some(None);
    }
    // A resume dispatch whose slot still counts its client (see
    // `BlockedCount`) is not counted a second time.
    let held = (!already_blocked).then(Held::new);
    HELD.fetch_add(1, Ordering::SeqCst);
    // Counted off however the wait ends, the connection going with it.
    let counted = Counted;
    let gone = gone();
    let mut gone = std::pin::pin!(gone);
    while holds(cmd, queued) {
        tokio::select! {
            biased;
            () = wait_for_change(|| holds(cmd, queued)) => {}
            // Let go with its client; `held` and `counted` go with it.
            () = &mut gone => return None,
        }
    }
    drop(held);
    if PAUSE_UNTIL_MS.load(Ordering::SeqCst) == ENDING {
        // Ended: it counts until its command has run or blocked.
        std::mem::forget(counted);
        LETTING_GO.lock().push(id);
        LETTING_GO_LEN.fetch_add(1, Ordering::SeqCst);
        return Some(Some(Ran(id)));
    }
    Some(None)
}

struct Counted;

impl Drop for Counted {
    fn drop(&mut self) {
        let_go();
    }
}

/// Until [`CHANGED`] or a millisecond, whichever is first, if `still` holds
/// once the wait is set up. The millisecond is for a pause that runs out.
async fn wait_for_change(still: impl Fn() -> bool) {
    let changed = CHANGED.notified();
    tokio::pin!(changed);
    changed.as_mut().enable();
    if still() {
        let _ = tokio::time::timeout(std::time::Duration::from_millis(1), changed).await;
    }
}

/// One client fewer held: the last one ends an ending pause.
fn let_go() {
    if HELD.fetch_sub(1, Ordering::SeqCst) == 1
        && PAUSE_UNTIL_MS
            .compare_exchange(ENDING, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        CHANGED.notify_waiters();
    }
}

/// Client `id` has begun to wait in a blocking command, or its command has
/// run: if an ended pause let it go, it has gone on. (Whatever the pause is
/// now: another may have begun since.)
pub fn went_on(id: u64) {
    if LETTING_GO_LEN.load(Ordering::SeqCst) == 0 {
        return;
    }
    let mut letting_go = LETTING_GO.lock();
    if let Some(at) = letting_go.iter().position(|&other| other == id) {
        letting_go.swap_remove(at);
        LETTING_GO_LEN.fetch_sub(1, Ordering::SeqCst);
        drop(letting_go);
        let_go();
    }
}

/// Kept while the command an ended pause let go runs (see [`gate`]).
pub struct Ran(u64);

impl Drop for Ran {
    fn drop(&mut self) {
        went_on(self.0);
    }
}

/// Pause writes for a handoff (see `HANDOFF`). The caller takes its cut
/// through the write stream *after* this returns; `clear_pause` ends it.
pub fn set_handoff_pause(duration_ms: i64) {
    // The flag first, and before the caller's cut: a write that enters the
    // gate after that cut is certain to see it.
    HANDOFF.fetch_or(HANDOFF_PAUSE, Ordering::SeqCst);
    set_pause(duration_ms, true);
}

/// How long [`hold_writes`] pauses writes for: until the pause is ended, in
/// effect (a century).
const UNTIL_ENDED_MS: i64 = 100 * 365 * 24 * 3600 * 1000;

/// Pause writes as a handoff does (see `HANDOFF`), with no end of its own:
/// until `clear_pause`. For a master that is not sure it still owns its
/// slots (`ClusterState::hold_writes_until_confirmed`), and for a slot
/// migration's handoff until the source knows whether the destination took
/// the slots over (`migration::await_takeover`). A pause that ran out by
/// itself let it take writes again while its replica, or the migration's
/// destination, could be taking the slots over, and what it acknowledged
/// before it heard of that was lost (#242, #278).
pub fn hold_writes() {
    set_handoff_pause(UNTIL_ENDED_MS);
}

/// Whether a write that has just entered the write gate has to step out
/// again: a handoff is under way. One atomic load when none is.
#[inline]
pub fn handoff() -> bool {
    HANDOFF.load(Ordering::Acquire) & HANDOFF_PAUSE != 0 && handoff_pause_in_force()
}

/// Whether the pause of a handoff whose flag a write has just seen is still
/// in force, and then an acquire fence.
///
/// A handoff that ends moves the count of routes first ([`routes_moved`]),
/// then ends the pause (`clear_pause`: `PAUSE_UNTIL_MS`, then the flag). A
/// write can load the flag before that, still up, and then find the pause
/// ended: [`active`] loads `PAUSE_UNTIL_MS` relaxed. The write then asks
/// whether its routes have moved ([`routes_moved_since`]), a third load,
/// which nothing made see the count moved before the pause ended: x86 does,
/// aarch64 need not, and the write ran here, on a slot it had been handed
/// away from (#337). The fence after a load that saw the pause ended makes
/// everything done before it was ended visible. Only here, where the flag
/// was up: an ordinary write never comes this way.
#[cold]
#[inline(never)]
fn handoff_pause_in_force() -> bool {
    let in_force = active().is_some();
    std::sync::atomic::fence(Ordering::Acquire);
    in_force
}

/// Whether a write that has just entered the write gate has anything to
/// look at: a handoff ([`handoff`]), a `MIGRATE` moving keys
/// (`key_moves::names_a_moving_key`), or keys that left here, or a slot
/// that changed state, since the write was routed. `routed` is what
/// [`routes_now`] said before it was routed; 0 if it was not, outside a
/// cluster, where the count stays 0. One atomic load when none of these is
/// so.
#[inline]
pub fn writes_must_check(routed: u64) -> bool {
    HANDOFF.load(Ordering::Acquire) != routed
}

/// Whether a `MIGRATE` holds keys here (`key_moves`).
#[inline]
pub fn keys_moving() -> bool {
    HANDOFF.load(Ordering::Acquire) & KEYS_MOVING != 0
}

/// How many times keys have left here or a slot has changed state (see
/// [`HANDOFF`]). Taken by a command in a cluster before it looks for its
/// keys: whatever moves them after this, it sees in the write gate.
#[inline]
pub fn routes_now() -> u64 {
    HANDOFF.load(Ordering::Acquire) & !BITS
}

/// Whether keys have left here, or a slot has changed state, since
/// [`routes_now`] said `routed`.
pub fn routes_moved_since(routed: u64) -> bool {
    routes_now() != routed
}

/// Keys have left this node, or a slot here has changed state: a write
/// routed before this, and not yet in the write gate, is routed again there
/// (#331). In a cluster only.
pub(crate) fn routes_moved() {
    HANDOFF.fetch_add(ROUTES_MOVED, Ordering::SeqCst);
}

/// The AOF holds records the disk would not take, or a sync of it failed
/// (`aof::refusal_changed`), or neither any more: a write that enters the
/// write gate checks whether it is refused (`checked_in_gate`).
pub(crate) fn set_aof_failing(on: bool) {
    if on {
        HANDOFF.fetch_or(AOF_FAILING, Ordering::SeqCst);
    } else {
        HANDOFF.fetch_and(!AOF_FAILING, Ordering::SeqCst);
    }
}

/// `MIGRATE` holds keys here, or no longer does (`key_moves`, under its
/// lock). Before `MIGRATE` waits out the writes in the gate: a write that
/// enters the gate after that is certain to see it.
pub(crate) fn set_keys_moving(on: bool) {
    if on {
        HANDOFF.fetch_or(KEYS_MOVING, Ordering::SeqCst);
    } else {
        HANDOFF.fetch_and(!KEYS_MOVING, Ordering::SeqCst);
    }
}

/// Wait for the handoff to end. Called by a write command, outside the write
/// gate, on its worker thread: a handoff lasts as long as it takes (a manual
/// failover: until the replica has caught up and won its election; a slot
/// migration: until the source knows whether the destination took the
/// slots), or until `CLIENT UNPAUSE`.
///
/// On a worker of the multi-threaded tokio runtime (`--io-model tokio`) the
/// wait gives the worker's other tasks to another thread first
/// (`block_in_place`). A task the worker had queued to run next (tokio's
/// LIFO slot, which no other worker takes) otherwise waited with it: the
/// replication hub, woken by the write before, did, and the master's
/// handoff, which waits for the hub to have sent everything to the replica,
/// waited for the pause to run out (10 s). By then the replica had given the
/// failover up (it waits 5 s), and `CLUSTER FAILOVER` did nothing.
pub fn wait_out_handoff() {
    let wait = || {
        while handoff() {
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    };
    let on_multi_thread_runtime = tokio::runtime::Handle::try_current().is_ok_and(|runtime| {
        runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
    });
    if on_multi_thread_runtime {
        tokio::task::block_in_place(wait);
    } else {
        wait();
    }
}

/// Whether `cmd` has to wait for the pause to end. `queued` is the
/// connection's transaction, which is what an `EXEC` would run.
///
/// With all clients paused, every command waits — but for `CLIENT UNPAUSE`,
/// which Redis holds too: there, a pause of everything can only run out.
/// With only writers paused, the commands that wait are the ones that may
/// change the dataset or the replication stream: writes (not `SELECT`,
/// which writes nothing and is sent to nobody: #411), `PFCOUNT` (which
/// may rewrite its key), `PUBLISH`, a script that has not declared itself
/// free of writes, and an `EXEC` of a transaction holding any of those. A
/// command that writes only with some of its arguments (`GEORADIUS …
/// STORE`, `FUNCTION LOAD`) waits when it has them: see [`may_replicate`].
/// `SCRIPT LOAD` and `SCRIPT FLUSH` do not wait, as in Redis (#518).
///
/// A command with the wrong number of arguments is not held: it is going to
/// be refused whenever it runs, and is refused now.
pub fn holds<Q: AsRef<[u8]>>(cmd: &[&[u8]], queued: &[Vec<Q>]) -> bool {
    let Some(write_only) = active() else {
        return false;
    };
    let name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();
    if crate::commands::arity::check(&name, cmd).is_some() {
        return false;
    }
    if !write_only {
        // `SHUTDOWN ABORT` too: a shutdown pauses every client while it
        // waits for the replicas, and this is what ends that wait. And any
        // `SHUTDOWN` while one is in progress: it waits with that one. Held
        // until an abort, it would start a shutdown of its own after it.
        return !(name == "CLIENT"
            && cmd
                .get(1)
                .is_some_and(|sub| sub.eq_ignore_ascii_case(b"UNPAUSE")))
            && !(name == "SHUTDOWN"
                && (crate::shutdown::in_progress()
                    || cmd
                        .get(1)
                        .is_some_and(|sub| sub.eq_ignore_ascii_case(b"ABORT"))));
    }
    if name == "EXEC" {
        return queued.iter().any(|command| queued_may_replicate(command));
    }
    may_replicate(&name, cmd)
}

/// Whether the queued command `command` may write: what [`holds`] holds of
/// an `EXEC`, and what a transaction that reaches its gates during a
/// handoff is refused for (`routing::exec_refusal_in_gate`).
///
/// Called only while writes are paused, or when `EXEC` reaches its gates
/// during a handoff: never on a command's way through when nothing is.
pub fn queued_may_replicate<Q: AsRef<[u8]>>(command: &[Q]) -> bool {
    let Some(cmd0) = command.first() else {
        return false;
    };
    let cmd: Vec<&[u8]> = command.iter().map(|arg| arg.as_ref()).collect();
    may_replicate(
        &String::from_utf8_lossy(cmd0.as_ref()).to_ascii_uppercase(),
        &cmd,
    )
}

/// Whether running `cmd`, named `name`, may write: change the dataset or
/// the replication stream.
///
/// A command that writes only with some of its arguments is judged by them,
/// as replication judges it (`command_mutates_for_replication`):
/// `GEORADIUS` and `GEORADIUSBYMEMBER` with `STORE` or `STOREDIST`, the
/// `FUNCTION` subcommands that change what is loaded, `PFDEBUG TODENSE`,
/// `HIMPORT`, and `MIGRATE`, which deletes what it moves. They used to be
/// judged by their name alone, and so were taken for reads: a `GEORADIUS …
/// STORE` in a transaction was neither held by the pause nor refused during
/// a handoff, ran behind the handoff's back, and its write was lost with
/// the slot (#407).
///
/// `SCRIPT` is not one of them: `SCRIPT LOAD` and `SCRIPT FLUSH` change
/// the script cache, not the dataset, and Redis holds neither (`NOSCRIPT`,
/// `STALE`; neither `WRITE` nor `MAY_REPLICATE`). Holding them stalled
/// every client that loads its scripts on connect or on `NOSCRIPT` for the
/// whole pause, the ones that only read too (#518). They are sent to nobody
/// now (#705), so a pause has nothing of theirs to keep out of the stream.
fn may_replicate(name: &str, cmd: &[&[u8]]) -> bool {
    #[cfg(feature = "lua")]
    let declared_read_only = |name: &str, first: &[u8]| match name {
        "EVAL" => crate::commands::script_declares_no_writes(first),
        "EVALSHA" => crate::commands::cached_script_declares_no_writes(first),
        _ => crate::commands::function_declares_no_writes(first),
    };
    #[cfg(not(feature = "lua"))]
    let declared_read_only = |_: &str, _: &[u8]| false;
    match name {
        "PFCOUNT" | "PUBLISH" | "SPUBLISH" => true,
        // Writes nothing (#411), nor anything in the dataset (#518).
        "SELECT" | "SCRIPT" => false,
        "EVAL" | "EVALSHA" | "FCALL" => !cmd
            .get(1)
            .copied()
            .is_some_and(|first| declared_read_only(name, first)),
        "EVAL_RO" | "EVALSHA_RO" | "FCALL_RO" => false,
        _ => crate::replication::command_mutates_for_replication(name, cmd),
    }
}

/// A client held by the pause is a blocked client, for as long as it is.
pub struct Held;

impl Held {
    pub fn new() -> Self {
        crate::stats::BLOCKED_CLIENTS.fetch_add(1, Ordering::Relaxed);
        Held
    }
}

impl Default for Held {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        crate::stats::BLOCKED_CLIENTS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Held by a unit test that sets or ends the pause, which is the process's.
#[cfg(test)]
pub(crate) static TEST_LOCK: parking_lot::Mutex<()> = parking_lot::const_mutex(());

#[cfg(test)]
mod tests {
    use super::*;

    // One test, because the pause is the process's.
    #[test]
    fn the_longer_and_the_wider_pause_holds() {
        let _pause = TEST_LOCK.lock();
        clear_pause();
        assert_eq!(active(), None);
        set_pause(60_000, true);
        assert_eq!(active(), Some(true));
        // A shorter pause does not end it sooner.
        let end = PAUSE_UNTIL_MS.load(Ordering::Relaxed);
        set_pause(10, true);
        assert_eq!(PAUSE_UNTIL_MS.load(Ordering::Relaxed), end);
        // A pause of everybody widens it, and a later one of writers does not
        // narrow it again.
        set_pause(10, false);
        assert_eq!(active(), Some(false));
        set_pause(10, true);
        assert_eq!(active(), Some(false));

        let none: &[Vec<Vec<u8>>] = &[];
        assert!(holds(&[b"GET", b"k"], none));
        assert!(!holds(&[b"CLIENT", b"UNPAUSE"], none));
        clear_pause();
        set_pause(60_000, true);
        assert!(!holds(&[b"GET", b"k"], none));
        assert!(holds(&[b"SET", b"k", b"v"], none));
        assert!(holds(&[b"PUBLISH", b"c", b"m"], none));
        // Refused at once, not after the pause.
        assert!(!holds(&[b"SET", b"k"], none));
        // An EXEC waits if what it would run does.
        let reads = vec![vec![b"GET".to_vec(), b"k".to_vec()]];
        let writes = vec![vec![b"SET".to_vec(), b"k".to_vec(), b"v".to_vec()]];
        assert!(!holds(&[b"EXEC"], &reads));
        assert!(holds(&[b"EXEC"], &writes));
        // A command that writes only with some of its arguments waits when
        // it has them, alone or in a transaction (#407).
        let georadius: &[&[u8]] = &[b"GEORADIUS", b"src", b"15", b"37", b"200", b"km"];
        let store: &[&[u8]] = &[
            b"GEORADIUS",
            b"src",
            b"15",
            b"37",
            b"200",
            b"km",
            b"STORE",
            b"dst",
        ];
        let storedist: &[&[u8]] = &[
            b"GEORADIUSBYMEMBER",
            b"src",
            b"m",
            b"10",
            b"km",
            b"STOREDIST",
            b"dst",
        ];
        assert!(!holds(georadius, none));
        assert!(holds(store, none));
        assert!(holds(storedist, none));
        let queue = |cmd: &[&[u8]]| vec![cmd.iter().map(|arg| arg.to_vec()).collect::<Vec<_>>()];
        assert!(!holds(&[b"EXEC"], &queue(georadius)));
        assert!(holds(&[b"EXEC"], &queue(store)));
        assert!(holds(&[b"EXEC"], &queue(storedist)));
        assert!(holds(&[b"FUNCTION", b"LOAD", b"code"], none));
        assert!(holds(&[b"FUNCTION", b"DELETE", b"lib"], none));
        assert!(holds(&[b"FUNCTION", b"FLUSH"], none));
        assert!(!holds(&[b"FUNCTION", b"LIST"], none));
        // The script cache is not the dataset: Redis holds no `SCRIPT`
        // subcommand, alone or in a transaction, and nor is a transaction
        // refused for one during a handoff (#518).
        assert!(!holds(&[b"SCRIPT", b"LOAD", b"return 1"], none));
        assert!(!holds(&[b"SCRIPT", b"FLUSH"], none));
        assert!(!holds(&[b"SCRIPT", b"FLUSH", b"ASYNC"], none));
        assert!(!holds(&[b"SCRIPT", b"EXISTS", b"0123"], none));
        let script_load = vec![vec![
            b"SCRIPT".to_vec(),
            b"LOAD".to_vec(),
            b"return 1".to_vec(),
        ]];
        assert!(!holds(&[b"EXEC"], &script_load));
        assert!(!script_load.iter().any(|c| queued_may_replicate(c)));
        let script_load_and_write = vec![
            script_load[0].clone(),
            vec![b"SET".to_vec(), b"k".to_vec(), b"v".to_vec()],
        ];
        assert!(holds(&[b"EXEC"], &script_load_and_write));
        assert!(holds(
            &[b"MIGRATE", b"127.0.0.1", b"6379", b"k", b"0", b"1000"],
            none
        ));
        // `SELECT` is propagated, but writes nothing: it is not held, alone
        // or in a transaction, nor is a transaction refused for it during a
        // handoff (`queued_may_replicate`, #411).
        assert!(!holds(&[b"SELECT", b"1"], none));
        let select_and_read = vec![
            vec![b"SELECT".to_vec(), b"1".to_vec()],
            vec![b"GET".to_vec(), b"k".to_vec()],
        ];
        assert!(!holds(&[b"EXEC"], &select_and_read));
        assert!(!select_and_read.iter().any(|c| queued_may_replicate(c)));
        let select_and_write = vec![
            vec![b"SELECT".to_vec(), b"1".to_vec()],
            vec![b"SET".to_vec(), b"k".to_vec(), b"v".to_vec()],
        ];
        assert!(holds(&[b"EXEC"], &select_and_write));
        clear_pause();
        assert!(!holds(&[b"SET", b"k", b"v"], none));

        // A handoff is a pause of writers that writes in the gate can see;
        // CLIENT PAUSE is not one, and it ends with its pause.
        assert!(!handoff());
        set_pause(60_000, true);
        assert!(!handoff());
        clear_pause();
        set_handoff_pause(60_000);
        assert!(handoff() && holds(&[b"SET", b"k", b"v"], none));
        clear_pause();
        assert!(!handoff());
        set_handoff_pause(1);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(!handoff());
        // ... and a later CLIENT PAUSE is not mistaken for one.
        set_pause(60_000, true);
        assert!(!handoff());
        clear_pause();
        // Writes held until further notice are a handoff, and end with it.
        hold_writes();
        assert!(handoff() && holds(&[b"SET", b"k", b"v"], none));
        assert!(!holds(&[b"GET", b"k"], none));
        clear_pause();
        assert!(!handoff());

        // CLIENT PAUSE raises a flag of its own, which a write in the gate
        // looks at (#629): it is no handoff, and it comes down with its
        // pause, however that ends.
        let client_flag = || HANDOFF.load(Ordering::SeqCst) & CLIENT_PAUSE != 0;
        assert!(!client_flag());
        pause_clients(60_000, true).unwrap();
        assert!(client_flag() && !handoff());
        assert!(write_held_in_gate(&[b"SET", b"k", b"v"]));
        assert!(!write_held_in_gate(&[b"GET", b"k"]));
        assert!(exec_held_in_gate(&writes) && !exec_held_in_gate(&reads));
        assert!(client_flag());
        clear_pause();
        assert!(!client_flag() && !write_held_in_gate(&[b"SET", b"k", b"v"]));
        // Ended by its time: taken down by the first write that looks.
        let _ = pause_clients(1, false);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(!write_held_in_gate(&[b"SET", b"k", b"v"]));
        assert!(!client_flag());
        // A handoff during a CLIENT PAUSE is a handoff, and a write in the
        // gate waits it out rather than going back to be held.
        pause_clients(60_000, true).unwrap();
        set_handoff_pause(60_000);
        assert!(handoff() && !exec_held_in_gate(&writes));
        clear_pause();
        assert!(!handoff() && !client_flag());
        // Neither moves the routes the count of which is above the flags.
        let routed = routes_now();
        pause_clients(60_000, true).unwrap();
        assert!(!routes_moved_since(routed));
        clear_pause();

        // The flag is not taken down while a pause runs on, nor while a
        // CLIENT PAUSE is raising it with its pause (it holds FLAG_LOCK): a
        // pause that had ended could otherwise take down the flag of the
        // one being set, after its sweep had passed a write's slot.
        pause_clients(60_000, true).unwrap();
        end_client_pause_flag();
        assert!(client_flag(), "the flag of a pause in force came down");
        clear_pause();
        HANDOFF.fetch_or(CLIENT_PAUSE, Ordering::SeqCst);
        PAUSE_UNTIL_MS.store(now_ms() - 10, Ordering::SeqCst);
        {
            let _setting = FLAG_LOCK.lock();
            end_client_pause_flag();
            assert!(
                client_flag(),
                "taken down while a CLIENT PAUSE held the lock"
            );
        }
        end_client_pause_flag();
        assert!(!client_flag());
        PAUSE_UNTIL_MS.store(0, Ordering::SeqCst);

        // A write still in the gate when the time runs out: the pause fails,
        // and is undone, back to the pause there was before it.
        let (in_gate, out) = (
            std::sync::Arc::new(std::sync::Barrier::new(2)),
            std::sync::Arc::new(std::sync::Barrier::new(2)),
        );
        let writer = {
            let (in_gate, out) = (std::sync::Arc::clone(&in_gate), std::sync::Arc::clone(&out));
            crate::cpus::spawn(move || {
                let _gate = crate::write_gate::enter();
                in_gate.wait();
                out.wait();
            })
        };
        in_gate.wait();
        let limit = std::time::Duration::from_millis(30);
        assert_eq!(
            pause_clients_within(60_000, true, limit),
            Err(PAUSE_DID_NOT_TAKE_HOLD)
        );
        assert_eq!(active(), None, "a failed CLIENT PAUSE left clients paused");
        assert!(!client_flag());
        set_pause(60_000, false);
        let before = PAUSE_UNTIL_MS.load(Ordering::SeqCst);
        assert_eq!(
            pause_clients_within(120_000, true, limit),
            Err(PAUSE_DID_NOT_TAKE_HOLD)
        );
        assert_eq!(active(), Some(false));
        assert_eq!(PAUSE_UNTIL_MS.load(Ordering::SeqCst), before);
        // A pause set while a failing one waits, and ending no later than
        // it, leaves `PAUSE_UNTIL_MS` as the failing one set it. It is not
        // undone with it (#634).
        clear_pause();
        let failing = crate::cpus::spawn(move || pause_clients_within(60_000, true, limit * 10));
        while active().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let failing_until = PAUSE_UNTIL_MS.load(Ordering::SeqCst);
        set_pause(30_000, true);
        assert_eq!(PAUSE_UNTIL_MS.load(Ordering::SeqCst), failing_until);
        assert_eq!(failing.join().unwrap(), Err(PAUSE_DID_NOT_TAKE_HOLD));
        assert_eq!(
            active(),
            Some(true),
            "the pause set meanwhile was undone with the one that failed"
        );
        clear_pause();
        out.wait();
        writer.join().unwrap();
        let enough = std::time::Duration::from_secs(5);
        assert_eq!(pause_clients_within(60_000, true, enough), Ok(()));
        clear_pause();
        assert!(!client_flag());

        // A write that waits out a handoff on a worker of the multi-threaded
        // runtime leaves that worker's other tasks to run. Here the one that
        // ends the handoff, which the worker would have run next (its LIFO
        // slot, which no other worker takes): it used to wait with the
        // write, until the pause ran out.
        set_handoff_pause(20_000);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let started = std::time::Instant::now();
        runtime.block_on(async {
            tokio::spawn(async {
                let ender = tokio::spawn(async { clear_pause() });
                wait_out_handoff();
                ender.await.unwrap();
            })
            .await
            .unwrap();
        });
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the handoff was waited out for {:?}",
            started.elapsed()
        );
        assert!(!handoff());
    }

    /// A pause that is taken back (a shutdown that failed) leaves the pause
    /// in force before it as it was: a `CLIENT PAUSE`, a handoff's hold. One
    /// ended meanwhile stays ended, and a handoff's hold set meanwhile stays.
    #[test]
    fn an_undone_pause_leaves_the_one_before_it() {
        let _pause = TEST_LOCK.lock();
        const LONG: i64 = 100 * 365 * 24 * 3600 * 1000;
        let none: &[Vec<Vec<u8>>] = &[];
        let set: &[&[u8]] = &[b"SET", b"k", b"v"];
        let get: &[&[u8]] = &[b"GET", b"k"];
        clear_pause();

        // Nothing before: nothing after.
        let undo = set_pause_undoable(LONG, false);
        assert_eq!(active(), Some(false));
        undo_pause(undo);
        assert_eq!(active(), None);

        // A CLIENT PAUSE WRITE before: it holds the writes still, until its
        // own end, and the reads go on.
        pause_clients(60_000, true).unwrap();
        let end = PAUSE_UNTIL_MS.load(Ordering::SeqCst);
        let undo = set_pause_undoable(LONG, false);
        assert!(holds(get, none));
        undo_pause(undo);
        assert_eq!(active(), Some(true));
        assert_eq!(PAUSE_UNTIL_MS.load(Ordering::SeqCst), end);
        assert!(holds(set, none) && !holds(get, none));
        assert!(HANDOFF.load(Ordering::SeqCst) & CLIENT_PAUSE != 0);
        clear_pause();

        // A handoff's hold before: it is still a handoff.
        hold_writes();
        let undo = set_pause_undoable(LONG, false);
        undo_pause(undo);
        assert!(handoff() && holds(set, none) && !holds(get, none));
        clear_pause();
        assert!(!handoff());

        // A handoff's hold set meanwhile: it stays, of writers alone.
        let undo = set_pause_undoable(LONG, false);
        hold_writes();
        undo_pause(undo);
        assert!(handoff() && holds(set, none) && !holds(get, none));
        clear_pause();

        // A CLIENT PAUSE set meanwhile: its client was told the writes are
        // held, and they are, until CLIENT UNPAUSE.
        let undo = set_pause_undoable(LONG, false);
        pause_clients(60_000, true).unwrap();
        undo_pause(undo);
        assert!(holds(set, none) && !holds(get, none));
        clear_pause();
        assert_eq!(active(), None);

        // Ended meanwhile (CLIENT UNPAUSE): it stays ended.
        let undo = set_pause_undoable(LONG, false);
        clear_pause();
        undo_pause(undo);
        assert_eq!(active(), None);
    }
}
