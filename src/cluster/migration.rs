// src/cluster/migration.rs
//
// Atomic slot migration — `CLUSTER MIGRATION` (Redis 8.4).
//
// `CLUSTER MIGRATION IMPORT <start> <end> ...` on the destination master moves
// whole slot ranges to it from the node that owns them, without the
// key-by-key MIGRATING / IMPORTING dance and without clients ever seeing an
// `-ASK` or `-TRYAGAIN`: until the last instant every command for those slots
// is served by the source, and from that instant by the destination.
//
// How it works, with S the source and D the destination:
//
//   1. D asks S to start (`CLUSTER SYNCSLOTS START`).
//   2. S closes the write gate for an instant. In that instant it attaches a
//      tap to its write stream and lists the keys in the slots. It then
//      captures them a few at a time, each round in an instant of its own
//      with the gate closed, so the copies and the stream meet exactly, as
//      they do for a full resync or a backup (see `Capture`).
//   3. S sends each round's keys to D, and the writes that have touched
//      those slots since, as they happen: a write of a key not sent yet is
//      in that key's copy. D applies them but does not own the slots yet,
//      so clients are still sent to S.
//   4. When the stream has caught up, S pauses client writes, sends the last
//      of the stream, and asks D to take over. D claims the slots with a new
//      epoch; S records D as their owner, resumes writes — which for those
//      slots now redirect to D — and deletes its copy of the keys.
//
// If anything fails before step 4 completes, S simply carries on owning the
// slots, D throws away what it had received, and D tries again. If D's
// answer to the takeover does not come, S keeps writes paused until it
// knows whether D took the slots (see `await_takeover`).
//
// S pushes to D over an ordinary client connection, authenticating with the
// same credentials replication uses (`masteruser` / `masterauth`).

use super::{ClusterState, MigrationState, NodeId, key_hash_slot};
use crate::cpus::BuilderExt as _;
use crate::replication::{HubTx, ReplPayload, ReplState};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Inclusive slot ranges.
pub type Ranges = Vec<(u16, u16)>;

// `cluster-slot-migration-handoff-max-lag-bytes` and
// `cluster-slot-migration-write-pause-timeout` as `CONFIG SET` last made
// them; `UNSET` until then, and the values the server started with apply.
// Read at the start of each handoff, so a change applies to the next one.
const UNSET: u64 = u64::MAX;
static HANDOFF_MAX_LAG_BYTES: AtomicU64 = AtomicU64::new(UNSET);
static WRITE_PAUSE_TIMEOUT_MS: AtomicU64 = AtomicU64::new(UNSET);

/// How far behind the stream may be when the handoff starts.
pub fn handoff_max_lag_bytes(config: &crate::config::Config) -> u64 {
    match HANDOFF_MAX_LAG_BYTES.load(Ordering::Relaxed) {
        UNSET => config.cluster_slot_migration_handoff_max_lag_bytes,
        v => v,
    }
}

/// How long the handoff may hold client writes, in milliseconds.
pub fn write_pause_timeout_ms(config: &crate::config::Config) -> u64 {
    match WRITE_PAUSE_TIMEOUT_MS.load(Ordering::Relaxed) {
        UNSET => config.cluster_slot_migration_write_pause_timeout,
        v => v,
    }
}

/// `CONFIG SET cluster-slot-migration-handoff-max-lag-bytes`.
pub fn set_handoff_max_lag_bytes(bytes: u64) {
    HANDOFF_MAX_LAG_BYTES.store(bytes.min(UNSET - 1), Ordering::Relaxed);
}

/// `CONFIG SET cluster-slot-migration-write-pause-timeout`.
pub fn set_write_pause_timeout_ms(ms: u64) {
    WRITE_PAUSE_TIMEOUT_MS.store(ms.min(UNSET - 1), Ordering::Relaxed);
}

/// Finished tasks kept for `CLUSTER MIGRATION STATUS`.
const FINISHED_TASKS_KEPT: usize = 64;
/// Commands per round trip while sending.
const BATCH_COMMANDS: usize = 256;
const BATCH_BYTES: usize = 4 * 1024 * 1024;
/// How long the destination waits without hearing from the source before it
/// gives the attempt up.
const SOURCE_SILENCE_LIMIT: Duration = Duration::from_secs(30);

/// [`SOURCE_SILENCE_LIMIT`], or, for the tests, what
/// `KIVIDB_TEST_SOURCE_SILENCE_MS` says (never set otherwise).
fn source_silence_limit() -> Duration {
    static LIMIT: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("KIVIDB_TEST_SOURCE_SILENCE_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
            .map(Duration::from_millis)
            .unwrap_or(SOURCE_SILENCE_LIMIT)
    })
}
const RETRY_DELAY: Duration = Duration::from_secs(1);
/// The longest an import waits between attempts after refused takeovers.
const RETRY_DELAY_MAX: Duration = Duration::from_secs(30);
/// The longest a takeover waits for the AOF and this node's replicas.
const TAKEOVER_WAIT_MAX: Duration = Duration::from_secs(2);
const IO_TIMEOUT: Duration = Duration::from_secs(30);
/// The destination's answers to `CLUSTER SYNCSLOTS FAIL` that are not a
/// promise that the slots stay with the source (see [`Registry::fence`]).
const FENCE_TAKEN: &str = "the slots have been taken over";
const FENCE_BUSY: &str = "the slots are being taken over";
/// What [`parse_ranges`] says of an argument that is not a slot.
const INVALID_SLOT: &str = "Invalid or out of range slot";
/// How often a source that does not know whether the destination took the
/// slots over asks it, and how often it says why writes are still held.
const ASK_AGAIN: Duration = Duration::from_millis(200);
const LOG_HELD_EVERY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    /// This node is the destination.
    Import,
    /// This node is the source.
    Migrate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskState {
    InProgress,
    Completed,
    Failed,
    Canceled,
}

impl TaskState {
    pub fn name(self) -> &'static str {
        match self {
            TaskState::InProgress => "in_progress",
            TaskState::Completed => "completed",
            TaskState::Failed => "failed",
            TaskState::Canceled => "canceled",
        }
    }
}

#[derive(Clone)]
pub struct Task {
    pub id: String,
    pub ranges: Ranges,
    pub source: NodeId,
    pub dest: NodeId,
    pub operation: Operation,
    pub state: TaskState,
    pub last_error: String,
    pub retries: u64,
    pub create_time_ms: u64,
    pub start_time_ms: u64,
    pub end_time_ms: u64,
    /// How long client writes were held on this node for the migration, all
    /// told: while the slots were captured, and at the handoff.
    pub write_pause_ms: u64,
    /// The longest single hold while the slots were captured: the most a
    /// write waited for the capture (see `Capture`).
    pub capture_pause_ms: u64,
    /// Asks the task's thread to stop.
    pub cancel: Arc<AtomicBool>,
    /// Import only: when the source last sent anything (Unix ms).
    pub last_activity_ms: Arc<AtomicU64>,
    /// Import only: the source reported that this attempt failed. A
    /// `TAKEOVER` that comes after it is refused (see [`Registry::fence`]).
    pub attempt_failed: Arc<AtomicBool>,
    /// Import only: the client id this node gave out last before it asked
    /// the source to start the current attempt. The source connects for
    /// each attempt afresh, after it has been asked, so a `TAKEOVER` on a
    /// connection of this id or a lower one belongs to an earlier attempt,
    /// and is refused.
    pub attempt_floor: Arc<AtomicU64>,
    /// Import only: a `TAKEOVER` has begun taking the slots over. From then
    /// on the source can no longer be told that they were not taken.
    pub taking_over: bool,
    /// Import only: why this node last refused to take the slots over (it
    /// waits for its AOF and its replicas first, see `take_over_now`), for
    /// `CLUSTER MIGRATION STATUS`; empty if it never has.
    pub takeover_refused: String,
    /// Import only: how many takeovers this node refused in a row: the next
    /// attempt waits longer each time ([`retry_delay`]).
    pub takeover_refusals: u32,
    /// When the task ended, on the monotonic clock (`end_time_ms` is the
    /// wall clock's, for `CLUSTER MIGRATION STATUS`).
    pub ended_at: Option<Instant>,
    /// Import only: the keys this node held of the slots before the source
    /// was first asked to send any, noted then. An import that does not
    /// complete deletes only the others: those it brought (#745). Let go
    /// of when the task ends ([`Registry::finish`]).
    pub held_before: Arc<Mutex<Held>>,
}

/// [`Task::held_before`].
#[derive(Default, Clone)]
pub enum Held {
    /// Not noted yet: the source has not been asked for anything.
    #[default]
    NotYet,
    Noted(Arc<HeldBefore>),
    /// The task has ended, and no longer needs them.
    Released,
}

impl Task {
    /// The keys held before the import, once noted and until it ends.
    fn held(&self) -> Held {
        self.held_before.lock().clone()
    }
}

/// At most this many keys held before an import are noted by name, or
/// [`HELD_BEFORE_MAX_BYTES`] bytes of names; past either, every key of the
/// import's slots that had any is kept if it does not complete.
const HELD_BEFORE_MAX_KEYS: usize = 1 << 20;
const HELD_BEFORE_MAX_BYTES: usize = 64 << 20;

/// The keys a node held of the slots of an import before the source was
/// first asked to send any (see [`Task::held_before`]). Orphans, mostly:
/// keys of a slot it lost, or that its old master handed over, and a copy
/// of which the owner may not have (#517).
#[derive(Default)]
pub struct HeldBefore {
    pub(super) keys: std::collections::HashSet<crate::store::Key>,
    /// The slots of those keys, in order.
    pub(super) slots: Vec<u16>,
    /// There were too many to note by name ([`HELD_BEFORE_MAX_KEYS`]):
    /// `keys` is empty, and every key of `slots` is kept.
    pub(super) whole: bool,
}

impl HeldBefore {
    /// The keys `store` holds of `ranges` now.
    pub(super) fn note(store: &crate::store::Store, ranges: &[(u16, u16)]) -> Self {
        Self::note_at_most(store, ranges, HELD_BEFORE_MAX_KEYS, HELD_BEFORE_MAX_BYTES)
    }

    /// [`Self::note`], at most `max_keys` keys or `max_bytes` bytes of
    /// names by name.
    fn note_at_most(
        store: &crate::store::Store,
        ranges: &[(u16, u16)],
        max_keys: usize,
        max_bytes: usize,
    ) -> Self {
        let mut held = HeldBefore::default();
        let Some(db) = store.first() else {
            return held;
        };
        let mut bytes = 0usize;
        let mut slots = vec![false; super::CLUSTER_SLOTS];
        let holds = crate::store::shards_of_slots(db.len(), |slot| in_ranges(ranges, slot));
        for (shard, _) in db.iter().zip(holds).filter(|(_, holds)| *holds) {
            let shard = crate::read_lock!(shard);
            for key in shard.keys() {
                let slot = key_hash_slot(key);
                if !in_ranges(ranges, slot) {
                    continue;
                }
                slots[slot as usize] = true;
                if held.whole {
                    continue;
                }
                bytes += key.len();
                if held.keys.len() >= max_keys || bytes > max_bytes {
                    held.whole = true;
                    held.keys = Default::default();
                    continue;
                }
                held.keys.insert(crate::store::Key::new(key));
            }
        }
        held.slots = (0..super::CLUSTER_SLOTS as u16)
            .filter(|&slot| slots[slot as usize])
            .collect();
        held
    }

    pub(super) fn has_slot(&self, slot: u16) -> bool {
        self.slots.binary_search(&slot).is_ok()
    }
}

/// This node's migration tasks, running and recently finished.
#[derive(Default)]
pub struct Registry {
    tasks: Mutex<Vec<Task>>,
    /// The handovers away from this node under way, as listed in
    /// `<cluster-config-file>.handovers` (#743).
    handovers: Mutex<Vec<PendingHandover>>,
    /// How many [`TakeoversHeld`] there are: no takeover begins meanwhile.
    /// Changed holding `tasks`, as `begin_takeover` reads it.
    takeovers_held: std::sync::atomic::AtomicUsize,
}

/// See [`Registry::hold_takeovers`].
pub(crate) struct TakeoversHeld<'a>(&'a Registry);

impl Drop for TakeoversHeld<'_> {
    fn drop(&mut self) {
        let _tasks = self.0.tasks.lock();
        self.0.takeovers_held.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Registry {
    /// The task with this id. An id is used again when a destination retries
    /// an import; the latest attempt is the one that counts.
    pub fn get(&self, id: &str) -> Option<Task> {
        self.tasks.lock().iter().rev().find(|t| t.id == id).cloned()
    }

    pub fn all(&self) -> Vec<Task> {
        self.tasks.lock().clone()
    }

    fn update(&self, id: &str, f: impl FnOnce(&mut Task)) {
        if let Some(task) = self.tasks.lock().iter_mut().rev().find(|t| t.id == id) {
            f(task);
        }
    }

    /// Add `task` unless a running task already covers one of its slots.
    #[cfg(test)]
    fn add(&self, task: Task) -> Result<(), String> {
        self.add_unless(task, || Ok(()))
    }

    /// [`Self::add`], unless `refused` says why not, asked with the tasks
    /// locked: no `CLUSTER SETSLOT` changes a slot's state in between
    /// ([`super::ClusterState::setslot_unless_migrating`], #755).
    fn add_unless(
        &self,
        task: Task,
        refused: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut tasks = self.tasks.lock();
        let clash = tasks
            .iter()
            .any(|t| t.state == TaskState::InProgress && ranges_overlap(&t.ranges, &task.ranges));
        if clash {
            return Err("a migration of some of these slots is already in progress".into());
        }
        refused()?;
        // A retry of a task that failed here replaces its record. Both used to
        // be kept, and the first was the one found: the retry ran as the old
        // task and its end was recorded on that, so the new record stayed
        // `in_progress` for ever (and `redis-cli --cluster reshard` waited on
        // it until it timed out).
        tasks.retain(|t| t.id != task.id);
        // Forget the oldest finished tasks beyond the number worth keeping.
        let finished = tasks
            .iter()
            .filter(|t| t.state != TaskState::InProgress)
            .count();
        if finished >= FINISHED_TASKS_KEPT
            && let Some(oldest) = tasks.iter().position(|t| t.state != TaskState::InProgress)
        {
            tasks.remove(oldest);
        }
        tasks.push(task);
        Ok(())
    }

    fn finish(&self, id: &str, state: TaskState, error: Option<String>) {
        let mut released = Held::Released;
        self.update(id, |task| {
            if task.state == TaskState::InProgress {
                task.state = state;
                task.end_time_ms = now_ms();
                task.ended_at = Some(Instant::now());
                // Up to a million names, not to be kept with the task (one
                // of the last 64): let go of, out of the lock.
                std::mem::swap(&mut *task.held_before.lock(), &mut released);
                if let Some(error) = error {
                    task.last_error = error;
                }
            }
        });
        drop(released);
    }

    /// The destination's side of `TAKEOVER`, from client `client_id`: begin
    /// taking the slots over, if the import's current attempt is still on.
    /// Once begun, [`Self::fence`] answers that the slots are taken, or are
    /// being taken; before, a fence makes this refuse.
    fn begin_takeover(&self, id: &str, client_id: u64) -> Result<Task, String> {
        let mut tasks = self.tasks.lock();
        let task = tasks
            .iter_mut()
            .rev()
            .find(|t| t.id == id && t.operation == Operation::Import)
            .filter(|t| t.state == TaskState::InProgress && !t.cancel.load(Ordering::Relaxed))
            .ok_or_else(|| "no such import in progress".to_string())?;
        if task.attempt_failed.load(Ordering::SeqCst) {
            return Err("the source has given this attempt up".into());
        }
        if client_id <= task.attempt_floor.load(Ordering::SeqCst) {
            return Err("this takeover belongs to an earlier attempt".into());
        }
        if task.taking_over {
            return Err("a takeover of this attempt is under way".into());
        }
        if self.takeovers_held.load(Ordering::SeqCst) > 0 {
            return Err("this node is being reset".into());
        }
        task.taking_over = true;
        task.last_activity_ms.store(now_ms(), Ordering::Relaxed);
        Ok(task.clone())
    }

    /// A takeover begun with [`Self::begin_takeover`] did not happen.
    fn takeover_undone(&self, id: &str) {
        self.update(id, |t| t.taking_over = false);
    }

    /// The last look before a takeover takes the slots, with the tasks
    /// locked: its import is still in progress, its takeover still on, not
    /// canceled, its attempt not given up, and this node not shutting down.
    /// From here the outcome stands: a cancel that comes now is not acted on
    /// while the takeover runs ([`Self::taking_over`]), a fence answers that
    /// the slots are being taken, and the takeover ends with the import
    /// completed.
    ///
    /// Refused with why, and whether because the import was canceled (no
    /// refusal of the takeover as such: see `takeover_refusals`).
    fn may_take_now(&self, id: &str) -> Result<(), (String, bool)> {
        let tasks = self.tasks.lock();
        let Some(t) = tasks
            .iter()
            .rev()
            .find(|t| t.id == id && t.operation == Operation::Import)
        else {
            return Err(("no such import in progress".into(), false));
        };
        if t.state != TaskState::InProgress {
            return Err(("the import has ended".into(), false));
        }
        if !t.taking_over {
            return Err(("the takeover was given up".into(), false));
        }
        if t.cancel.load(Ordering::SeqCst) {
            return Err(("the import was canceled meanwhile".into(), true));
        }
        if t.attempt_failed.load(Ordering::SeqCst) {
            return Err(("the source has given this attempt up".into(), false));
        }
        if crate::shutdown::in_progress() {
            return Err(("this node is shutting down".into(), false));
        }
        Ok(())
    }

    /// What an import's thread is to do about its current attempt, looked at
    /// once with the tasks locked: nothing while a takeover is under way (it
    /// decides); stop on a cancel, or on an attempt given up; and give the
    /// attempt up itself, there and then, if the source has been silent for
    /// longer than `silence` (a `TAKEOVER` of it is refused from then on).
    fn attempt_check(&self, id: &str, silence: Duration) -> AttemptCheck {
        let mut tasks = self.tasks.lock();
        let Some(t) = tasks
            .iter_mut()
            .rev()
            .find(|t| t.id == id && t.operation == Operation::Import)
        else {
            return AttemptCheck::Ended;
        };
        if t.state != TaskState::InProgress {
            return AttemptCheck::Ended;
        }
        if t.taking_over {
            return AttemptCheck::TakingOver;
        }
        if t.cancel.load(Ordering::SeqCst) {
            return AttemptCheck::Canceled;
        }
        if t.attempt_failed.load(Ordering::SeqCst) {
            return AttemptCheck::GivenUp(t.last_error.clone());
        }
        let silent_for = now_ms().saturating_sub(t.last_activity_ms.load(Ordering::Relaxed));
        if silent_for > silence.as_millis() as u64 {
            t.attempt_failed.store(true, Ordering::SeqCst);
            t.last_error = "the source went silent".to_string();
            return AttemptCheck::GivenUp(t.last_error.clone());
        }
        AttemptCheck::Go
    }

    /// Give the import's current attempt up before what it brought is
    /// deleted, with the tasks locked, unless a takeover of it is under way:
    /// whether it was. A `TAKEOVER` of it is refused from then on.
    fn give_up_attempt(&self, id: &str) -> bool {
        let tasks = self.tasks.lock();
        let Some(t) = tasks
            .iter()
            .rev()
            .find(|t| t.id == id && t.operation == Operation::Import)
        else {
            return true;
        };
        if t.taking_over {
            return false;
        }
        t.attempt_failed.store(true, Ordering::SeqCst);
        true
    }

    /// For `CLUSTER RESET`: no takeover begins until the guard is dropped.
    /// `None` if one is under way (the reset is refused then: it would drop
    /// the slots and the cluster config the takeover is saving).
    pub(crate) fn hold_takeovers(&self) -> Option<TakeoversHeld<'_>> {
        let tasks = self.tasks.lock();
        if tasks
            .iter()
            .any(|t| t.state == TaskState::InProgress && t.taking_over)
        {
            return None;
        }
        self.takeovers_held.fetch_add(1, Ordering::SeqCst);
        drop(tasks);
        Some(TakeoversHeld(self))
    }

    /// The destination's side of `CLUSTER SYNCSLOTS FAIL`: the source has
    /// given the current attempt up, and asks whether the slots were taken
    /// over all the same (#278). `owned` says whether this node owns any of
    /// them. `Ok` is a promise: they were not, and this attempt will not
    /// take them (a later `TAKEOVER` of it is refused). Otherwise the error
    /// says that they have been taken ([`FENCE_TAKEN`]) or are being taken
    /// ([`FENCE_BUSY`]: ask again).
    fn fence(&self, id: &str, error: &str, owned: impl FnOnce() -> bool) -> Result<(), String> {
        let mut tasks = self.tasks.lock();
        let task = tasks
            .iter_mut()
            .rev()
            .find(|t| t.id == id && t.operation == Operation::Import);
        match task {
            Some(t) if t.state == TaskState::Completed => Err(FENCE_TAKEN.into()),
            Some(t) if t.taking_over => Err(FENCE_BUSY.into()),
            // Read with the tasks locked, so that a takeover cannot begin
            // or be undone in between.
            _ if owned() => Err(FENCE_TAKEN.into()),
            Some(t) => {
                t.last_error = error.to_string();
                t.attempt_failed.store(true, Ordering::SeqCst);
                Ok(())
            }
            // Unknown here (this node restarted since, or never had it): no
            // takeover can begin without the task.
            None => Ok(()),
        }
    }

    /// A failover is about to hand the slots of `source` (with `None`, of
    /// this node) to a replica of it (#516): the imports from it give their
    /// current attempt up, as when the source gives one up ([`Self::fence`]),
    /// and its `TAKEOVER` is refused. They retry, from the slots' owner then.
    /// Refused itself, with why, if one of them is taking the slots over
    /// now, or, from `source`, took them over in the last
    /// [`super::HANDOVER_FAILOVER_GRACE`]: the replica would claim slots
    /// that are this node's.
    pub(crate) fn fence_imports(&self, source: Option<NodeId>, why: &str) -> Result<(), String> {
        let mut tasks = self.tasks.lock();
        let from = |t: &Task| {
            t.operation == Operation::Import && source.is_none_or(|source| t.source == source)
        };
        if let Some(t) = tasks
            .iter()
            .find(|t| from(t) && t.state == TaskState::InProgress && t.taking_over)
        {
            return Err(format!(
                "this node is taking slots {} over in an atomic slot migration",
                ranges_text(&t.ranges)
            ));
        }
        if source.is_some()
            && let Some((t, ago)) = tasks.iter().find_map(|t| {
                let ago = t.ended_at?.elapsed();
                (from(t) && t.state == TaskState::Completed && ago < super::HANDOVER_FAILOVER_GRACE)
                    .then_some((t, ago))
            })
        {
            return Err(format!(
                "this node took slots {} over from that master {} ms ago",
                ranges_text(&t.ranges),
                ago.as_millis()
            ));
        }
        for t in tasks
            .iter_mut()
            .filter(|t| from(t) && t.state == TaskState::InProgress)
        {
            if !t.attempt_failed.swap(true, Ordering::SeqCst) {
                t.last_error = why.to_string();
            }
        }
        Ok(())
    }

    /// `f` of the slot ranges of the atomic imports in progress here, but
    /// for the one with the id `except`, with the tasks locked: none begins
    /// or ends meanwhile.
    fn with_imports<R>(&self, except: Option<&str>, f: impl FnOnce(&[&Ranges]) -> R) -> R {
        let tasks = self.tasks.lock();
        let importing: Vec<&Ranges> = tasks
            .iter()
            .filter(|t| {
                t.operation == Operation::Import
                    && t.state == TaskState::InProgress
                    && except != Some(t.id.as_str())
            })
            .map(|t| &t.ranges)
            .collect();
        f(&importing)
    }

    /// `f` of every task, running and recently finished, with the tasks
    /// locked: none begins or ends meanwhile. The tasks come first in the
    /// order of `ClusterState`'s locks.
    pub(crate) fn with_tasks<R>(&self, f: impl FnOnce(&[Task]) -> R) -> R {
        f(&self.tasks.lock())
    }

    /// Why `CLUSTER SETSLOT` may not change `slot` now, if it may not
    /// (#755): an atomic slot migration of it, to or from this node, is
    /// running (canceled, too, until it has cleaned up). An import counts
    /// every key of its slots that it did not find here as one it brought,
    /// and deletes them if it does not complete: keys moved in meanwhile by
    /// `MIGRATE`, or written by `ASKING` clients, would go with them, and
    /// may be the only copy. As Redis refuses it, every form of `SETSLOT`.
    /// Only while the task runs, as in Redis: one that has ended holds
    /// nothing up, so `redis-cli --cluster reshard` can move a slot on as
    /// soon as an atomic migration has brought it.
    pub(crate) fn setslot_refusal(tasks: &[Task], slot: u16) -> Option<String> {
        tasks
            .iter()
            .any(|t| in_ranges(&t.ranges, slot) && t.state == TaskState::InProgress)
            .then(|| {
                format!(
                    "Slot {slot} is currently in an active atomic slot migration. CLUSTER \
                     SETSLOT cannot be used at this time. To perform a legacy slot migration \
                     instead, first cancel the ongoing task with CLUSTER MIGRATION CANCEL"
                )
            })
    }

    /// Ask running tasks to stop: the one with this id, or all of them.
    /// Returns how many were asked.
    pub fn cancel(&self, id: Option<&str>) -> usize {
        let tasks = self.tasks.lock();
        let mut n = 0;
        for task in tasks.iter() {
            if task.state == TaskState::InProgress && id.is_none_or(|id| task.id == id) {
                task.cancel.store(true, Ordering::Relaxed);
                n += 1;
            }
        }
        n
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Parse `start end [start end ...]`.
pub fn parse_ranges(args: &[&[u8]]) -> Result<Ranges, String> {
    if args.is_empty() || !args.len().is_multiple_of(2) {
        return Err("slot ranges are given as pairs: start-slot end-slot".into());
    }
    let slot = |arg: &[u8]| -> Result<u16, String> {
        std::str::from_utf8(arg)
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|s| (*s as usize) < super::CLUSTER_SLOTS)
            .ok_or_else(|| INVALID_SLOT.to_string())
    };
    let mut ranges: Ranges = Vec::with_capacity(args.len() / 2);
    for pair in args.chunks(2) {
        let (start, end) = (slot(pair[0])?, slot(pair[1])?);
        if start > end {
            return Err(format!("start slot {start} is greater than end slot {end}"));
        }
        if ranges_overlap(&ranges, &[(start, end)]) {
            return Err("slot ranges overlap".into());
        }
        ranges.push((start, end));
    }
    Ok(ranges)
}

pub fn in_ranges(ranges: &[(u16, u16)], slot: u16) -> bool {
    ranges
        .iter()
        .any(|(start, end)| (*start..=*end).contains(&slot))
}

fn ranges_overlap(a: &[(u16, u16)], b: &[(u16, u16)]) -> bool {
    a.iter()
        .any(|(a0, a1)| b.iter().any(|(b0, b1)| a0 <= b1 && b0 <= a1))
}

pub(super) fn slots_of(ranges: &[(u16, u16)]) -> impl Iterator<Item = u16> + '_ {
    ranges.iter().flat_map(|(start, end)| *start..=*end)
}

/// `slots`, in order and once each, as ranges.
pub(super) fn slot_runs(slots: impl IntoIterator<Item = u16>) -> Ranges {
    let mut runs: Ranges = Vec::new();
    for slot in slots {
        match runs.last_mut() {
            Some((_, end)) if slot == *end + 1 => *end = slot,
            _ => runs.push((slot, slot)),
        }
    }
    runs
}

/// `0-1000 2000-3000`
pub fn ranges_text(ranges: &[(u16, u16)]) -> String {
    ranges
        .iter()
        .map(|(start, end)| format!("{start}-{end}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a migration thread needs from the server.
#[derive(Clone)]
pub struct Env {
    pub store: crate::store::Store,
    pub index_store: crate::vector::IndexStore,
    pub repl_state: Arc<ReplState>,
    pub hub_tx: HubTx,
    pub cluster: Arc<ClusterState>,
    pub config: Arc<crate::config::Config>,
}

impl Env {
    pub fn from_ctx(ctx: &crate::commands::ctx::Ctx<'_>) -> Self {
        Self {
            store: Arc::clone(ctx.store),
            index_store: Arc::clone(ctx.index_store),
            repl_state: Arc::clone(ctx.repl_state),
            hub_tx: ctx.hub_tx.clone(),
            cluster: Arc::clone(ctx.cluster),
            config: Arc::clone(ctx.config),
        }
    }

    fn registry(&self) -> &Registry {
        &self.cluster.slot_migrations
    }

    fn address_of(&self, node: &NodeId) -> Option<(String, u16)> {
        self.cluster
            .nodes
            .read()
            .get(node)
            .filter(|n| !n.ip.is_empty() && n.client_port != 0)
            .map(|n| (n.ip.clone(), n.client_port))
    }
}

/// Give the destination the definitions of this node's indexes before its
/// keys, so that they are indexed as they arrive: a master added to the
/// cluster after an index was created has none. Sent as the commands
/// themselves, so that the destination's replicas and log have them; under
/// the name of forwarded definitions, so that the destination does not send
/// them on (see `cluster::ddl`). One it has already is left as it is.
fn give_definitions(env: &Env, peer: &mut Peer) {
    let definitions: Vec<Vec<Vec<u8>>> = env
        .index_store
        .read()
        .values()
        .filter(|def| def.db_index == 0 && !crate::vector::is_alias(&def.name, def))
        .map(|def| def.create_args())
        .collect();
    if definitions.is_empty() {
        return;
    }
    let _ = peer.call(&command(&[
        b"CLIENT",
        b"SETNAME",
        crate::cluster::ddl::FORWARDED.as_bytes(),
    ]));
    for create in definitions {
        let parts: Vec<&[u8]> = create.iter().map(Vec::as_slice).collect();
        match peer.call(&command(&parts)) {
            Err(e) if !e.contains("already exists") => {
                log_warn!("Cluster: could not give the destination an index definition: {e}")
            }
            _ => {}
        }
    }
}

// ── A connection to the other node ───────────────────────────────────────────

struct Peer {
    /// Read and written through: a TLS stream with `tls-cluster`.
    reader: BufReader<Box<dyn crate::node_tls::ReadWrite>>,
    /// The socket under it, for its timeouts.
    sock: TcpStream,
}

fn command(parts: &[&[u8]]) -> Vec<u8> {
    let owned: Vec<Vec<u8>> = parts.iter().map(|p| p.to_vec()).collect();
    crate::resp::write::encode_resp_command(&owned)
}

impl Peer {
    fn connect(env: &Env, node: &NodeId) -> Result<Self, String> {
        Self::connect_to(&env.cluster, &env.repl_state, node)
    }

    /// [`Self::connect`], from the parts of the server it needs: also for a
    /// source settling a handover after a restart, which has no `Env`.
    fn connect_to(
        cluster: &ClusterState,
        repl_state: &ReplState,
        node: &NodeId,
    ) -> Result<Self, String> {
        let (host, port) = cluster
            .nodes
            .read()
            .get(node)
            .filter(|n| !n.ip.is_empty() && n.client_port != 0)
            .map(|n| (n.ip.clone(), n.client_port))
            .ok_or_else(|| "the other node's address is not known".to_string())?;
        let addr = (host.as_str(), port)
            .to_socket_addrs()
            .ok()
            .and_then(|mut it| it.next())
            .ok_or_else(|| format!("could not resolve {host}:{port}"))?;
        let (stream, sock) = crate::node_tls::connect_node(&host, &addr, Duration::from_secs(5))
            .map_err(|e| format!("could not connect to {host}:{port}: {e}"))?;
        let _ = sock.set_read_timeout(Some(IO_TIMEOUT));
        let _ = sock.set_write_timeout(Some(IO_TIMEOUT));
        let mut peer = Peer {
            reader: BufReader::new(stream),
            sock,
        };

        let (user, password) = repl_state.master_credentials();
        if !password.is_empty() {
            let auth = if user.is_empty() {
                // As the default user, by name: `AUTH <password>` is refused by a
                // node that has no password (#135), and with the name it logs in as
                // before.
                command(&[b"AUTH", b"default", password.as_bytes()])
            } else {
                command(&[b"AUTH", user.as_bytes(), password.as_bytes()])
            };
            peer.call(&auth)
                .map_err(|e| format!("authentication with {host}:{port} failed: {e}"))?;
        }
        Ok(peer)
    }

    /// Send already-encoded commands and read one status reply for each.
    fn send(&mut self, encoded: &[u8], replies: usize) -> Result<(), String> {
        let stream = self.reader.get_mut();
        stream
            .write_all(encoded)
            .and_then(|()| stream.flush())
            .map_err(|e| format!("write to the other node failed: {e}"))?;
        for _ in 0..replies {
            self.read_status()?;
        }
        Ok(())
    }

    fn call(&mut self, encoded: &[u8]) -> Result<(), String> {
        self.send(encoded, 1)
    }

    /// Every reply in this protocol is a status or an error.
    fn read_status(&mut self) -> Result<(), String> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => Err("the other node closed the connection".into()),
            Ok(_) => {
                let line = line.trim_end();
                match line.strip_prefix('+') {
                    Some(_) => Ok(()),
                    None => Err(line.trim_start_matches('-').to_string()),
                }
            }
            Err(e) => Err(format!("read from the other node failed: {e}")),
        }
    }

    /// Send one already-encoded command and return its status reply's text.
    fn ask(&mut self, encoded: &[u8]) -> Result<String, AskFailed> {
        let stream = self.reader.get_mut();
        if let Err(e) = stream.write_all(encoded).and_then(|()| stream.flush()) {
            return Err(AskFailed::NoReply(format!(
                "write to the other node failed: {e}"
            )));
        }
        let mut line = Vec::new();
        match self.reader.read_until(b'\n', &mut line) {
            Ok(0) => Err(AskFailed::NoReply(
                "the other node closed the connection".into(),
            )),
            Err(e) if line.is_empty() => Err(AskFailed::NoReply(format!(
                "read from the other node failed: {e}"
            ))),
            Err(e) => Err(AskFailed::Bad(format!(
                "read from the other node failed part way through its reply: {e}"
            ))),
            Ok(_) => {
                let Some(line) = line.strip_suffix(b"\r\n") else {
                    return Err(AskFailed::Bad(
                        "the other node closed the connection part way through its reply".into(),
                    ));
                };
                let Ok(line) = std::str::from_utf8(line) else {
                    return Err(AskFailed::Bad("the other node's reply is not text".into()));
                };
                match line.as_bytes().first() {
                    Some(b'+') => Ok(line[1..].to_string()),
                    Some(b'-') => Err(AskFailed::Refused(line[1..].to_string())),
                    _ => Err(AskFailed::Bad(format!(
                        "the other node gave a reply of an unexpected kind: {line}"
                    ))),
                }
            }
        }
    }
}

/// Why [`Peer::ask`] got no answer.
#[derive(Debug)]
enum AskFailed {
    /// Nothing of a reply came: the connection may have been closed before
    /// the command reached the other node.
    NoReply(String),
    /// Part of a reply, or one that is not a status: the connection is no
    /// longer in step.
    Bad(String),
    /// An error reply, whole: the connection is fine.
    Refused(String),
}

/// Node-to-node connections (the ones an atomic slot migration makes:
/// `tls-cluster`, and the replication credentials), one per node, kept from
/// one question to the next, for `CLUSTER SYNCSLOTS ORPHANCHECK` and
/// `ORPHANKEYS` (#517). A `CLUSTER DROPORPHANS` asks once per batch of 128
/// keys: a connection each time would use up the ports of this node on a
/// large one.
#[derive(Default)]
pub(crate) struct NodeAsker {
    peers: Vec<(NodeId, Peer)>,
}

impl NodeAsker {
    /// Send `parts` to `node`, and return its status reply's text. A kept
    /// connection that gives no reply at all (closed meanwhile) is replaced
    /// once, and the command sent again: only for questions, which change
    /// nothing. A connection that gives part of a reply, or one this node
    /// cannot read, is dropped.
    pub(crate) fn ask(
        &mut self,
        env: &Env,
        node: &NodeId,
        parts: &[&[u8]],
    ) -> Result<String, String> {
        let encoded = command(parts);
        let kept = self
            .peers
            .iter()
            .position(|(id, _)| id == node)
            .map(|i| self.peers.swap_remove(i).1);
        let reused = kept.is_some();
        let mut peer = match kept {
            Some(peer) => peer,
            None => Peer::connect(env, node)?,
        };
        let mut outcome = peer.ask(&encoded);
        if reused && matches!(outcome, Err(AskFailed::NoReply(_))) {
            peer = Peer::connect(env, node)?;
            outcome = peer.ask(&encoded);
        }
        match outcome {
            Ok(text) => {
                self.peers.push((*node, peer));
                Ok(text)
            }
            Err(AskFailed::Refused(e)) => {
                self.peers.push((*node, peer));
                Err(e)
            }
            Err(AskFailed::NoReply(e) | AskFailed::Bad(e)) => Err(e),
        }
    }

    /// How many connections it keeps.
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.peers.len()
    }
}

// ── Key helpers ──────────────────────────────────────────────────────────────

/// This node's dataset as its own, a master's, when it set out to delete
/// the keys of slots it does not serve. They are its to delete only while
/// it still is (#348). A node that has become a replica since has its
/// master's dataset, or is about to be given it, and those keys in it are
/// the master's. An atomic slot migration that drained the source, whose
/// destination's claim came before its answer to the `TAKEOVER`, had the
/// source follow the destination, load its dataset, and then delete from it
/// the keys it had just handed over. Promoted later, it had lost them.
///
/// Kept as the replication generation: a node that has been a replica
/// since, even one promoted again, is not the master that decided.
#[derive(Clone, Copy)]
pub(crate) struct OwnDataset(u64);

impl OwnDataset {
    /// The dataset now, if it is this node's own; `None` on a replica.
    pub(crate) fn now(repl_state: &ReplState) -> Option<Self> {
        let generation = repl_state.generation();
        (!repl_state.is_slave()).then_some(OwnDataset(generation))
    }

    /// Whether it still is. Exact in the write gate: a master becomes a
    /// replica with the gate cut (`ReplState::become_slave`), once it has
    /// taken a new generation (`begin_replication_epoch`), and a full sync
    /// puts the master's dataset in place with the gate cut too.
    fn still(self, repl_state: &ReplState) -> bool {
        !repl_state.is_slave() && repl_state.generation() == self.0
    }
}

/// What [`delete_keys`] did.
struct Deleted {
    removed: usize,
    /// It stopped: the dataset was no longer this node's own.
    stopped: bool,
    /// Slots whose keys it stopped deleting, because they came back to
    /// this node meanwhile (see [`SlotDeletions`]).
    came_back: usize,
    /// Keys a [`Confirm`] did not let it delete, and left.
    kept: usize,
    /// Why a [`Confirm`] stopped it, if one did: the keys not reached yet
    /// are left.
    halted: Option<String>,
}

/// Asked of each batch of keys before it is deleted, with no lock held:
/// which of them may be deleted. `Err` stops the deletion there, with why.
pub(crate) type Confirm<'a> = &'a mut dyn FnMut(&[crate::store::Key]) -> Result<Vec<bool>, String>;

/// How many keys a batch of a deletion holds at most, and how many bytes
/// of key names (a batch is also what a [`Confirm`] asks about).
const BATCH_KEYS: usize = 128;
const BATCH_KEY_BYTES: usize = 1 << 20;

/// `keys` in batches of [`BATCH_KEYS`] keys or [`BATCH_KEY_BYTES`] bytes of
/// names, whichever comes first; never an empty one.
fn batches(keys: &[crate::store::Key]) -> Vec<&[crate::store::Key]> {
    let mut out = Vec::new();
    let (mut start, mut bytes) = (0, 0);
    for (i, key) in keys.iter().enumerate() {
        let len = key.as_bytes().len();
        if i > start && (i - start == BATCH_KEYS || bytes + len > BATCH_KEY_BYTES) {
            out.push(&keys[start..i]);
            (start, bytes) = (i, 0);
        }
        bytes += len;
    }
    if start < keys.len() {
        out.push(&keys[start..]);
    }
    out
}

// ── Deleting the keys of slots that left ─────────────────────────────────────

/// The deletions of the keys of slots that have left this node, and the
/// slots that come to it, to tell which keys a deletion may still delete
/// (#353).
///
/// Such a deletion runs on its own, in batches, for as long as the keys
/// take, and a slot can come back to this node before it ends: imported
/// again (`CLUSTER SETSLOT IMPORTING` and `MIGRATE`, or `CLUSTER MIGRATION
/// IMPORT`), assigned again (`SETSLOT NODE`, `ADDSLOTS`), or taken over in a
/// failover. Keys written to it here from then on are acknowledged writes,
/// and the deletion used to delete them with the others.
///
/// So whatever gives this node a slot counts it as come ([`Self::came_here`]),
/// holding the lock of the slot table or of the migration states it
/// changes, before a write to the slot can be routed here. A deletion notes
/// each slot's count when it begins. In each batch it takes the lock of the
/// counts, deletes only the keys of slots whose count has not moved, and
/// lets the lock go once they are deleted. A slot cannot come here in
/// between: counting it waits for the batch, at most one batch of 128 keys.
/// So a write to a key of the batch was routed to a slot that had come
/// before the batch looked, which it sees, or comes after the batch has
/// deleted the key. That holds for every write, also those that lock no
/// key (`write_order`): the commands of a transaction, a script, a write of
/// keys of several shards. A slot that has come back is left from then on,
/// whatever becomes of it.
///
/// What gives this node a slot by a command, or imports one, deletes first,
/// itself, the keys the node still had of the slot, if a deletion of them
/// is under way ([`delete_before_coming`]), as Redis deletes a lost slot's
/// keys before it does anything else. Left to the deletion, which leaves
/// the slot once it has come, the keys it had not reached would stay:
/// beside the keys an import brings, and keys the slot's owner had deleted
/// meanwhile would be back. Not those of a `CLUSTER DROPORPHANS`, which
/// deletes only the keys their owner says it has, and keeps the others:
/// they may be the only copy (#517). That one leaves the slot once it has
/// come, as any deletion does, and its keys stay.
#[derive(Default)]
pub struct SlotDeletions {
    /// Held by a deletion's batch from its look to its last delete, which
    /// lock shards, the index store, each index's own locks (postings, an
    /// HNSW graph's `key_to_id` and `nodes`, flat vectors) and the write
    /// stream's queue meanwhile. Whatever gives this node a slot takes it
    /// holding `slots` or `migrations`. So nothing that holds one of those
    /// may take this, nor any lock of `ClusterState` (see there): it would
    /// wait for the batch, which waits for it.
    counts: Mutex<DeletionCounts>,
}

#[derive(Default)]
struct DeletionCounts {
    /// Per slot, once anything has been counted: how many times it has come
    /// to this node.
    came: Vec<u32>,
    /// Per slot: how many deletions of its keys are under way.
    running: Vec<u32>,
    /// Per slot: how many of those are confirmed ones (`CLUSTER
    /// DROPORPHANS`), which delete only the keys the slot's owner says it
    /// has. What gives this node a slot leaves their keys: a key the owner
    /// does not have may be the only copy (#517).
    confirmed: Vec<u32>,
}

impl DeletionCounts {
    /// One entry per slot, from the first use on.
    fn sized(&mut self) -> &mut Self {
        if self.came.is_empty() {
            self.came = vec![0; super::CLUSTER_SLOTS];
            self.running = vec![0; super::CLUSTER_SLOTS];
            self.confirmed = vec![0; super::CLUSTER_SLOTS];
        }
        self
    }

    /// A run of slot `i`'s keys has ended, or left the slot.
    fn ended(&mut self, i: usize, confirmed: bool) {
        self.running[i] -= 1;
        if confirmed {
            self.confirmed[i] -= 1;
        }
    }
}

impl SlotDeletions {
    /// `slots` have come to this node: they are its own, or are being
    /// imported into it. Called by whatever gives them, holding the lock of
    /// what it changes, before a write to them can be routed here; for an
    /// atomic import, before it asks the source to start.
    pub fn came_here(&self, slots: impl IntoIterator<Item = u16>) {
        let mut counts = self.counts.lock();
        let counts = counts.sized();
        for slot in slots {
            let came = &mut counts.came[slot as usize];
            *came = came.wrapping_add(1);
        }
    }

    /// Per slot of `slots`, how many times it has come to this node (see
    /// [`Self::came_here`]). Taken holding no lock of `ClusterState` but
    /// `slots`, `migrations` and the followed imports (see there).
    pub(crate) fn came_counts(&self, slots: &[u16]) -> Vec<(u16, u32)> {
        let counts = self.counts.lock();
        slots
            .iter()
            .map(|&slot| (slot, counts.came.get(slot as usize).copied().unwrap_or(0)))
            .collect()
    }

    /// Whether the keys of one of `slots` are being deleted.
    pub fn running(&self, mut slots: impl Iterator<Item = u16>) -> bool {
        let counts = self.counts.lock();
        !counts.running.is_empty() && slots.any(|slot| counts.running[slot as usize] > 0)
    }

    /// Per slot, whether its keys are being deleted. Taken holding no other
    /// lock (see the field).
    pub(crate) fn running_slots(&self) -> Vec<bool> {
        let counts = self.counts.lock();
        if counts.running.is_empty() {
            return vec![false; super::CLUSTER_SLOTS];
        }
        counts.running.iter().map(|&n| n > 0).collect()
    }

    /// Those of `slots` whose keys are being deleted, by a deletion that
    /// deletes them all: not a confirmed one (`CLUSTER DROPORPHANS`), whose
    /// keys stay once their slot comes here (#517).
    fn deleting(&self, slots: impl Iterator<Item = u16>) -> Vec<u16> {
        let counts = self.counts.lock();
        if counts.running.is_empty() {
            return Vec::new();
        }
        slots
            .filter(|&slot| counts.running[slot as usize] > counts.confirmed[slot as usize])
            .collect()
    }
}

/// One deletion of the keys of some slots, since it began: see
/// [`SlotDeletions`].
struct DeleteRun {
    deletions: Arc<SlotDeletions>,
    /// Per slot whose keys it still deletes, how many times the slot had
    /// come to this node when it began; `None` for the other slots.
    seen: Vec<Option<u32>>,
    /// How many of its slots came back to this node while it ran.
    came_back: usize,
    /// A confirmed deletion (`CLUSTER DROPORPHANS`): see
    /// [`DeletionCounts::confirmed`].
    confirmed: bool,
}

impl DeleteRun {
    /// Begin deleting the keys of those of `slots` that are not this
    /// node's, nor being imported into it, now. `import` is the atomic
    /// import whose keys these are, when it is one that did not complete:
    /// the slots of the others in progress are left out.
    fn begin(
        cluster: &ClusterState,
        slots: impl IntoIterator<Item = u16>,
        import: Option<&str>,
    ) -> Self {
        Self::begin_as(cluster, slots, import, false)
    }

    /// [`Self::begin`]; `confirmed` for a deletion of only the keys their
    /// owner says it has, which [`delete_before_coming`] leaves alone.
    fn begin_as(
        cluster: &ClusterState,
        slots: impl IntoIterator<Item = u16>,
        import: Option<&str>,
        confirmed: bool,
    ) -> Self {
        let me = cluster.myself();
        let deletions = Arc::clone(&cluster.slot_deletions);
        let mut seen = vec![None; super::CLUSTER_SLOTS];
        // The import tasks, the slot table, the migration states, the
        // counts: in this order (see `ClusterState`). What gives this node a
        // slot changes one of them first, and counts it under that lock.
        cluster.slot_migrations.with_imports(import, |importing| {
            let owners = cluster.slots.read();
            let migrations = cluster.migrations.read();
            let mut counts = deletions.counts.lock();
            let counts = counts.sized();
            for slot in slots {
                let i = slot as usize;
                let here = owners[i] == Some(me)
                    || matches!(
                        migrations.get(&slot),
                        Some(MigrationState::Importing { .. })
                    )
                    || importing.iter().any(|ranges| in_ranges(ranges, slot));
                if here || seen[i].is_some() {
                    continue;
                }
                seen[i] = Some(counts.came[i]);
                counts.running[i] += 1;
                if confirmed {
                    counts.confirmed[i] += 1;
                }
            }
        });
        DeleteRun {
            deletions,
            seen,
            came_back: 0,
            confirmed,
        }
    }

    /// Leave the slots that have come to this node since it began, as
    /// [`Self::still_to_delete`] does for the keys of a batch. Holding no
    /// other lock (see [`SlotDeletions::counts`]).
    fn leave_come_back(&mut self) {
        let mut counts = self.deletions.counts.lock();
        let counts = counts.sized();
        for (i, seen) in self.seen.iter_mut().enumerate() {
            if seen.is_some_and(|at| counts.came[i] != at) {
                *seen = None;
                counts.ended(i, self.confirmed);
                self.came_back += 1;
            }
        }
    }

    /// Whether it deletes any keys at all.
    fn deletes_any(&self) -> bool {
        self.seen.iter().any(Option::is_some)
    }

    /// Whether it still deletes the keys of `slot`.
    fn deletes(&self, slot: u16) -> bool {
        self.seen[slot as usize].is_some()
    }

    /// Of `keys`, which to delete: those of slots that have not come to
    /// this node since it began. One look at the `counts`, which the caller
    /// holds until they are deleted.
    fn still_to_delete(
        &mut self,
        counts: &mut DeletionCounts,
        keys: &[crate::store::Key],
    ) -> Vec<bool> {
        let counts = counts.sized();
        let mut delete = Vec::with_capacity(keys.len());
        for key in keys {
            let i = key_hash_slot(key.as_bytes()) as usize;
            delete.push(match self.seen[i] {
                Some(at) if counts.came[i] == at => true,
                Some(_) => {
                    self.seen[i] = None;
                    counts.ended(i, self.confirmed);
                    self.came_back += 1;
                    false
                }
                None => false,
            });
        }
        delete
    }
}

impl Drop for DeleteRun {
    fn drop(&mut self) {
        let mut counts = self.deletions.counts.lock();
        let counts = counts.sized();
        for (i, seen) in self.seen.iter().enumerate() {
            if seen.is_some() {
                counts.ended(i, self.confirmed);
            }
        }
    }
}

/// Delete the keys of the slots of `run`, telling replicas and the AOF, for
/// as long as the dataset is this node's `own`, and of each slot for as
/// long as it has not come back to this node. `checked` is called once a
/// batch's keys are picked, before they are deleted, with the batch held
/// whole; `between` between two batches, out of the write gate. Tests hold
/// the deletion there.
#[allow(clippy::too_many_arguments)]
fn delete_keys(
    store: &crate::store::Store,
    repl_state: &Arc<ReplState>,
    hub_tx: &HubTx,
    run: &mut DeleteRun,
    own: OwnDataset,
    checked: impl FnMut(),
    between: impl FnMut(),
) -> Deleted {
    delete_keys_confirmed(store, repl_state, hub_tx, run, own, checked, between, None)
}

/// [`delete_keys`], each batch's keys first put to `confirm`, if given,
/// out of every lock: only those it confirms are deleted, the others are
/// left (and counted), and its `Err` stops the deletion there.
#[allow(clippy::too_many_arguments)]
fn delete_keys_confirmed(
    store: &crate::store::Store,
    repl_state: &Arc<ReplState>,
    hub_tx: &HubTx,
    run: &mut DeleteRun,
    own: OwnDataset,
    mut checked: impl FnMut(),
    mut between: impl FnMut(),
    mut confirm: Option<Confirm<'_>>,
) -> Deleted {
    let deletions = Arc::clone(&run.deletions);
    let mut removed = 0usize;
    let mut kept = 0usize;
    let Some(db) = store.first() else {
        return Deleted {
            removed,
            stopped: false,
            came_back: run.came_back,
            kept,
            halted: None,
        };
    };
    let holds = crate::store::shards_of_slots(db.len(), |slot| run.deletes(slot));
    for (shard, _) in db.iter().zip(holds).filter(|(_, holds)| *holds) {
        let keys: Vec<crate::store::Key> = crate::read_lock!(shard)
            .keys()
            .filter(|k| run.deletes(key_hash_slot(k)))
            .map(crate::store::Key::new)
            .collect();
        for chunk in batches(&keys) {
            if confirm.is_some() {
                // A slot that has come here is not asked about: its owner
                // is this node, or is handing it over.
                run.leave_come_back();
                if !chunk
                    .iter()
                    .any(|k| run.deletes(key_hash_slot(k.as_bytes())))
                {
                    continue;
                }
            }
            // Asked with nothing held: it may wait on the network.
            let confirmed = match confirm.as_mut().map(|confirm| confirm(chunk)) {
                None => None,
                Some(Ok(confirmed)) if confirmed.len() == chunk.len() => Some(confirmed),
                Some(Ok(_)) => Some(vec![false; chunk.len()]),
                Some(Err(why)) => {
                    return Deleted {
                        removed,
                        stopped: false,
                        came_back: run.came_back,
                        kept,
                        halted: Some(why),
                    };
                }
            };
            {
                // One whole write, as far as a full sync or a backup is
                // concerned.
                let _gate = crate::write_gate::enter();
                if !own.still(repl_state) {
                    return Deleted {
                        removed,
                        stopped: true,
                        came_back: run.came_back,
                        kept,
                        halted: None,
                    };
                }
                let _order = crate::write_order::lock_keys(0, chunk.iter().map(|k| k.as_bytes()));
                // Held until the batch's keys are deleted: a slot comes back
                // before the look, which sees it, or after the deletes, and
                // so does every write to it here (#353). See `SlotDeletions`.
                let mut counts = deletions.counts.lock();
                let delete = run.still_to_delete(&mut counts, chunk);
                checked();
                let mut del = vec![b"DEL".to_vec()];
                for (i, (key, _)) in chunk
                    .iter()
                    .zip(delete)
                    .enumerate()
                    .filter(|(_, (_, delete))| *delete)
                {
                    if confirmed.as_ref().is_some_and(|confirmed| !confirmed[i]) {
                        kept += 1;
                        continue;
                    }
                    // A document leaves its indexes with its key
                    // (`ShardMap::remove`).
                    if crate::commands::helpers::delete_key(store, 0, key) {
                        del.push(key.as_bytes().to_vec());
                        removed += 1;
                    }
                }
                if del.len() > 1 {
                    crate::replication::replicate_from_background(repl_state, hub_tx, 0, &del);
                }
            }
            between();
        }
    }
    Deleted {
        removed,
        stopped: false,
        came_back: run.came_back,
        kept,
        halted: None,
    }
}

/// [`delete_keys`]' `checked` and `between` outside tests: once, in the
/// first batch, the failpoint `name` (`aof::failpoint`), at which a test
/// holds the deletion part way: `slot-keys-checked`, with the batch's keys
/// picked and not yet deleted, or `slot-keys-deleting`, after the batch.
fn stall_once_for_test(name: &'static str) -> impl FnMut() {
    let mut first = true;
    move || {
        if std::mem::take(&mut first) {
            crate::aof::failpoint(name);
        }
    }
}

/// Before `slots` come to this node by `what` (`SETSLOT IMPORTING`,
/// `SETSLOT NODE`, `ADDSLOTS`, an atomic import): if a deletion of the keys
/// it had of some of them is under way, on its own, delete them here and
/// now, as Redis deletes a lost slot's keys before it does anything else
/// (#353). Left to that deletion, which leaves a slot once it has come, the
/// keys it had not reached would stay: beside the keys an import brings
/// (`MIGRATE` without `REPLACE` refuses them, `BUSYKEY`), and keys the
/// slot's owner had deleted meanwhile would be back. The keys of a `CLUSTER
/// DROPORPHANS` are left: it deletes only those their owner says it has,
/// and the others may be the only copy (#517). It leaves the slot once it
/// has come, and they stay.
///
/// One pass over the keyspace, as the deletion makes, without waiting for
/// the deletion's other slots. Not inside a transaction, which holds every
/// other command back: there the command is refused, `TRYAGAIN`, to be sent
/// again. Not on a replica, whose keys are its master's. `import` is the
/// atomic import that brings them, if one does: its slots are not left out
/// as being imported here.
pub fn delete_before_coming(
    env: &Env,
    slots: &[u16],
    what: &str,
    import: Option<&str>,
) -> Result<(), String> {
    let deleting = env.cluster.slot_deletions.deleting(slots.iter().copied());
    let Some(&first) = deleting.first() else {
        return Ok(());
    };
    let own = match OwnDataset::now(&env.repl_state) {
        Some(own) if env.cluster.my_master_id().is_none() => own,
        _ => return Ok(()),
    };
    let mut run = DeleteRun::begin(&env.cluster, deleting.iter().copied(), import);
    if !run.deletes_any() {
        return Ok(());
    }
    if crate::command_gate::alone_on_this_thread() || crate::write_gate::held_by_this_thread() {
        return Err(format!(
            "TRYAGAIN the keys this node had of slot {first} are still being deleted; \
             send {what} again outside a transaction, or once they are"
        ));
    }
    let deleted = off_the_runtime(|| {
        delete_keys(
            &env.store,
            &env.repl_state,
            &env.hub_tx,
            &mut run,
            own,
            || {},
            || {},
        )
    });
    log_info!(
        "Cluster: {what}: deleted the {} key(s) this node still had of {} slot(s), which \
         were being deleted, before it takes them",
        deleted.removed,
        deleting.len()
    );
    log_deletion(what, &deleted);
    Ok(())
}

/// Logged when [`delete_keys`] stopped part way, or left slots that came
/// back.
fn log_deletion(what: &str, deleted: &Deleted) {
    if deleted.stopped {
        log_info!(
            "Cluster: stopped deleting the keys of {what} after {}: this node has become \
             a replica since it began, or a master afresh, and the keys it has now are \
             not the ones it set out to delete",
            deleted.removed
        );
    }
    if deleted.came_back > 0 {
        log_info!(
            "Cluster: kept the keys of {} slot(s) of {what}: they came back to this node \
             while they were being deleted, and keys written to them here since are not \
             to be deleted",
            deleted.came_back
        );
    }
}

/// Delete the keys of slots another master has taken from this one.
///
/// A slot can leave without its keys: a `CLUSTER SETSLOT … NODE` given to the
/// other node only, or two masters that both served the slot across a
/// partition, of which this one lost. The keys can no longer be reached here —
/// every command for them is answered with -MOVED — but they would still take
/// memory, show up in `DBSIZE` and `KEYS`, be saved and replicated, and come
/// back as stale data if the slot ever returned. Redis deletes them too.
///
/// Runs on its own thread: the caller is handling a bus message. Only on a
/// master, and only for as long as it is one (see [`OwnDataset`]): on a
/// replica those keys are its master's.
pub(crate) fn drop_lost_slots(cluster: &ClusterState, slots: Vec<u16>) {
    let Some(hooks) = cluster.hooks.get() else {
        return;
    };
    let starter = &hooks.replica_starter;
    let _ = start_dropping(
        cluster,
        &starter.store,
        &starter.repl_state,
        &starter.hub_tx,
        slots,
    );
}

/// [`drop_lost_slots`], given the server's parts. The thread that deletes,
/// or `None` when there is nothing to delete: on a replica, or with every
/// slot back here already.
fn start_dropping(
    cluster: &ClusterState,
    store: &crate::store::Store,
    repl_state: &Arc<ReplState>,
    hub_tx: &HubTx,
    slots: Vec<u16>,
) -> Option<std::thread::JoinHandle<Deleted>> {
    let own = match OwnDataset::now(repl_state) {
        Some(own) if cluster.my_master_id().is_none() => own,
        _ => return None,
    };
    // Begun here, not on its thread: an import into one of the slots waits
    // for it from now on.
    let mut run = DeleteRun::begin(cluster, slots.iter().copied(), None);
    if !run.deletes_any() {
        return None;
    }
    let store = Arc::clone(store);
    let repl_state = Arc::clone(repl_state);
    let hub_tx = hub_tx.clone();
    let spawned = std::thread::Builder::new()
        .name("kividb-lost-slots".into())
        .spawn_released(move || {
            let deleted = delete_keys(
                &store,
                &repl_state,
                &hub_tx,
                &mut run,
                own,
                stall_once_for_test("slot-keys-checked"),
                stall_once_for_test("slot-keys-deleting"),
            );
            drop(run);
            log_deletion("slots owned by another node", &deleted);
            log_info!(
                "Cluster: done with the keys of {} slot(s) owned by another node: {} \
                 deleted",
                slots.len(),
                deleted.removed
            );
            deleted
        });
    match spawned {
        Ok(thread) => Some(thread),
        Err(e) => {
            log_error!(
                "Cluster: could not start the lost-slot cleanup thread: {e} — keys in slots now owned by another node stay here until the next restart"
            );
            None
        }
    }
}

/// What a `CLUSTER DROPORPHANS` deletion did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DroppedOrphans {
    pub deleted: usize,
    /// Keys their owner did not confirm it has, left here.
    pub kept: usize,
    /// Why it stopped part way, if it did: the keys not reached are left.
    pub halted: Option<String>,
}

/// `CLUSTER DROPORPHANS`: delete the keys this master holds of `slots`,
/// which another master owns (`super::orphans` has checked, and asked it),
/// as [`drop_lost_slots`] deletes those of a slot it lost: in batches,
/// through the write path (replicas and the AOF are told), for as long as
/// the dataset is this node's own, and of each slot for as long as it has
/// not come back to this node. Each batch only the keys `confirm` confirms:
/// those the owner has (#517). Run on the caller's thread, which is one of
/// its own: `confirm` waits on the network. Never begun by anything but
/// that command.
pub(crate) fn drop_orphans_confirmed(
    cluster: &ClusterState,
    store: &crate::store::Store,
    repl_state: &Arc<ReplState>,
    hub_tx: &HubTx,
    slots: &[u16],
    confirm: Confirm<'_>,
) -> Result<DroppedOrphans, String> {
    drop_confirmed_as(
        cluster,
        store,
        repl_state,
        hub_tx,
        slots,
        confirm,
        "CLUSTER DROPORPHANS",
        "orphan-keys-deleting",
    )
}

/// [`drop_orphans_confirmed`], for `what` (in the log), held after its
/// first batch at the failpoint `stall` in tests.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drop_confirmed_as(
    cluster: &ClusterState,
    store: &crate::store::Store,
    repl_state: &Arc<ReplState>,
    hub_tx: &HubTx,
    slots: &[u16],
    confirm: Confirm<'_>,
    what: &str,
    stall: &'static str,
) -> Result<DroppedOrphans, String> {
    let own = match OwnDataset::now(repl_state) {
        Some(own) if cluster.my_master_id().is_none() => own,
        _ => return Err(super::orphans::ON_A_REPLICA.into()),
    };
    // An import into one of the slots waits for it from now on, and a slot
    // that came here since the checks is left out.
    // Confirmed: what gives this node one of the slots meanwhile leaves its
    // keys, which the run then leaves too.
    let mut run = DeleteRun::begin_as(cluster, slots.iter().copied(), None, true);
    if !run.deletes_any() {
        return Ok(DroppedOrphans {
            halted: Some(CAME_BACK.to_string()),
            ..Default::default()
        });
    }
    let deleted = delete_keys_confirmed(
        store,
        repl_state,
        hub_tx,
        &mut run,
        own,
        || {},
        // Out of the write gate and every lock: a test holds the deletion
        // here, after its first batch.
        stall_once_for_test(stall),
        Some(confirm),
    );
    drop(run);
    log_deletion(what, &deleted);
    let halted = match (&deleted.halted, deleted.stopped) {
        (Some(why), _) => Some(why.clone()),
        (None, true) => Some(
            "this node became a replica, or a master afresh, while it ran: its keys are no \
             longer the ones it set out to delete"
                .to_string(),
        ),
        (None, false) if deleted.came_back > 0 => Some(CAME_BACK.to_string()),
        (None, false) => None,
    };
    Ok(DroppedOrphans {
        deleted: deleted.removed,
        kept: deleted.kept,
        halted,
    })
}

/// Why a `CLUSTER DROPORPHANS` left keys it had not reached of a slot that
/// came to this node while it ran.
const CAME_BACK: &str = "a slot came to this node while it ran (assigned, imported or taken \
                         over): none of its keys not deleted by then were deleted";

/// A key taken in a round of the capture ([`Capture`]), as it was at the
/// round's cut, with a copy of its value of its own: a list, hash or set
/// can be changed in place once writes go on, and the copy is as it was at
/// the cut. The value is laid out as its `RESTORE` afterwards, with writes
/// going on.
struct Captured {
    key: crate::store::Key,
    /// `None` for a key that is not there at the cut, or is past its time.
    value: Option<crate::types::KiviDBValue>,
    expires_at: u64,
    /// Kept out of eviction (`BLESS`) at the cut.
    blessed: bool,
    /// The destination may hold a copy of the key from before this round.
    sent_before: bool,
}

impl Captured {
    /// What makes the key on the destination as it was at the cut, added to
    /// `commands`: its `RESTORE`, and a `BLESS SET` if it is kept out of
    /// eviction; a `BLESS CLEAR` if it is not and the destination may hold
    /// it marked (`marked_there`: a `RESTORE ... REPLACE` keeps the mark of
    /// the key it replaces); a `DEL` for one that is not there, if the
    /// destination may hold a copy of it; nothing for a key the destination
    /// never had. `with_rules`: a time series whose compaction rules are
    /// sent too ([`compaction_rules`]).
    fn into_restore(
        self,
        commands: &mut Vec<Vec<Vec<u8>>>,
        marked_there: &mut HashSet<Box<[u8]>>,
        with_rules: bool,
    ) -> std::io::Result<()> {
        let key = self.key.as_bytes();
        let bless = |sub: &[u8]| {
            vec![
                b"BLESS".to_vec(),
                sub.to_vec(),
                key.to_vec(),
                b"NO-EVICT".to_vec(),
            ]
        };
        match &self.value {
            Some(value) => {
                commands.push(restore_command(key, value, self.expires_at, with_rules)?);
                if self.blessed {
                    commands.push(bless(b"SET"));
                    marked_there.insert(Box::from(key));
                } else if marked_there.remove(key) {
                    commands.push(bless(b"CLEAR"));
                }
            }
            None if self.sent_before => {
                commands.push(vec![b"DEL".to_vec(), key.to_vec()]);
                marked_there.remove(key);
            }
            None => {}
        }
        Ok(())
    }
}

fn restore_command(
    key: &[u8],
    value: &crate::types::KiviDBValue,
    expires_at: u64,
    with_rules: bool,
) -> std::io::Result<Vec<Vec<u8>>> {
    // The samples a series holds for its compactions alone go with them.
    let payload = if with_rules {
        crate::snapshot::dump_payload_to_move(value)?
    } else {
        crate::snapshot::dump_payload(value)?
    };
    let mut restore = vec![
        b"RESTORE".to_vec(),
        key.to_vec(),
        expires_at.to_string().into_bytes(),
        payload,
        b"REPLACE".to_vec(),
    ];
    if expires_at != 0 {
        restore.push(b"ABSTTL".to_vec());
    }
    Ok(restore)
}

/// The time series compaction rules among `keys`, as the `TS.CREATERULE`s
/// that make them again, to be sent after the keys' `RESTORE`s, which carry
/// no links (`snapshot::dump_payload`). A rule's two series are in one slot
/// and move together, in one round ([`Capture::take`]). Only a rule whose
/// destination moves and names its source back; any other is dead (#593).
fn compaction_rules(keys: &[Captured]) -> Vec<Vec<Vec<u8>>> {
    use crate::types::KiviDBValue;
    let sources: HashMap<&[u8], Option<String>> = keys
        .iter()
        .filter_map(|c| match &c.value {
            Some(KiviDBValue::TimeSeries(series)) => {
                Some((c.key.as_bytes(), series.read().source.clone()))
            }
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for c in keys {
        let Some(KiviDBValue::TimeSeries(series)) = &c.value else {
            continue;
        };
        let name = crate::key_bytes::text_of(c.key.as_bytes());
        for rule in &series.read().rules {
            let dest = crate::key_bytes::bytes_of(&rule.dest_key);
            if sources
                .get(&*dest)
                .is_some_and(|source| source.as_deref() == Some(&*name))
            {
                out.push(vec![
                    b"TS.CREATERULE".to_vec(),
                    c.key.as_bytes().to_vec(),
                    dest.into_owned(),
                    b"AGGREGATION".to_vec(),
                    rule.aggregation.name().as_bytes().to_vec(),
                    rule.bucket_duration.to_string().into_bytes(),
                    rule.align_timestamp.to_string().into_bytes(),
                ]);
            }
        }
    }
    out
}

/// Most keys one round of the capture takes ([`Capture::take`]).
const ROUND_KEYS: usize = 1024;
/// How long one round copies keys for, past its first key.
const ROUND_TIME: Duration = Duration::from_millis(4);
/// Rounds in a row in which the count of pending keys does not reach a new
/// low, after which the next round takes every key left
/// ([`Capture::must_finish`]). A capture under ordinary writes takes fewer
/// keys again than it takes, and reaches a new low every round; one whose
/// writes reach every key between two rounds copies the slots again each
/// round, and each such round costs as much copying as the last hold does.
const LEVEL_ROUNDS: u32 = 8;
/// Rounds after the last listed key is taken, after which the next round
/// takes every key left. Under ordinary writes the keys taken again go in
/// one or two rounds after the listed ones.
const LATE_ROUNDS: u32 = 64;

/// The capture of the migrating slots, a round at a time.
///
/// The first cut attaches the tap and lists the keys in the slots: only
/// their names are read while writes wait for it. Each round after it
/// closes the write gate again, takes what the tap holds, and copies the
/// values of the next few keys ([`ROUND_KEYS`], [`ROUND_TIME`]). With the
/// gate open again, the commands taken from the tap are sent on or left out
/// ([`Capture::route`]), then the round's keys as they were at its cut.
///
/// A key is pending until the destination has it as this node has it: a
/// key listed at the first cut until its round, or a key to be taken again.
/// A write of a pending key is left out: the copy its round takes has it.
/// Any other write is sent on, after the copies of its keys, so it finds
/// there what it found here. A write that names several keys, some of them
/// pending, would find something else there: it is left out, and the keys
/// it names that are not pending are taken again in a later round. So is a
/// `SORT` that reads keys it does not name while any key is pending. A time
/// series is taken in one round with the series its compaction rules link
/// it to, and the rules are sent after them.
///
/// Every round takes a listed key first, and listed keys and keys to be
/// taken again in turn after it, so the listed keys run out. Once the
/// count of pending keys stops going down ([`LEVEL_ROUNDS`]), or the keys
/// taken again outlast the listed ones by [`LATE_ROUNDS`], one last round
/// takes every key left in one hold, with the writes the tap holds routed
/// inside it: what they set to be taken again goes in that round too.
struct Capture {
    ranges: Ranges,
    /// The keys in the slots at the first cut, in the order they are taken.
    listed: Vec<Box<[u8]>>,
    next: usize,
    /// Of `listed`, the keys not taken yet: the destination has none of them.
    fresh: HashSet<Box<[u8]>>,
    /// Keys to be taken again, in order; `again_set`, those still to be.
    again: VecDeque<Box<[u8]>>,
    again_set: HashSet<Box<[u8]>>,
    /// How many times a key was set to be taken again.
    retaken: u64,
    /// The fewest keys pending after a round, and the rounds since then.
    fewest: usize,
    since_fewer: u32,
    /// Rounds since the last listed key was taken.
    late_rounds: u32,
    /// The keys the last round took when it took every key left.
    at_once: Option<usize>,
    /// Keys the destination may hold kept out of eviction (`BLESS`): sent
    /// with a `BLESS SET`, or a `BLESS SET` of them routed to it. A key of
    /// these sent again without its mark is sent a `BLESS CLEAR`; no other
    /// key is sent anything of `BLESS`, so that a destination without the
    /// command takes slots in which no key was ever marked.
    marked_there: HashSet<Box<[u8]>>,
}

impl Capture {
    /// The names of the keys in `ranges`, leaving out any past its time.
    /// Called with the write gate closed: no value is read.
    fn list(env: &Env, ranges: &[(u16, u16)]) -> Vec<Box<[u8]>> {
        let now = now_ms();
        let mut out = Vec::new();
        let Some(db) = env.store.first() else {
            return out;
        };
        let holds = crate::store::shards_of_slots(db.len(), |slot| in_ranges(ranges, slot));
        for (shard, _) in db.iter().zip(holds).filter(|(_, holds)| *holds) {
            let map = crate::read_lock!(shard);
            for entry in map.entries() {
                let key = entry.key();
                if !in_ranges(ranges, key_hash_slot(key)) {
                    continue;
                }
                // In the entry beside the value.
                let expires_at = entry.expires().unwrap_or(0);
                if expires_at != 0 && expires_at <= now {
                    continue;
                }
                out.push(Box::from(key));
            }
        }
        out
    }

    fn new(ranges: Ranges, listed: Vec<Box<[u8]>>) -> Self {
        let fresh: HashSet<Box<[u8]>> = listed.iter().cloned().collect();
        Capture {
            ranges,
            fewest: fresh.len(),
            listed,
            next: 0,
            fresh,
            again: VecDeque::new(),
            again_set: HashSet::new(),
            retaken: 0,
            since_fewer: 0,
            late_rounds: 0,
            at_once: None,
            marked_there: HashSet::new(),
        }
    }

    /// `parts`, a write the tap routed to the destination: a `BLESS SET`
    /// or `BLESS CLEAR` there is noted ([`Capture::marked_there`]).
    fn routed(&mut self, parts: &[Vec<u8>]) {
        if let [name, sub, key, ..] = parts
            && name.eq_ignore_ascii_case(b"BLESS")
        {
            if sub.eq_ignore_ascii_case(b"SET") {
                self.marked_there.insert(Box::from(key.as_slice()));
            } else if sub.eq_ignore_ascii_case(b"CLEAR") {
                self.marked_there.remove(key.as_slice());
            }
        }
    }

    /// What makes `key` on the destination as it was at the cut, added to
    /// `commands` ([`Captured::into_restore`]).
    fn restore(
        &mut self,
        key: Captured,
        commands: &mut Vec<Vec<Vec<u8>>>,
        with_rules: bool,
    ) -> std::io::Result<()> {
        key.into_restore(commands, &mut self.marked_there, with_rules)
    }

    /// How many keys are pending.
    fn left(&self) -> usize {
        self.fresh.len() + self.again_set.len()
    }

    /// Counts a round that ended, after [`Capture::taken`].
    fn round_done(&mut self) {
        let left = self.left();
        if left < self.fewest {
            self.fewest = left;
            self.since_fewer = 0;
        } else {
            self.since_fewer += 1;
        }
        if self.fresh.is_empty() {
            self.late_rounds += 1;
        }
    }

    /// Whether the next round takes every key left, in one hold.
    fn must_finish(&self) -> bool {
        self.since_fewer >= LEVEL_ROUNDS || self.late_rounds >= LATE_ROUNDS
    }

    fn pending(&self, key: &[u8]) -> bool {
        self.fresh.contains(key) || self.again_set.contains(key)
    }

    /// Whether every key is on its way: what the tap holds from here on
    /// is sent on as it comes.
    fn done(&self) -> bool {
        self.fresh.is_empty() && self.again_set.is_empty()
    }

    fn take_again(&mut self, key: &[u8]) {
        if !self.pending(key) {
            self.again_set.insert(Box::from(key));
            self.again.push_back(Box::from(key));
            self.retaken += 1;
        }
    }

    /// Whether `parts`, a command from the tap written before the cut of
    /// the round under way, is sent on to the destination. `Err` for one
    /// that makes the migration impossible to continue.
    fn route(&mut self, parts: &[Vec<u8>]) -> Result<bool, String> {
        if !concerns(parts, &self.ranges)? {
            return Ok(false);
        }
        if self.done() {
            return Ok(true);
        }
        let name = String::from_utf8_lossy(&parts[0]).to_ascii_uppercase();
        let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        let keys: Vec<&[u8]> = crate::keyspec::key_positions(&name, &refs)
            .iter()
            .filter_map(|pos| refs.get(pos).copied())
            .collect();
        let unnamed = name == "SORT" && crate::commands::sort_reads_keys_it_does_not_name(&refs);
        if !unnamed && !keys.iter().any(|key| self.pending(key)) {
            return Ok(true);
        }
        if unnamed || keys.len() > 1 {
            for key in keys {
                self.take_again(key);
            }
        }
        Ok(false)
    }

    /// The next round's keys, copied: a listed key first, then listed keys
    /// and keys to be taken again in turn, up to [`ROUND_KEYS`] or for
    /// [`ROUND_TIME`], or every key left when not `bounded`, with the
    /// series a time series is linked to. Called with the write gate
    /// closed. The keys stay pending until [`Capture::taken`].
    fn take(&mut self, env: &Env, bounded: bool) -> Vec<Captured> {
        let mut out = Vec::new();
        let Some(db) = env.store.first() else {
            return out;
        };
        let now = now_ms();
        let started = Instant::now();
        let mut in_round: HashSet<Box<[u8]>> = HashSet::new();
        let mut listed_turn = true;
        while !bounded
            || out.len() < ROUND_KEYS && (out.is_empty() || started.elapsed() < ROUND_TIME)
        {
            let Some(key) = self.next_key(listed_turn) else {
                break;
            };
            listed_turn = !listed_turn;
            let mut linked = vec![key];
            while let Some(key) = linked.pop() {
                if !in_round.insert(key.clone()) {
                    continue;
                }
                let captured = self.copy(db, &key, now);
                if let Some(crate::types::KiviDBValue::TimeSeries(series)) = &captured.value {
                    let series = series.read();
                    let names = series.source.iter();
                    for name in names.chain(series.rules.iter().map(|rule| &rule.dest_key)) {
                        let other = crate::key_bytes::bytes_of(name);
                        if in_ranges(&self.ranges, key_hash_slot(&other)) {
                            linked.push(Box::from(&*other));
                        }
                    }
                }
                out.push(captured);
            }
        }
        if !bounded {
            self.at_once = Some(out.len());
        }
        out
    }

    /// The next key to take: the next listed key not taken yet when
    /// `listed` is set, else one to be taken again; either kind when the
    /// other has none left.
    fn next_key(&mut self, listed: bool) -> Option<Box<[u8]>> {
        if listed {
            self.next_listed().or_else(|| self.next_again())
        } else {
            self.next_again().or_else(|| self.next_listed())
        }
    }

    fn next_listed(&mut self) -> Option<Box<[u8]>> {
        while let Some(key) = self.listed.get(self.next) {
            self.next += 1;
            if self.fresh.contains(key) {
                return Some(key.clone());
            }
        }
        None
    }

    fn next_again(&mut self) -> Option<Box<[u8]>> {
        while let Some(key) = self.again.pop_front() {
            if self.again_set.contains(&key) {
                return Some(key);
            }
        }
        None
    }

    /// `key` as it is now.
    fn copy(&self, db: &crate::store::Db, key: &[u8], now: u64) -> Captured {
        let map = crate::read_lock!(crate::store::get_shard_of_bytes(db, key));
        let found = map.peek_expiring(key).and_then(|(value, expires)| {
            let expires_at = expires.unwrap_or(0);
            (expires_at == 0 || expires_at > now).then(|| (value.deep_clone(), expires_at))
        });
        let (value, expires_at) = match found {
            Some((value, expires_at)) => (Some(value), expires_at),
            None => (None, 0),
        };
        let blessed = value.is_some() && map.is_blessed(key).unwrap_or(false);
        Captured {
            key: crate::store::Key::new(key),
            value,
            expires_at,
            blessed,
            sent_before: !self.fresh.contains(key),
        }
    }

    /// The keys of `round` are on their way: none of them is pending.
    fn taken(&mut self, round: &[Captured]) {
        for c in round {
            self.fresh.remove(c.key.as_bytes());
            self.again_set.remove(c.key.as_bytes());
        }
    }
}

/// How long the capture held client writes: the longest hold, which is the
/// most a client waited, and all of them told.
#[derive(Default)]
struct Holds {
    longest: Duration,
    total: Duration,
}

impl Holds {
    fn add(&mut self, from: Instant) {
        let held = from.elapsed();
        self.longest = self.longest.max(held);
        self.total += held;
    }

    fn total_ms(&self) -> u64 {
        self.total.as_millis() as u64
    }

    fn longest_ms(&self) -> u64 {
        self.longest.as_millis() as u64
    }

    /// Counted whatever becomes of the migration: clients waited for it.
    fn record(&self, env: &Env, task_id: &str) {
        let (longest, total) = (self.longest_ms(), self.total_ms());
        env.registry().update(task_id, |t| {
            t.capture_pause_ms = longest;
            t.write_pause_ms = total;
        });
    }
}

/// Whether a command from the write stream belongs to the migrating slots.
/// `Err` for one that makes the migration impossible to continue.
fn concerns(parts: &[Vec<u8>], ranges: &[(u16, u16)]) -> Result<bool, String> {
    let Some(name) = parts.first() else {
        return Ok(false);
    };
    let name = String::from_utf8_lossy(name).to_ascii_uppercase();
    if matches!(name.as_str(), "FLUSHALL" | "FLUSHDB") {
        return Err("the dataset was flushed during the migration".into());
    }
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    let keys = crate::keyspec::key_positions(&name, &refs);
    // A cluster command's keys share one slot, so the first decides.
    Ok(keys
        .first()
        .is_some_and(|pos| in_ranges(ranges, key_hash_slot(refs[pos]))))
}

/// Wrap a command for the destination: `CLUSTER SYNCSLOTS APPLY <task> ...`.
fn wrap_apply(task_id: &str, parts: &[Vec<u8>]) -> Vec<u8> {
    let mut wrapped: Vec<Vec<u8>> = Vec::with_capacity(parts.len() + 4);
    wrapped.push(b"CLUSTER".to_vec());
    wrapped.push(b"SYNCSLOTS".to_vec());
    wrapped.push(b"APPLY".to_vec());
    wrapped.push(task_id.as_bytes().to_vec());
    wrapped.extend(parts.iter().cloned());
    crate::resp::write::encode_resp_command(&wrapped)
}

/// Send `commands` to the destination in pipelined batches.
fn forward(peer: &mut Peer, task_id: &str, commands: &[Vec<Vec<u8>>]) -> Result<(), String> {
    let mut batch = Vec::new();
    let mut count = 0usize;
    for parts in commands {
        batch.extend_from_slice(&wrap_apply(task_id, parts));
        count += 1;
        if count >= BATCH_COMMANDS || batch.len() >= BATCH_BYTES {
            peer.send(&batch, count)?;
            batch.clear();
            count = 0;
        }
    }
    if count > 0 {
        peer.send(&batch, count)?;
    }
    Ok(())
}

// ── Source ───────────────────────────────────────────────────────────────────

/// `CLUSTER SYNCSLOTS START`, on the source: begin moving `ranges` to `dest`.
pub fn start_source(env: Env, task_id: &str, dest: NodeId, ranges: Ranges) -> Result<(), String> {
    let cluster = &env.cluster;
    let me = cluster.myself();
    if dest == me {
        return Err("cannot migrate slots to myself".into());
    }
    if cluster.my_master_id().is_some() || env.repl_state.is_slave() {
        return Err("I am a replica".into());
    }
    // A replica of this node may be taking its slots over (#516).
    if cluster.writes_held() {
        return Err(
            "a failover of this node is under way: it does not know yet whether a \
                    replica of it has taken its slots over"
                .into(),
        );
    }
    if let Some(slot) = slots_of(&ranges).find(|s| !cluster.owns_slot(*s)) {
        return Err(format!("I am not the owner of slot {slot}"));
    }
    if env.address_of(&dest).is_none() {
        return Err("unknown destination node".into());
    }
    env.registry().add_unless(
        Task {
            id: task_id.to_string(),
            ranges: ranges.clone(),
            source: me,
            dest,
            operation: Operation::Migrate,
            state: TaskState::InProgress,
            last_error: String::new(),
            retries: 0,
            create_time_ms: now_ms(),
            start_time_ms: now_ms(),
            end_time_ms: 0,
            write_pause_ms: 0,
            capture_pause_ms: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            last_activity_ms: Arc::new(AtomicU64::new(0)),
            attempt_failed: Arc::new(AtomicBool::new(false)),
            attempt_floor: Arc::new(AtomicU64::new(0)),
            taking_over: false,
            takeover_refused: String::new(),
            takeover_refusals: 0,
            ended_at: None,
            held_before: Arc::default(),
        },
        || no_legacy_migration(cluster, &ranges),
    )?;

    let id = task_id.to_string();
    let thread_env = env.clone();
    let spawned = std::thread::Builder::new()
        .name("kividb-slot-migrate".into())
        .spawn_released(move || run_source(thread_env, id));
    if let Err(e) = spawned {
        env.registry()
            .finish(task_id, TaskState::Failed, Some(e.to_string()));
        return Err(format!("could not start the migration thread: {e}"));
    }
    Ok(())
}

fn run_source(env: Env, task_id: String) {
    let Some(task) = env.registry().get(&task_id) else {
        return;
    };
    match migrate_out(&env, &task) {
        Ok(pause_ms) => {
            env.registry()
                .update(&task_id, |t| t.write_pause_ms = pause_ms);
            env.registry().finish(&task_id, TaskState::Completed, None);
            log_info!(
                "Cluster: Slots {} migrated to {} (writes paused {pause_ms} ms)",
                ranges_text(&task.ranges),
                super::node_id_str(&task.dest)
            );
        }
        Err(error) => {
            let canceled = task.cancel.load(Ordering::Relaxed);
            // Tell the destination, so it does not wait out the silence.
            let _ = ask_destination(&env, &task, &error);
            log_warn!(
                "Cluster: Migration of slots {} did not complete: {error}",
                ranges_text(&task.ranges)
            );
            let state = if canceled {
                TaskState::Canceled
            } else {
                TaskState::Failed
            };
            env.registry().finish(&task_id, state, Some(error));
        }
    }
}

/// Detaches the tap when the migration ends, however it ends.
struct TapGuard<'a> {
    repl_state: &'a ReplState,
    id: u64,
    attached: bool,
}

impl TapGuard<'_> {
    /// Detach between two whole writes.
    fn detach(&mut self) {
        if self.attached {
            let _cut = crate::write_gate::cut();
            self.repl_state.detach_tap(self.id);
            self.attached = false;
        }
    }
}

impl Drop for TapGuard<'_> {
    fn drop(&mut self) {
        self.detach();
    }
}

/// Holds writes for a handoff, and lets them go when it ends, however it
/// ends (`ClusterState::end_handoff_hold`): unless they have been let go
/// already (`CLIENT UNPAUSE`, or this master's replica took its slots over),
/// or this master holds them for a reason of its own as well (a manual
/// failover, #242, or another handoff), which lets them go itself.
struct PauseGuard<'a>(&'a ClusterState);

impl<'a> PauseGuard<'a> {
    fn hold(cluster: &'a ClusterState) -> Self {
        cluster.hold_writes_for_handoff();
        PauseGuard(cluster)
    }
}

impl Drop for PauseGuard<'_> {
    fn drop(&mut self) {
        self.0.end_handoff_hold();
    }
}

static NEXT_TAP: AtomicU64 = AtomicU64::new(1 << 32);

/// The source's side of one migration. Returns how long writes were paused.
fn migrate_out(env: &Env, task: &Task) -> Result<u64, String> {
    let canceled = || -> Result<(), String> {
        if task.cancel.load(Ordering::Relaxed) {
            Err("canceled".into())
        } else {
            Ok(())
        }
    };
    // What this node is as the migration begins: the slots are its to hand
    // over only while it still is (#516).
    let failovers_at_start = env.cluster.failovers_begun();
    let no_failover_since = || -> Result<(), String> {
        if env.cluster.failovers_begun() == failovers_at_start {
            Ok(())
        } else {
            Err(super::FAILOVER_BEGAN.into())
        }
    };
    let own_at_start = OwnDataset::now(&env.repl_state).ok_or("I am a replica")?;
    let config_epoch = || {
        env.cluster
            .nodes
            .read()
            .get(&env.cluster.myself())
            .map(|n| n.config_epoch)
    };
    let epoch_at_start = config_epoch();
    let mut peer = Peer::connect(env, &task.dest)?;
    give_definitions(env, &mut peer);

    // ── The capture: the tap and the slots' keys, a round at a time ──────
    // See `Capture`.
    let (tx, rx) = std::sync::mpsc::channel::<ReplPayload>();
    let tap_id = NEXT_TAP.fetch_add(1, Ordering::Relaxed);
    let mut holds = Holds::default();
    let (listed, mut tap) = {
        let held_from = Instant::now();
        let cut = crate::write_gate::cut();
        env.repl_state.attach_tap(tap_id, tx);
        let tap = TapGuard {
            repl_state: &env.repl_state,
            id: tap_id,
            attached: true,
        };
        let listed = Capture::list(env, &task.ranges);
        drop(cut);
        holds.add(held_from);
        (listed, tap)
    };
    holds.record(env, &task.id);
    let mut capture = Capture::new(task.ranges.clone(), listed);
    let mut rounds = 0u64;
    let mut backlog: Vec<ReplPayload> = Vec::new();
    let route = |capture: &mut Capture,
                 backlog: &mut Vec<ReplPayload>,
                 commands: &mut Vec<Vec<Vec<u8>>>|
     -> Result<(), String> {
        for payload in backlog.drain(..) {
            if let Some((parts, _)) = crate::aof::parse_one_command(&payload)
                && capture.route(&parts)?
            {
                capture.routed(&parts);
                commands.push(parts);
            }
        }
        Ok(())
    };
    while !capture.done() {
        canceled()?;
        // The last round routes the tap's writes inside its hold, so the
        // keys they set to be taken again are taken in it too.
        let finish = capture.must_finish();
        let mut commands = Vec::new();
        let held_from = Instant::now();
        let round = {
            let _cut = crate::write_gate::cut();
            backlog.extend(rx.try_iter());
            if finish {
                route(&mut capture, &mut backlog, &mut commands)?;
            }
            capture.take(env, !finish)
        };
        holds.add(held_from);
        holds.record(env, &task.id);
        rounds += 1;
        route(&mut capture, &mut backlog, &mut commands)?;
        capture.taken(&round);
        capture.round_done();
        debug_assert!(!finish || capture.done());
        let rules = compaction_rules(&round);
        // Each is `TS.CREATERULE source ...`.
        let sources: HashSet<&[u8]> = rules.iter().map(|rule| rule[1].as_slice()).collect();
        for key in round {
            let with_rules = sources.contains(key.key.as_bytes());
            capture
                .restore(key, &mut commands, with_rules)
                .map_err(|e| format!("could not serialise the slots' keys: {e}"))?;
        }
        commands.extend(rules);
        forward(&mut peer, &task.id, &commands)?;
    }
    let capture_ms = holds.total_ms();
    let at_once = match capture.at_once {
        Some(n) => format!(", the last {n} in one hold"),
        None => String::new(),
    };
    log_info!(
        "Cluster: Slots {} captured in {rounds} round(s), {} key(s) taken again{at_once}; writes \
         held {} ms at most, {capture_ms} ms in all",
        ranges_text(&task.ranges),
        capture.retaken,
        holds.longest_ms()
    );
    canceled()?;

    // ── Follow the stream until it is nearly caught up ───────────────────
    let max_lag = handoff_max_lag_bytes(&env.config) as usize;
    // Decode whatever the tap holds right now into the commands that matter.
    let drain = |commands: &mut Vec<Vec<Vec<u8>>>| -> Result<usize, String> {
        let mut bytes = 0usize;
        while let Ok(payload) = rx.try_recv() {
            bytes += payload.len();
            if let Some((parts, _)) = crate::aof::parse_one_command(&payload)
                && concerns(&parts, &task.ranges)?
            {
                commands.push(parts);
            }
            if bytes >= BATCH_BYTES {
                break;
            }
        }
        Ok(bytes)
    };
    loop {
        canceled()?;
        // Nothing more to stream for: the handover will be refused.
        no_failover_since()?;
        let mut commands = Vec::new();
        let bytes = drain(&mut commands)?;
        forward(&mut peer, &task.id, &commands)?;
        if bytes <= max_lag {
            break;
        }
    }

    if let Some(delay) = test_failpoint(&TEST_HANDOFF_DELAY) {
        log_warn!(
            "Cluster: (test) the handoff of slots {} waits {delay:?}",
            ranges_text(&task.ranges)
        );
        std::thread::sleep(delay);
    }
    // Tests: held here, on the migration's own thread, with the stream
    // caught up and writes not paused yet. Nothing from here to the
    // TAKEOVER needs a connection to this node, so a test can hold a
    // command at `routed` meanwhile on the io_uring loop, where that holds
    // its whole worker (#339).
    crate::aof::failpoint("handoff-pausing");
    no_failover_since()?;
    // On disk before writes are paused (it adds nothing to the pause), and
    // until this node knows how the handover ended: a restart in between
    // holds writes until it does (#743).
    let record = HandoverRecord::write(
        &env.cluster,
        PendingHandover {
            task_id: task.id.clone(),
            dest: task.dest,
            ranges: task.ranges.clone(),
        },
    )?;

    // ── Handoff ──────────────────────────────────────────────────────────
    // Pause client writes, let the ones in flight finish, send what they
    // wrote, and hand the slots over.
    //
    // Writes are held with no end of their own, until this node knows
    // whether the destination took the slots (#278). Once the tap is off,
    // a write this node takes is not sent on: it used to take them again
    // when the pause ran out by itself, with the drain or the TAKEOVER
    // still under way or its answer lost, and when the destination took
    // the slots after all, the keys were deleted here and those writes
    // lost. `write-pause-timeout` is now how long the source waits for the
    // TAKEOVER's answer before it asks.
    let pause_timeout = write_pause_timeout_ms(&env.config).max(100);
    let paused_at = Instant::now();
    // This node's dataset as the handoff begins: the keys of the slots it
    // hands over are its to delete only while it still is (#348).
    let own = OwnDataset::now(&env.repl_state);
    let pause = PauseGuard::hold(&env.cluster);
    // Counted as it goes, so that a handoff that fails part way is counted
    // too: writes were held for it all the same.
    struct Counted<'a> {
        env: &'a Env,
        task: &'a str,
        from: Instant,
        before: u64,
    }
    impl Drop for Counted<'_> {
        fn drop(&mut self) {
            let total = self.before + self.from.elapsed().as_millis() as u64;
            self.env
                .registry()
                .update(self.task, |t| t.write_pause_ms = total);
        }
    }
    let counted = Counted {
        env,
        task: &task.id,
        from: paused_at,
        before: capture_ms,
    };
    tap.detach();
    let gate_ms = paused_at.elapsed().as_millis();
    loop {
        let mut commands = Vec::new();
        let bytes = drain(&mut commands)?;
        forward(&mut peer, &task.id, &commands)?;
        if bytes == 0 {
            break;
        }
    }
    let sent_ms = paused_at.elapsed().as_millis();
    canceled()?;
    if !crate::pause::handoff() {
        // Let go (`CLIENT UNPAUSE`): what was written since was not sent,
        // and the slots must not move without it.
        return Err("writes were let go (CLIENT UNPAUSE) before the slots were handed over".into());
    }
    // Only by the master of the slots, as it was when the migration began,
    // and not if a failover of it has begun since: a replica of it may
    // have taken the slots over, and served writes to them that never
    // reached the destination (#516). From here until the handover ends,
    // a failover of this node is refused.
    env.cluster.begin_handover(failovers_at_start, || {
        if !own_at_start.still(&env.repl_state) || env.cluster.my_master_id().is_some() {
            return Err("this node has become a replica".into());
        }
        if let Some(slot) = slots_of(&task.ranges).find(|&s| !env.cluster.owns_slot(s)) {
            return Err(format!("slot {slot} is no longer this node's"));
        }
        let epoch = config_epoch();
        if epoch != epoch_at_start {
            return Err(format!(
                "this node's config epoch went from {} to {} during the migration",
                epoch_at_start.unwrap_or(0),
                epoch.unwrap_or(0)
            ));
        }
        Ok(())
    })?;
    struct Handover<'a>(&'a ClusterState);
    impl Drop for Handover<'_> {
        fn drop(&mut self) {
            self.0.end_handover();
        }
    }
    let _handover = Handover(&env.cluster);

    let deadline = paused_at + Duration::from_millis(pause_timeout);
    let _ = peer.sock.set_read_timeout(Some(
        deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(100)),
    ));
    // With this node's config epoch, which it keeps until a few heartbeats
    // after the handover (`ClusterState::epoch_may_change`): the
    // destination takes the slots at an epoch above it. A destination of an
    // earlier release takes no more than the task id, and reads no further.
    let epoch_now = config_epoch().unwrap_or(0).to_string();
    let takeover = peer.call(&command(&[
        b"CLUSTER",
        b"SYNCSLOTS",
        b"TAKEOVER",
        task.id.as_bytes(),
        epoch_now.as_bytes(),
    ]));
    if let Err(error) = takeover {
        // No answer is not a refusal, nor is an error: the destination may
        // have taken the slots and the reply been lost, or take them yet.
        // Writes stay held until this node knows which.
        await_takeover(env, task, &error)?;
    }

    let taken_ms = paused_at.elapsed().as_millis();

    // The destination owns the slots. Say so here, then let writes resume —
    // for these slots they now redirect — and drop our copy of the keys.
    // nodes.conf is saved after writes resume: the save is synced, and with
    // the disk busy that took seconds, all of them with writes paused. Lost
    // to a crash in between, the record is put right by the destination's
    // claim, which has the newer epoch.
    //
    // Only the slots that are still this node's, and only while its dataset
    // is its own: the destination's claim can have come first, and taken
    // them, and made this node a replica of the destination if it left it
    // with none (see `hand_over_slots`). Their keys are then not this
    // node's to delete (#348).
    let own = own.filter(|own| own.still(&env.repl_state));
    let handed = match own {
        Some(_) => env
            .cluster
            .hand_over_slots(slots_of(&task.ranges), task.dest),
        None => Vec::new(),
    };
    let paused_ms = capture_ms + paused_at.elapsed().as_millis() as u64;
    drop(pause);
    drop(counted);
    // The record of the handover goes only once nodes.conf has its outcome:
    // a restart before that would find the slots this node's in the old
    // file, and settles the handover again from the record.
    if let Err(e) = env.cluster.save_to_disk() {
        log_warn!(
            "Cluster: Could not save the cluster config after the handover of slots {} ({e}): \
             the handover stays recorded until it is saved",
            ranges_text(&task.ranges)
        );
        record.keep_until_saved(Arc::clone(&env.cluster));
    }
    log_info!(
        "Cluster: handover of slots {}: writes paused {} ms (in-flight writes {gate_ms},          last of the stream {}, the destination's takeover {})",
        ranges_text(&task.ranges),
        paused_ms - capture_ms,
        sent_ms - gate_ms,
        taken_ms - sent_ms,
    );
    let slots = slots_of(&task.ranges).count();
    if handed.len() < slots {
        log_info!(
            "Cluster: {} of slots {} had gone to {} by its claim before its answer: \
             their keys were left to that claim (dropped with the slots, or, on a \
             node it left with none, its new master's)",
            slots - handed.len(),
            ranges_text(&task.ranges),
            super::node_id_str(&task.dest)
        );
    }
    if let Some(own) = own
        && !handed.is_empty()
    {
        let mut run = DeleteRun::begin(&env.cluster, handed.iter().copied(), None);
        let deleted = delete_keys(
            &env.store,
            &env.repl_state,
            &env.hub_tx,
            &mut run,
            own,
            stall_once_for_test("slot-keys-checked"),
            stall_once_for_test("slot-keys-deleting"),
        );
        log_deletion("the slots handed over", &deleted);
    }
    Ok(paused_ms)
}

/// What the destination says when asked whether it took the slots over.
#[derive(Debug, PartialEq)]
enum Asked {
    /// It has: they are its.
    Taken,
    /// It has not, and has promised it will not in this attempt.
    NotTaken,
    /// No answer that says either (why).
    Unsure(String),
}

/// Ask the destination, over a connection of its own, whether it took the
/// slots over, telling it the attempt is given up if it has not
/// (`CLUSTER SYNCSLOTS FAIL`, see [`Registry::fence`]).
fn ask_destination(env: &Env, task: &Task, why: &str) -> Asked {
    ask_destination_of(
        &env.cluster,
        &env.repl_state,
        &task.id,
        &task.dest,
        &task.ranges,
        why,
    )
}

/// [`ask_destination`], from the parts of the server it needs.
fn ask_destination_of(
    cluster: &ClusterState,
    repl_state: &ReplState,
    task_id: &str,
    dest: &NodeId,
    ranges: &[(u16, u16)],
    why: &str,
) -> Asked {
    let mut parts: Vec<Vec<u8>> = vec![
        b"CLUSTER".to_vec(),
        b"SYNCSLOTS".to_vec(),
        b"FAIL".to_vec(),
        task_id.as_bytes().to_vec(),
        why.as_bytes().to_vec(),
    ];
    for (start, end) in ranges {
        parts.push(start.to_string().into_bytes());
        parts.push(end.to_string().into_bytes());
    }
    let legacy = parts.clone();
    // Who asks: the destination heeds it only from the source of its
    // current attempt (#516).
    parts.push(b"FROM".to_vec());
    parts.push(super::node_id_str(&cluster.myself()).as_bytes().to_vec());
    let ask = |parts: &[Vec<u8>]| {
        let mut peer = Peer::connect_to(cluster, repl_state, dest)?;
        let _ = peer.sock.set_read_timeout(Some(Duration::from_secs(5)));
        peer.call(&crate::resp::write::encode_resp_command(parts))
    };
    let answer = match ask(&parts) {
        // A destination of an earlier version reads `FROM` as a slot.
        Err(e) if e.contains(INVALID_SLOT) => ask(&legacy),
        answer => answer,
    };
    match answer {
        Ok(()) => Asked::NotTaken,
        Err(e) if e.contains(FENCE_TAKEN) => Asked::Taken,
        Err(e) => Asked::Unsure(e),
    }
}

/// After a `TAKEOVER` that went unanswered (`error`), with writes held:
/// wait until this node knows whether the destination took the slots over.
/// `Ok` once it knows it did, and the caller hands them over; an error once
/// it knows it did not, and the caller gives the attempt up and lets the
/// writes go. Until then writes stay held (#278): taken again while the
/// destination might yet take the slots, they would be deleted with the
/// keys when it does.
///
/// Every 200 ms it looks for the destination's claim, and asks the
/// destination over a fresh connection (`ask_destination`): it says the
/// slots are its, or promises that this attempt will not take them. Why it
/// cannot be sure is logged every 5 s.
///
/// A destination that is down, or cut off, cannot answer. Writes are let go
/// without its answer only when the cluster has marked it FAIL (a majority
/// of the masters agreed it is unreachable; or it has been forgotten) and no
/// claim of the slots has reached this node. That is the cluster's verdict
/// that it is gone, as #242 relies on the cluster's view of a master; but
/// a destination that did take the slots, and failed before its claim went
/// out, has them in its saved config and claims them again when it comes
/// back. So before writes are let go, this node claims the slots again at an
/// epoch above any the destination can have taken them at: two above the
/// highest this node has seen. The destination took them at one above the
/// highest it had seen, and it hears of epochs from the same cluster. A
/// claim of the destination that arrives later is older than this one, and
/// it is the destination that gives the slots up, with what it had of them.
///
/// `CLIENT UNPAUSE` lets the writes go, as it does a master's hold for a
/// manual failover (#242), and that is logged; the wait goes on, to know
/// how the task ended. A cancel is not heeded here: the slots may have
/// moved already.
fn await_takeover(env: &Env, task: &Task, error: &str) -> Result<(), String> {
    let first = task.ranges[0].0;
    let me = env.cluster.myself();
    let held_from = Instant::now();
    let mut logged = Instant::now();
    let mut let_go_logged = false;
    let mut watch = super::FailoverWatch::default();
    let why = format!("no answer to TAKEOVER: {error}");
    loop {
        match env.cluster.slot_owner(first) {
            Some(owner) if owner == task.dest => return Ok(()),
            Some(owner) if owner == me => {}
            // This node lost the slots some other way (a replica of it took
            // its slots over): whatever the destination did, they are not
            // this node's to hand over.
            _ => return Err("the slots have been taken over by another node".into()),
        }
        let unsure = match ask_destination(env, task, &why) {
            Asked::Taken => return Ok(()),
            Asked::NotTaken => {
                return Err(format!(
                    "the destination did not take the slots over: {error}"
                ));
            }
            Asked::Unsure(why) => why,
        };
        if env.cluster.slot_owner(first) == Some(task.dest) {
            return Ok(());
        }
        let failed = env
            .cluster
            .nodes
            .read()
            .get(&task.dest)
            .is_none_or(|n| n.flags.contains(super::NodeFlags::FAIL));
        // A replica of the destination may be elected in its place, and
        // take the slots over with the rest, if it heard the destination
        // claim them: wait for that first (#743). A claim of them by it
        // ends the wait above ("taken over by another node").
        if failed && env.cluster.destination_may_fail_over(task.dest, &mut watch) {
            if logged.elapsed() >= LOG_HELD_EVERY {
                logged = Instant::now();
                log_warn!(
                    "Cluster: The handoff of slots {} waits for the failover of {}, which \
                     failed before it said whether it took them over: a replica of it may \
                     take them over",
                    ranges_text(&task.ranges),
                    super::node_id_str(&task.dest)
                );
            }
            std::thread::sleep(ASK_AGAIN);
            continue;
        }
        if failed {
            claim_back(&env.cluster, &task.ranges);
            return Err(format!(
                "the destination has failed; it did not answer whether it took the slots over \
                 ({unsure}), and they are claimed here again at epoch {}",
                env.cluster.current_epoch()
            ));
        }
        if !let_go_logged && !crate::pause::handoff() {
            let_go_logged = true;
            log_warn!(
                "Cluster: Writes held for the handoff of slots {} were let go (CLIENT UNPAUSE) \
                 before this node knew whether {} took the slots over",
                ranges_text(&task.ranges),
                super::node_id_str(&task.dest)
            );
        }
        if logged.elapsed() >= LOG_HELD_EVERY {
            logged = Instant::now();
            log_warn!(
                "Cluster: The handoff of slots {} has waited {} ms (writes {}): it is not known \
                 whether {} took them over ({unsure})",
                ranges_text(&task.ranges),
                held_from.elapsed().as_millis(),
                if let_go_logged { "let go" } else { "held" },
                super::node_id_str(&task.dest)
            );
        }
        std::thread::sleep(ASK_AGAIN);
    }
}

/// Claim `ranges` again, at an epoch above any a failed destination can
/// have taken them at: see [`await_takeover`].
fn claim_back(cluster: &ClusterState, ranges: &[(u16, u16)]) {
    let _ = cluster.bump_epoch();
    if let Err(e) = cluster.take_over_slots(slots_of(ranges)) {
        log_warn!("Cluster: Could not save the cluster config: {e}");
    }
}

// ── A handover under way, across a restart of the source (#743) ─────────────
//
// From just before the source's handoff pauses writes until it knows how the
// handover ended, `<cluster-config-file>.handovers` lists it: task id,
// destination and slots. A source killed in that time comes back owning the
// slots in its nodes.conf (the handover is saved there only once it knows).
// If the destination had taken them, its claim is newer and takes them from
// the source a heartbeat later, so the source must not take writes to them
// before it knows where they went. A source that finds the file at startup
// holds writes, as the handoff did, until it knows: the slots are no longer
// its own (the destination's claim, or another's, took them), the
// destination says it took them (they are handed over here, their keys
// deleted) or promises it did not (they stay), or it failed and no replica
// of it took them (they are claimed again, as `await_takeover` does). An
// earlier version does not read the file, and serves as before.

/// One handover the source may be in the middle of.
#[derive(Clone, Debug, PartialEq)]
struct PendingHandover {
    task_id: String,
    dest: NodeId,
    ranges: Ranges,
}

/// `<cluster-config-file>.handovers`.
fn handovers_path(cluster: &ClusterState) -> Option<std::path::PathBuf> {
    cluster.config_path.as_ref().map(|p| {
        let mut name = p.as_os_str().to_owned();
        name.push(".handovers");
        std::path::PathBuf::from(name)
    })
}

/// Write the handovers under way down, on disk before it returns, or remove
/// the file when there are none. One writer at a time.
fn save_handovers(cluster: &ClusterState) -> std::io::Result<()> {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock();
    let Some(path) = handovers_path(cluster) else {
        return Ok(());
    };
    let lines: Vec<String> = cluster
        .slot_migrations
        .handovers
        .lock()
        .iter()
        .map(|h| {
            format!(
                "{} {} {}",
                h.task_id,
                super::node_id_str(&h.dest),
                ranges_text(&h.ranges)
            )
        })
        .collect();
    if lines.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    // Ended by its own line, so that a file cut short is known for one.
    write_synced(
        &tmp,
        (lines.join("\n") + "\n" + HANDOVERS_END + "\n").as_bytes(),
    )?;
    std::fs::rename(&tmp, &path)?;
    crate::cluster::persist::sync_side_file_dir(&path);
    Ok(())
}

/// The last line of a whole `.handovers` file.
const HANDOVERS_END: &str = "end";

/// The handovers a `.handovers` file lists. None when there is no file. An
/// error for anything else that is not a whole file of handovers: one that
/// cannot be read, is not text, does not end with its `end` line (cut
/// short), or has a line that does not read as a handover. Such a file is
/// never taken for fewer handovers than it may list: the node does not
/// start (`check_handovers_file`), and the file is left as it is.
fn read_handovers_file(path: &std::path::Path) -> std::io::Result<Vec<PendingHandover>> {
    let bad = |why: String| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "cluster handovers file '{}' is unreadable: {why}. It lists the slot handovers \
                 away from this node that it may have been in the middle of; it is left as it \
                 is. Check each one's slots (CLUSTER SHARDS on another node), then remove the \
                 file to start the node",
                path.display()
            ),
        )
    };
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(bad(format!("it could not be read ({e})"))),
    };
    let text = String::from_utf8(bytes).map_err(|_| bad("it is not text".into()))?;
    let Some(body) = text.strip_suffix(&format!("{HANDOVERS_END}\n")) else {
        return Err(bad("it does not end with its 'end' line (cut short)".into()));
    };
    if !body.is_empty() && !body.ends_with('\n') {
        return Err(bad("it does not end with its 'end' line (cut short)".into()));
    }
    body.lines()
        .enumerate()
        .map(|(n, line)| {
            parse_handover_line(line)
                .ok_or_else(|| bad(format!("line {} does not read as a handover", n + 1)))
        })
        .collect()
}

/// At startup, before the node serves anything: an error, with what to do,
/// if its `.handovers` file is there and cannot be read whole
/// ([`read_handovers_file`]). The node then does not start, as with a
/// `nodes.conf` cut short.
pub(crate) fn check_handovers_file(cluster: &ClusterState) -> std::io::Result<()> {
    match handovers_path(cluster) {
        Some(path) => read_handovers_file(&path).map(|_| ()),
        None => Ok(()),
    }
}

/// Save nodes.conf, again every second until it is saved: what must be on
/// disk before a handover's record goes.
fn save_until_done(cluster: &ClusterState) {
    let mut logged = false;
    while let Err(e) = cluster.save_to_disk() {
        if !logged {
            logged = true;
            log_warn!(
                "Cluster: Could not save the cluster config after a slot handover ({e}); \
                 the handover stays recorded until it is saved, tried every second"
            );
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// One line of the file. `None` if it is not one.
fn parse_handover_line(line: &str) -> Option<PendingHandover> {
    let mut words = line.split_whitespace();
    let task_id = words.next()?.to_string();
    let dest = crate::cluster::node::parse_node_id(words.next()?.as_bytes())?;
    let parts: Vec<&[u8]> = words
        .flat_map(|r| r.split('-'))
        .map(str::as_bytes)
        .collect();
    let ranges = parse_ranges(&parts).ok()?;
    (!ranges.is_empty()).then_some(PendingHandover {
        task_id,
        dest,
        ranges,
    })
}

/// A handover listed in the file while it lasts: taken out, and the file
/// written again, when it is dropped, however the handover ended.
struct HandoverRecord<'a> {
    cluster: &'a ClusterState,
    task_id: String,
    /// Left listed when dropped: see [`Self::keep_until_saved`].
    kept: bool,
}

impl<'a> HandoverRecord<'a> {
    /// List it, on disk. Not written, the handover does not begin: a
    /// restart in it would serve the slots as before.
    fn write(cluster: &'a ClusterState, handover: PendingHandover) -> Result<Self, String> {
        let task_id = handover.task_id.clone();
        cluster.slot_migrations.handovers.lock().push(handover);
        let record = HandoverRecord {
            cluster,
            task_id,
            kept: false,
        };
        save_handovers(cluster)
            .map_err(|e| format!("could not record the handover under way: {e}"))?;
        Ok(record)
    }

    /// The handover ended, but nodes.conf could not be saved with its
    /// outcome: the record stays listed, so that a restart settles the
    /// handover again rather than serve the slots nodes.conf still gives
    /// this node, and goes once a save works (tried every second).
    fn keep_until_saved(mut self, cluster: Arc<ClusterState>) {
        self.kept = true;
        let task_id = std::mem::take(&mut self.task_id);
        let spawned = std::thread::Builder::new()
            .name("kividb-handover-save".into())
            .spawn_released(move || {
                save_until_done(&cluster);
                let record = HandoverRecord {
                    cluster: &cluster,
                    task_id,
                    kept: false,
                };
                drop(record);
            });
        if let Err(e) = spawned {
            log_warn!("Cluster: Could not start saving the cluster config again: {e}");
        }
    }
}

impl Drop for HandoverRecord<'_> {
    fn drop(&mut self) {
        if self.kept {
            return;
        }
        self.cluster
            .slot_migrations
            .handovers
            .lock()
            .retain(|h| h.task_id != self.task_id);
        if let Err(e) = save_handovers(self.cluster) {
            log_warn!("Cluster: Could not record the end of a handover: {e}");
        }
    }
}

/// At startup, before any client is served: the handovers away from this
/// node that were under way when it stopped, and that it still owns slots
/// of. Writes are held, and each is settled on a thread of its own (see
/// above). The others are forgotten.
pub(crate) fn settle_unfinished_handovers(
    cluster: &Arc<ClusterState>,
    repl_state: &Arc<ReplState>,
) {
    let Some(path) = handovers_path(cluster) else {
        return;
    };
    // Checked before the node started (`check_handovers_file`); one that
    // cannot be read now was changed since: writes are held for good, and
    // the file left as it is.
    let listed = match read_handovers_file(&path) {
        Ok(listed) => listed,
        Err(e) => {
            log_error!("Cluster: {e}. Writes are held");
            cluster.hold_writes_for_handoff();
            return;
        }
    };
    if listed.is_empty() {
        return;
    }
    let me = cluster.myself();
    let unsettled: Vec<PendingHandover> = listed
        .into_iter()
        .filter(|h| {
            h.dest != me
                && cluster.nodes.read().contains_key(&h.dest)
                && slots_of(&h.ranges).any(|s| cluster.slot_owner(s) == Some(me))
        })
        .collect();
    *cluster.slot_migrations.handovers.lock() = unsettled.clone();
    if let Err(e) = save_handovers(cluster) {
        log_warn!("Cluster: Could not rewrite {}: {e}", path.display());
    }
    for handover in unsettled {
        log_warn!(
            "Cluster: This node stopped during the handover of slots {} to {}: writes are held \
             until it knows whether that node took them over",
            ranges_text(&handover.ranges),
            super::node_id_str(&handover.dest)
        );
        cluster.hold_writes_for_handoff();
        let cluster = Arc::clone(cluster);
        let repl_state = Arc::clone(repl_state);
        let spawned = std::thread::Builder::new()
            .name("kividb-handover-settle".into())
            .spawn_released(move || {
                let task_id = handover.task_id.clone();
                let record = HandoverRecord {
                    cluster: &cluster,
                    task_id,
                    kept: false,
                };
                let (outcome, saved) = settle_handover(&cluster, &repl_state, &handover);
                if saved {
                    drop(record);
                } else {
                    record.keep_until_saved(Arc::clone(&cluster));
                }
                log_warn!(
                    "Cluster: The handover of slots {} to {}, under way when this node stopped, \
                     is settled: {outcome}. Writes are let go",
                    ranges_text(&handover.ranges),
                    super::node_id_str(&handover.dest)
                );
                cluster.end_handoff_hold();
            });
        if let Err(e) = spawned {
            log_warn!("Cluster: Could not start settling a handover: {e}");
        }
    }
}

/// Settle one handover a restarted source may have been in the middle of;
/// returns how it ended, and whether nodes.conf has that (false: the
/// slots are handed over in memory, but the save failed, and the record
/// is to stay until a save works). Waits as [`await_takeover`] does.
fn settle_handover(
    cluster: &ClusterState,
    repl_state: &ReplState,
    h: &PendingHandover,
) -> (String, bool) {
    let me = cluster.myself();
    let first = h.ranges[0].0;
    let why = "the source restarted during the handover";
    let mut watch = super::FailoverWatch::default();
    let mut logged = Instant::now();
    loop {
        if let Some(owner) = cluster.slot_owner(first)
            && owner != me
        {
            // A claim took them: the record goes once nodes.conf has that.
            let saved = cluster.save_to_disk().is_ok();
            return (
                format!("the slots are {}'s now", super::node_id_str(&owner)),
                saved,
            );
        }
        let unsure =
            match ask_destination_of(cluster, repl_state, &h.task_id, &h.dest, &h.ranges, why) {
                Asked::Taken => {
                    let handed = cluster.hand_over_slots(slots_of(&h.ranges), h.dest);
                    // Not waited for: the hold on writes ends now, and the
                    // record stays until a save has the outcome.
                    let saved = match cluster.save_to_disk() {
                        Ok(()) => true,
                        Err(e) => {
                            log_warn!(
                                "Cluster: Could not save the cluster config after handing slots \
                                 {} over ({e}): the handover stays recorded until it is saved",
                                ranges_text(&h.ranges)
                            );
                            false
                        }
                    };
                    drop_lost_slots(cluster, handed);
                    return (
                        "the destination took them over; their keys here are deleted".into(),
                        saved,
                    );
                }
                Asked::NotTaken => {
                    return (
                        "the destination did not take them over; they stay".into(),
                        true,
                    );
                }
                Asked::Unsure(why) => why,
            };
        if cluster.slot_owner(first) != Some(me) {
            continue;
        }
        let failed = cluster
            .nodes
            .read()
            .get(&h.dest)
            .is_none_or(|n| n.flags.contains(super::NodeFlags::FAIL));
        if failed && !cluster.destination_may_fail_over(h.dest, &mut watch) {
            claim_back(cluster, &h.ranges);
            return (
                format!(
                    "the destination has failed, and they are claimed here again at epoch {}",
                    cluster.current_epoch()
                ),
                true,
            );
        }
        if logged.elapsed() >= LOG_HELD_EVERY {
            logged = Instant::now();
            log_warn!(
                "Cluster: Writes are held: it is not known yet whether {} took slots {} over \
                 ({unsure})",
                super::node_id_str(&h.dest),
                ranges_text(&h.ranges)
            );
        }
        std::thread::sleep(ASK_AGAIN);
    }
}

// ── Destination ──────────────────────────────────────────────────────────────

/// `CLUSTER MIGRATION IMPORT`: start importing `ranges`. Returns the task id.
pub fn start_import(env: Env, ranges: Ranges) -> Result<String, String> {
    let cluster = &env.cluster;
    if !cluster.enabled {
        return Err("This instance has cluster support disabled".into());
    }
    if cluster.my_master_id().is_some() {
        return Err("slots can only be imported by a master".into());
    }
    let source = single_owner(cluster, &ranges)?;
    // The keys an import into this node's old master brought of these slots
    // go first: kept beside what this one brings, those the source deleted
    // since would be back (#741).
    super::followed_imports::refuse_while_cleaning(cluster, &ranges)?;
    let id = super::node_id_str(&super::generate_node_id()).to_string();
    env.registry().add_unless(
        Task {
            id: id.clone(),
            ranges: ranges.clone(),
            source,
            dest: cluster.myself(),
            operation: Operation::Import,
            state: TaskState::InProgress,
            last_error: String::new(),
            retries: 0,
            create_time_ms: now_ms(),
            start_time_ms: 0,
            end_time_ms: 0,
            write_pause_ms: 0,
            capture_pause_ms: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            last_activity_ms: Arc::new(AtomicU64::new(now_ms())),
            attempt_failed: Arc::new(AtomicBool::new(false)),
            attempt_floor: Arc::new(AtomicU64::new(0)),
            taking_over: false,
            takeover_refused: String::new(),
            takeover_refusals: 0,
            ended_at: None,
            held_before: Arc::default(),
        },
        || no_legacy_migration(cluster, &ranges),
    )?;

    save_imports(cluster);
    let task_id = id.clone();
    let thread_env = env.clone();
    let spawned = std::thread::Builder::new()
        .name("kividb-slot-import".into())
        .spawn_released(move || run_import(thread_env, task_id));
    if let Err(e) = spawned {
        env.registry()
            .finish(&id, TaskState::Failed, Some(e.to_string()));
        save_imports(&env.cluster);
        return Err(format!("could not start the import thread: {e}"));
    }
    Ok(id)
}

/// The one node that owns every slot in `ranges`, which must not be us.
fn single_owner(cluster: &ClusterState, ranges: &[(u16, u16)]) -> Result<NodeId, String> {
    let me = cluster.myself();
    let mut owner: Option<NodeId> = None;
    for slot in slots_of(ranges) {
        match cluster.slot_owner(slot) {
            None => return Err(format!("slot {slot} is not assigned to any node")),
            Some(id) if id == me => return Err(format!("I already own slot {slot}")),
            Some(id) => match owner {
                None => owner = Some(id),
                Some(first) if first != id => {
                    return Err("the slots are owned by more than one node; import each \
                                owner's slots separately"
                        .into());
                }
                Some(_) => {}
            },
        }
    }
    owner.ok_or_else(|| "no slots given".to_string())
}

/// Refused if one of `ranges` is in a legacy migration here (`CLUSTER
/// SETSLOT IMPORTING` or `MIGRATING`), on either side of an atomic one
/// (#755). An import counts the keys it did not find here when it began as
/// brought by it, and deletes them if it does not complete: those `MIGRATE`
/// or `ASKING` clients write meanwhile would go too, and may be the only
/// copy. Redis refuses it too, on either side. Asked with the tasks locked
/// ([`Registry::add_unless`]): `SETSLOT` changes no slot's state meanwhile.
/// The reply is Redis's, word for word; which slot, and its state, go to
/// the log.
fn no_legacy_migration(cluster: &ClusterState, ranges: &[(u16, u16)]) -> Result<(), String> {
    let found = {
        let migrations = cluster.migrations.read();
        slots_of(ranges).find_map(|slot| {
            let state = match migrations.get(&slot)? {
                MigrationState::Importing { .. } => "IMPORTING",
                MigrationState::Migrating { .. } => "MIGRATING",
            };
            Some((slot, state))
        })
    };
    let Some((slot, state)) = found else {
        return Ok(());
    };
    log_warn!(
        "Cluster: atomic slot migration refused: slot {slot} is in {state} state (CLUSTER SETSLOT); \
         finish that migration, or clear it with CLUSTER SETSLOT {slot} STABLE"
    );
    Err(LEGACY_MIGRATION_REFUSED.into())
}

/// Redis's reply to an atomic slot migration of a slot in a legacy one.
const LEGACY_MIGRATION_REFUSED: &str =
    "all slot states must be STABLE to start a slot migration task.";

// ── Imports under way, on disk ───────────────────────────────────────────────
//
// The keys an import has received are a copy: the source keeps serving the
// slots, and deletes its own copy only once this node has taken them over.
// If this node goes down first, the task (kept in memory) is gone, and so is
// anything that would remove the partial copy: it would stay, unreachable
// (-MOVED), in DBSIZE, KEYS and snapshots, and come back to life if the slots
// were ever given to this node (#108). So the ranges of the imports under way
// are kept in a file next to the cluster config, and at startup the keys in
// those of them this node does not own are deleted.
//
// Only the atomic import's: keys moved here by MIGRATE (key by key) were
// deleted at the source as they left, and are the only copy. Those Redis
// keeps, and so does this.
//
// Nor the keys this node held of a slot before the import: orphans, of
// which the owner may have no copy (#517, #745). Their names are not kept on
// disk, so a slot that had any is written down after the word `keep`, and
// at startup all its keys are left, the import's with them: `CLUSTER
// ORPHANSLOTS` lists them, and `CLUSTER DROPORPHANS` deletes those the
// owner has. Until the keys held are noted, every slot of the import is
// one to keep: the source has not been asked for anything yet. An earlier
// version reads such a line as no import at all, and leaves its keys too.

/// `<cluster-config-file>.imports`.
fn imports_path(cluster: &ClusterState) -> Option<std::path::PathBuf> {
    cluster.config_path.as_ref().map(|p| {
        let mut name = p.as_os_str().to_owned();
        name.push(".imports");
        std::path::PathBuf::from(name)
    })
}

/// Write down the ranges of the imports under way (none: remove the file).
///
/// One writer at a time, from the look at the tasks to the rename: the
/// import threads, `CLUSTER MIGRATION IMPORT` and a `TAKEOVER` each write
/// the file, and a look taken before another task changed, written after
/// it, would put back what it replaced (a slot's `keep` lost, its keys
/// deleted at the next startup), as two writes of the temporary file at
/// once could leave half a line. The file is on disk before it replaces
/// the old one.
///
/// And tell this node's replicas, in the same order, which imports are
/// under way: see [`super::followed_imports`] (#741).
pub(super) fn save_imports(cluster: &ClusterState) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock();
    let under_way = imports_under_way(cluster);
    super::followed_imports::send_markers(cluster, &under_way);
    let Some(path) = imports_path(cluster) else {
        return;
    };
    let lines: Vec<String> = under_way
        .iter()
        .map(|(id, ranges, kept)| {
            // Not noted yet: every key is one this node had.
            let keep = kept.clone().unwrap_or_else(|| ranges.clone());
            if keep.is_empty() {
                format!("{id} {}", ranges_text(ranges))
            } else {
                format!("{id} {} keep {}", ranges_text(ranges), ranges_text(&keep))
            }
        })
        .collect();
    let written = if lines.is_empty() {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        write_synced(&tmp, (lines.join("\n") + "\n").as_bytes())
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map(|()| {
                // The rename too, where the system allows it.
                crate::cluster::persist::sync_side_file_dir(&path);
            })
    };
    if let Err(e) = written {
        log_warn!(
            "Cluster: Could not record the imports under way in {}: {e}",
            path.display()
        );
    }
}

/// The imports into this node under way: per import its id, its slots, and
/// those of them it held keys of before it began, `None` while it has not
/// looked (the source has been asked for nothing yet).
fn imports_under_way(cluster: &ClusterState) -> Vec<(String, Ranges, Option<Ranges>)> {
    cluster
        .slot_migrations
        .all()
        .iter()
        .filter(|t| t.operation == Operation::Import && t.state == TaskState::InProgress)
        .map(|t| {
            let kept = match t.held() {
                Held::NotYet => None,
                Held::Noted(held) => Some(slot_runs(held.slots.iter().copied())),
                // The task ended since the look: all kept meanwhile.
                Held::Released => Some(t.ranges.clone()),
            };
            (t.id.clone(), t.ranges.clone(), kept)
        })
        .collect()
}

/// `bytes` written to a new `path`, and on disk.
fn write_synced(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// One line of the imports file: the import's ranges, and those of its
/// slots whose keys are all to be kept (see above). `None` if it is not one.
fn parse_import_line(line: &str) -> Option<(Ranges, Ranges)> {
    fn ranges_of(words: &[&str]) -> Option<Ranges> {
        let parts: Vec<&[u8]> = words
            .iter()
            .flat_map(|r| r.split('-'))
            .map(str::as_bytes)
            .collect();
        parse_ranges(&parts).ok()
    }
    let words: Vec<&str> = line.split_whitespace().skip(1).collect();
    match words.iter().position(|&w| w == "keep") {
        None => Some((ranges_of(&words)?, Vec::new())),
        Some(at) => Some((ranges_of(&words[..at])?, ranges_of(&words[at + 1..])?)),
    }
}

/// At startup: delete the keys of the imports that were under way when this
/// node went down, in the slots it does not own (#108), but for the slots
/// it held keys of before the import (#745). Then forget them.
pub(crate) fn drop_unfinished_imports(cluster: &ClusterState) {
    let Some(path) = imports_path(cluster) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let me = cluster.myself();
    let mut cut_short: Vec<u16> = Vec::new();
    let mut kept: Vec<u16> = Vec::new();
    for line in text.lines() {
        // A line it cannot read is left: its keys stay.
        let Some((ranges, keep)) = parse_import_line(line) else {
            continue;
        };
        let slots = cluster.slots.read();
        for slot in slots_of(&ranges).filter(|&s| slots[s as usize] != Some(me)) {
            if in_ranges(&keep, slot) {
                kept.push(slot);
            } else {
                cut_short.push(slot);
            }
        }
    }
    kept.sort_unstable();
    kept.dedup();
    cut_short.sort_unstable();
    cut_short.dedup();
    cut_short.retain(|slot| kept.binary_search(slot).is_err());
    if !kept.is_empty() {
        log_warn!(
            "Cluster: {} slot(s) were being imported when this node stopped, of which it \
             held keys before the import: all their keys are left, as they may be the only \
             copy. CLUSTER ORPHANSLOTS lists them, and CLUSTER DROPORPHANS deletes those \
             their owner has",
            kept.len()
        );
    }
    if !cut_short.is_empty() {
        log_info!(
            "Cluster: {} slot(s) were being imported when this node stopped; \
             deleting what had arrived of them",
            cut_short.len()
        );
        drop_lost_slots(cluster, cut_short);
    }
    let _ = std::fs::remove_file(&path);
}

fn run_import(env: Env, task_id: String) {
    let registry = env.registry();
    loop {
        let Some(task) = registry.get(&task_id) else {
            return;
        };
        if task.state != TaskState::InProgress {
            return;
        }
        if task.taking_over {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        if task.cancel.load(Ordering::Relaxed) {
            if !registry.give_up_attempt(&task_id) {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            delete_unowned(&env, &task);
            registry.finish(&task_id, TaskState::Canceled, None);
            save_imports(&env.cluster);
            return;
        }
        // A replica of this node took its slots over: it is no destination.
        // What arrived is its new master's to keep or drop.
        if env.cluster.my_master_id().is_some() {
            registry.finish(
                &task_id,
                TaskState::Failed,
                Some("this node has become a replica".into()),
            );
            save_imports(&env.cluster);
            return;
        }

        // The owner may have changed since the last attempt (a failover).
        let source = match single_owner(&env.cluster, &task.ranges) {
            Ok(source) => source,
            Err(error) => {
                // Including: the slots are ours already. Either way there is
                // nothing left to import.
                registry.finish(&task_id, TaskState::Failed, Some(error));
                save_imports(&env.cluster);
                return;
            }
        };
        // A TAKEOVER of an earlier attempt that is still on its way is
        // refused: its connection was made before this one was asked for.
        task.attempt_floor
            .store(crate::client_registry::next_client_id(), Ordering::SeqCst);
        task.attempt_failed.store(false, Ordering::SeqCst);
        task.last_activity_ms.store(now_ms(), Ordering::Relaxed);
        registry.update(&task_id, |t| {
            t.source = source;
            t.start_time_ms = now_ms();
            t.taking_over = false;
        });

        // The keys this node still had of these slots, if a deletion of
        // them is under way, go first: it would keep those it had not
        // reached beside the ones the import brings (#353). Then the slots
        // have come here, before the source is asked to send anything: a
        // deletion of their keys begun before leaves them, and every key the
        // import writes. On its own thread: never in a transaction.
        // Not from a source a replica of which may be taking the slots over
        // (#516): its TAKEOVER would be refused, and it would stream them
        // again and again for nothing.
        let mut probe = task.clone();
        probe.source = source;
        let outcome = match source_still_owns(&env.cluster, &probe) {
            Err(why) => Some(format!("the source was not asked to start: {why}")),
            Ok(()) => {
                let slots: Vec<u16> = slots_of(&task.ranges).collect();
                let _ = delete_before_coming(&env, &slots, "an atomic import", Some(&task.id));
                env.cluster.slot_deletions.came_here(slots);
                // The keys left are this node's from before the import:
                // noted at the first attempt, before the source is asked
                // for any, and kept if the import does not complete (#745).
                // Not again later: an earlier attempt may have left some of
                // its own.
                if matches!(task.held(), Held::NotYet) {
                    let held = HeldBefore::note(&env.store, &task.ranges);
                    if held.whole {
                        log_warn!(
                            "Cluster: this node holds more than {HELD_BEFORE_MAX_KEYS} key(s), \
                             or {} MiB of names, of {} of the slots it is to import ({}): too \
                             many to note; if the import does not complete, every key of those \
                             slots is kept, what it brought too (CLUSTER DROPORPHANS deletes \
                             those the owner has)",
                            HELD_BEFORE_MAX_BYTES >> 20,
                            held.slots.len(),
                            ranges_text(&task.ranges)
                        );
                    } else if !held.slots.is_empty() {
                        log_info!(
                            "Cluster: this node holds {} key(s) of {} of the slots it is to \
                             import ({}); kept if the import does not complete",
                            held.keys.len(),
                            held.slots.len(),
                            ranges_text(&task.ranges)
                        );
                    }
                    {
                        // Not once the task has ended meanwhile.
                        let mut slot = task.held_before.lock();
                        if matches!(*slot, Held::NotYet) {
                            *slot = Held::Noted(Arc::new(held));
                        }
                    }
                    // Tests: killed here, its replicas were never told it
                    // looked (#741).
                    crate::aof::failpoint("import-noting");
                    save_imports(&env.cluster);
                    // Tests: killed here, its replicas know what it held,
                    // and nothing has arrived.
                    crate::aof::failpoint("import-noted");
                }
                import_attempt(&env, &task, source)
            }
        };
        let refusals = match outcome {
            // Taken over, canceled, or otherwise finished by a handler.
            None => return,
            Some(error) => {
                log_warn!(
                    "Cluster: Import of slots {}: this attempt is given up: {error}",
                    ranges_text(&task.ranges)
                );
                // Given up first (a `TAKEOVER` of it is refused from here),
                // or, while one is under way, its outcome waited for.
                while !registry.give_up_attempt(&task_id) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                if registry
                    .get(&task_id)
                    .is_none_or(|t| t.state != TaskState::InProgress)
                {
                    return;
                }
                delete_unowned(&env, &task);
                let mut refusals = 0;
                registry.update(&task_id, |t| {
                    t.last_error = error;
                    t.retries += 1;
                    refusals = t.takeover_refusals;
                });
                refusals
            }
        };
        // Try again shortly, unless asked to stop meanwhile: later each time
        // this node refused the takeover in a row, so that a replica that is
        // slow to catch up does not have the source pause its writes, and
        // the slots streamed, again and again.
        let delay = retry_delay(refusals);
        if refusals > 0 {
            log_warn!(
                "Cluster: Import of slots {}: trying again in {} ms ({} takeover(s) refused in \
                 a row, the last: {})",
                ranges_text(&task.ranges),
                delay.as_millis(),
                refusals,
                registry
                    .get(&task_id)
                    .map(|t| t.takeover_refused)
                    .unwrap_or_default()
            );
        }
        let retry_at = Instant::now() + delay;
        while Instant::now() < retry_at && !task.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// See [`Registry::attempt_check`].
enum AttemptCheck {
    /// The task has ended (completed, canceled, failed) or is gone.
    Ended,
    /// A takeover is under way: wait for its outcome.
    TakingOver,
    Canceled,
    /// Given up, by the source or for its silence: why.
    GivenUp(String),
    Go,
}

/// How long an import waits before its next attempt, after `refusals`
/// takeovers refused in a row: [`RETRY_DELAY`] after none or one, doubled
/// for each further one, at most [`RETRY_DELAY_MAX`].
fn retry_delay(refusals: u32) -> Duration {
    RETRY_DELAY
        .saturating_mul(1u32 << refusals.saturating_sub(1).min(16))
        .min(RETRY_DELAY_MAX)
}

/// One attempt at an import. `None` when the task has finished (completed or
/// canceled); otherwise why the attempt failed.
fn import_attempt(env: &Env, task: &Task, source: NodeId) -> Option<String> {
    let registry = env.registry();
    let mut start: Vec<Vec<u8>> = vec![
        b"CLUSTER".to_vec(),
        b"SYNCSLOTS".to_vec(),
        b"START".to_vec(),
        task.id.as_bytes().to_vec(),
        super::node_id_str(&env.cluster.myself())
            .as_bytes()
            .to_vec(),
    ];
    for (a, b) in &task.ranges {
        start.push(a.to_string().into_bytes());
        start.push(b.to_string().into_bytes());
    }
    let started = Peer::connect(env, &source)
        .and_then(|mut peer| peer.call(&crate::resp::write::encode_resp_command(&start)));
    if let Err(error) = started {
        return Some(format!("the source refused to start: {error}"));
    }

    loop {
        std::thread::sleep(Duration::from_millis(20));
        // One look, with the tasks locked. A takeover under way decides: a
        // cancel, the source's silence or its giving the attempt up are
        // acted on once it has been refused, and are moot once it has
        // taken the slots (the import completed).
        match registry.attempt_check(&task.id, source_silence_limit()) {
            AttemptCheck::Ended => return None,
            AttemptCheck::TakingOver => continue,
            AttemptCheck::GivenUp(why) => return Some(why),
            AttemptCheck::Canceled | AttemptCheck::Go => {}
        }
        if task.cancel.load(Ordering::Relaxed) {
            // Stop the source too; it would otherwise keep sending.
            if let Ok(mut peer) = Peer::connect(env, &source) {
                let _ = peer.call(&command(&[
                    b"CLUSTER",
                    b"SYNCSLOTS",
                    b"CANCEL",
                    task.id.as_bytes(),
                ]));
            }
            if !registry.give_up_attempt(&task.id) {
                continue;
            }
            delete_unowned(env, task);
            registry.update(&task.id, |t| t.takeover_refusals = 0);
            registry.finish(&task.id, TaskState::Canceled, None);
            save_imports(&env.cluster);
            return None;
        }
    }
}

/// Discard the keys of an import that did not complete — but never the keys
/// this node held of its slots before it (#745), nor the keys of slots this
/// node has come to own or imports otherwise, nor any on a node that has
/// become a replica, whose keys are its master's (see [`OwnDataset`]).
///
/// The keys held before are orphans: of a slot this node lost, or that its
/// old master handed over (#517). They may be the only copy, and stay:
/// `CLUSTER DROPORPHANS` deletes those their owner has. A key of the same
/// name the import wrote over stays too, as the source sent it. A slot that
/// had none has all its keys deleted, as before; one that had some is
/// cleaned key by key, as a confirmed deletion (`DeleteRun::begin_as`): a
/// command that gives this node the slot meanwhile leaves the keys, as it
/// does those of a `CLUSTER DROPORPHANS`, instead of deleting them all: the
/// keys the import brought that the deletion had not reached by then stay,
/// live data of the slot, as the source sent them. Too many keys held to
/// note ([`HeldBefore::whole`]): every key of the slots that had any stays,
/// as after a restart part way, for `CLUSTER DROPORPHANS`.
fn delete_unowned(env: &Env, task: &Task) {
    if env.cluster.my_master_id().is_some() {
        return;
    }
    let Some(own) = OwnDataset::now(&env.repl_state) else {
        return;
    };
    // Not noted: the source was never asked to send anything, and every key
    // this node has of the slots is one it had.
    let Held::Noted(held) = task.held() else {
        return;
    };
    let (keep, all): (Vec<u16>, Vec<u16>) =
        slots_of(&task.ranges).partition(|&slot| held.has_slot(slot));
    if held.whole && !keep.is_empty() {
        log_warn!(
            "Cluster: an import that did not complete: kept every key of {} slot(s) of it \
             ({}), what it brought too: this node held too many of them before it to note; \
             CLUSTER ORPHANSLOTS lists them, and CLUSTER DROPORPHANS deletes those the owner has",
            keep.len(),
            ranges_text(&task.ranges)
        );
    }
    let keep = if held.whole { Vec::new() } else { keep };
    if !all.is_empty() {
        let mut run = DeleteRun::begin(&env.cluster, all, Some(&task.id));
        if run.deletes_any() {
            let deleted = delete_keys(
                &env.store,
                &env.repl_state,
                &env.hub_tx,
                &mut run,
                own,
                || {},
                || {},
            );
            log_deletion("an import that did not complete", &deleted);
        }
    }
    if !keep.is_empty() {
        let mut run = DeleteRun::begin_as(&env.cluster, keep, Some(&task.id), true);
        if !run.deletes_any() {
            return;
        }
        let mut brought = |chunk: &[crate::store::Key]| -> Result<Vec<bool>, String> {
            Ok(chunk.iter().map(|k| !held.keys.contains(k)).collect())
        };
        let deleted = delete_keys_confirmed(
            &env.store,
            &env.repl_state,
            &env.hub_tx,
            &mut run,
            own,
            || {},
            || {},
            Some(&mut brought),
        );
        log_deletion("an import that did not complete", &deleted);
        log_info!(
            "Cluster: an import that did not complete: deleted {} key(s) it brought, and \
             kept {} this node held before it, in {} slot(s) ({})",
            deleted.removed,
            deleted.kept,
            held.slots.len(),
            ranges_text(&task.ranges)
        );
    }
}

/// `CLUSTER SYNCSLOTS APPLY`, on the destination, from client `client_id`:
/// is this task expecting data on that connection? Only from the current
/// attempt's source, which connected after it was asked to start (see
/// [`Task::attempt_floor`]), and not once the attempt is given up. The
/// stream of an earlier attempt's source, a demoted one, still sending,
/// used to land in the next attempt: pushes applied twice, an old value
/// over a newer acknowledged one (#516).
pub fn accept_apply(cluster: &ClusterState, task_id: &str, client_id: u64) -> Result<(), String> {
    match cluster.slot_migrations.get(task_id) {
        Some(task)
            if task.operation == Operation::Import
                && task.state == TaskState::InProgress
                && !task.cancel.load(Ordering::Relaxed)
                && !task.attempt_failed.load(Ordering::SeqCst)
                && client_id > task.attempt_floor.load(Ordering::SeqCst) =>
        {
            task.last_activity_ms.store(now_ms(), Ordering::Relaxed);
            Ok(())
        }
        _ => Err("no such import in progress".into()),
    }
}

/// Whether `request`, still arriving from client `client_id`, is data of an
/// import under way here: a `CLUSTER SYNCSLOTS APPLY` of its task, from the
/// attempt's source ([`accept_apply`]). A write the source took, or a key it
/// holds, is not held to this node's `client-query-buffer-limit`.
pub fn is_import_data(cluster: &ClusterState, request: &[u8], client_id: u64) -> bool {
    crate::resp::parse::first_arguments(request, 4)
        .is_some_and(|start| applies_to_import(cluster, &start, client_id))
}

/// [`is_import_data`] of a command that has arrived.
pub fn applies_to_import(cluster: &ClusterState, cmd: &[&[u8]], client_id: u64) -> bool {
    let [name, sub, action, task, ..] = cmd else {
        return false;
    };
    cluster.enabled
        && name.eq_ignore_ascii_case(b"CLUSTER")
        && sub.eq_ignore_ascii_case(b"SYNCSLOTS")
        && action.eq_ignore_ascii_case(b"APPLY")
        && std::str::from_utf8(task)
            .is_ok_and(|task| accept_apply(cluster, task, client_id).is_ok())
}

/// `CLUSTER SYNCSLOTS TAKEOVER`, on the destination, from client
/// `client_id`: everything has arrived; take ownership of the slots. It
/// waits (for the AOF, for this node's replicas, for the saves) for at most
/// half of `pause_ms`, the handoff's write pause: on a thread that may
/// block, holding no gate or lock. On an io_uring worker the command is run
/// on a thread of its own (`deferred::run_elsewhere`), and on Tokio off the
/// runtime, so that only the connection that sent it waits.
pub fn take_over(
    cluster: &ClusterState,
    task_id: &str,
    client_id: u64,
    pause_ms: u64,
    source_epoch: Option<u64>,
) -> Result<(), String> {
    if let Some(delay) = test_failpoint(&TEST_TAKEOVER_DELAY) {
        log_warn!("Cluster: (test) TAKEOVER waits {delay:?} before it takes the slots");
        test_sleep(delay);
    }
    // The reply, and the claim the bus would carry, are not to reach the
    // source in time: the bus is muted before the slots are taken.
    let lost = test_failpoint(&TEST_TAKEOVER_LOST);
    if lost.is_some() {
        super::bus::heartbeat::set_test_bus_muted(true);
    }
    let deadline = Instant::now() + takeover_wait(pause_ms);
    let result =
        off_the_runtime(|| take_over_now(cluster, task_id, client_id, deadline, source_epoch));
    if let Some(delay) = lost {
        log_warn!("Cluster: (test) the TAKEOVER's reply and claim are held back {delay:?}");
        test_sleep(delay);
        super::bus::heartbeat::set_test_bus_muted(false);
    }
    if let Some(delay) = test_failpoint(&TEST_TAKEOVER_REPLY_DELAY) {
        log_warn!("Cluster: (test) the TAKEOVER's reply is held back {delay:?}, its claim is not");
        test_sleep(delay);
    }
    result
}

/// How long a takeover waits for the AOF and this node's replicas: half the
/// source's write pause (`pause_ms`), and no more than [`TAKEOVER_WAIT_MAX`],
/// so that each attempt holds the source's writes briefly; a replica that is
/// further behind than that is waited for over the next attempts, later
/// each time ([`retry_delay`]).
fn takeover_wait(pause_ms: u64) -> Duration {
    Duration::from_millis(pause_ms / 2)
        .min(TAKEOVER_WAIT_MAX)
        .max(Duration::from_millis(100))
}

/// [`take_over`], waiting until `deadline` at most.
fn take_over_now(
    cluster: &ClusterState,
    task_id: &str,
    client_id: u64,
    deadline: Instant,
    source_epoch: Option<u64>,
) -> Result<(), String> {
    // Refused if the source has given this attempt up meanwhile: it has
    // been told that the slots stay with it, and takes writes again.
    let task = match cluster.slot_migrations.begin_takeover(task_id, client_id) {
        Ok(task) => task,
        Err(why) => {
            log_warn!("Cluster: Not taking over the slots of import {task_id}: {why}");
            return Err(why);
        }
    };
    // However this ends, the takeover is no longer under way afterwards:
    // also if the code below unwinds, so that the import's thread, the
    // source's fence and its paused writes are not held for good.
    struct Underway<'a>(&'a Registry, &'a str);
    impl Drop for Underway<'_> {
        fn drop(&mut self) {
            self.0.takeover_undone(self.1);
        }
    }
    let _underway = Underway(&cluster.slot_migrations, task_id);
    // Only from the master of the slots, as this node sees it (#516). From
    // here a vote for a replica of the source is refused (`fence_imports`).
    let not_from_the_source = |why: String| {
        task.attempt_failed.store(true, Ordering::SeqCst);
        cluster.slot_migrations.takeover_undone(task_id);
        cluster
            .slot_migrations
            .update(task_id, |t| t.last_error = why.clone());
        log_warn!(
            "Cluster: Not taking slots {} over from {}: {why}",
            ranges_text(&task.ranges),
            super::node_id_str(&task.source)
        );
        Err(why)
    };
    if let Err(why) = source_still_owns(cluster, &task) {
        return not_from_the_source(why);
    }
    // The source keeps client writes paused until it knows how this ends.
    let started = Instant::now();
    // Not taken over: the slots stay with the source, which keeps serving
    // them, and the handoff is tried again (`run_import`), later after each
    // refusal in a row (`counted`; a cancel is no refusal).
    let not_yet = |why: &str, counted: bool| {
        cluster.slot_migrations.update(task_id, |t| {
            t.taking_over = false;
            t.last_error = why.to_string();
            if counted {
                t.takeover_refused = why.to_string();
                t.takeover_refusals = t.takeover_refusals.saturating_add(1);
            }
        });
        log_warn!(
            "Cluster: Not taking slots {} over from {}: {why}; they stay with it",
            ranges_text(&task.ranges),
            super::node_id_str(&task.source)
        );
        Err(why.to_string())
    };
    // What arrived is in the AOF as a write acknowledged here would be (in
    // the file, and synced under `appendfsync always`) before the source is
    // told: it deletes its copy then, and nothing waits for these records
    // otherwise.
    if !crate::aof::written_blocking(deadline) {
        return not_yet("what arrived is not in the AOF in time", true);
    }
    // Not while slots handed over from this node may not be known as moved
    // everywhere: the epoch taken below would be this node's
    // (`ClusterState::epoch_may_change`).
    if let Err(why) = cluster.epoch_may_change() {
        return not_yet(&why, true);
    }
    // The config epoch the slots are taken at, chosen now: this node's
    // replicas are told, in the stream, after the last record of what
    // arrived, that it has all arrived for a takeover at this epoch
    // (`ARRIVED`, see `followed_imports::encode_arrived`). A replica that has
    // read that marker holds every key of the slots, whatever becomes of
    // its link afterwards. Should the slots be taken at this epoch, a vote's
    // `UPDATE` may give it them (see `ClusterState::master_claims_arrived`);
    // should this attempt be refused, a later takeover of them is at a newer
    // epoch, which the marker does not stand for.
    //
    // Above the source's config epoch, which its `TAKEOVER` says (this node
    // may not have heard yet of a new epoch the source took just before the
    // migration began): the source takes no new one while it hands the
    // slots over, nor for a few heartbeats after
    // (`ClusterState::epoch_may_change`). A source of an earlier release
    // does not say: what this node knows of it, then.
    if let Some(source_epoch) = source_epoch {
        cluster.observe_epoch(source_epoch);
    }
    let epoch = cluster.bump_epoch();
    // Saved before the marker goes out (synced as every save of the cluster
    // config is): restarted, this node takes a newer epoch for the next
    // attempt, which a replica that kept this attempt's marker does not take
    // for this one's.
    if let Err(e) = cluster.save_epoch_to_disk() {
        return not_yet(
            &format!("could not save the config epoch taken for the takeover: {e}"),
            false,
        );
    }
    if let Some(hooks) = cluster.hooks.get() {
        hooks
            .replica_starter
            .repl_state
            .send_slot_marker(super::followed_imports::encode_arrived(epoch, &task.ranges));
    }
    // And on this node's replicas, as the cluster knows them: every one
    // that is not marked failed has a link to this node that has
    // acknowledged what arrived, and so has every one marked failed whose
    // link is up. A link stands for a replica by the node id it gave
    // (`REPLCONF node-id`), or, from a replica that gives none (1.2), by its
    // address (`replication::links_of_replica`). A replica in a full sync,
    // or with its link down, is waited for within the bound, and the
    // takeover refused otherwise: tried again later, each time later, until
    // it has caught up or is marked failed. Other links (not one of this
    // node's replicas as the cluster knows them) neither count nor hold the
    // takeover up. So every replica attached when the slots are taken holds
    // their keys, and is then told the claim in the stream (`TAKEN`, see
    // `take_over_slots`) ahead of every write to them.
    if let Some(hooks) = cluster.hooks.get() {
        let me = cluster.myself();
        let (required, if_attached): (Vec<_>, Vec<_>) = cluster
            .nodes
            .read()
            .values()
            .filter(|n| n.master_id == Some(me) && n.flags.contains(super::NodeFlags::REPLICA))
            .map(|n| {
                let mut ips = vec![n.ip.clone()];
                for ip in [&n.client_ips.v4, &n.client_ips.v6] {
                    if !ip.is_empty() {
                        ips.push(ip.clone());
                    }
                }
                let ports: Vec<u16> = [n.client_port, n.announced_client_port]
                    .into_iter()
                    .filter(|p| *p != 0)
                    .collect();
                (
                    !n.flags.contains(super::NodeFlags::FAIL),
                    crate::replication::ReplicaWanted {
                        node_id: super::node_id_str(&n.id).to_string(),
                        ips,
                        ports,
                    },
                )
            })
            .partition(|(not_failed, _)| *not_failed);
        let required: Vec<crate::replication::ReplicaWanted> =
            required.into_iter().map(|(_, r)| r).collect();
        let if_attached: Vec<crate::replication::ReplicaWanted> =
            if_attached.into_iter().map(|(_, r)| r).collect();
        log_info!(
            "Cluster: Taking slots {} over once the AOF and {} replica(s) have what arrived",
            ranges_text(&task.ranges),
            required.len()
        );
        if let Err(behind) = hooks.replica_starter.repl_state.replicas_have_all_blocking(
            &required,
            &if_attached,
            deadline,
        ) {
            let wanted = required.iter().chain(if_attached.iter()).nth(behind.index);
            let id = wanted.map(|w| w.node_id.as_str()).unwrap_or("?");
            if behind.linked == Some(false)
                && let Some(w) = wanted
            {
                // As a replica behind NAT, or linking from an address the
                // cluster does not have for it, would show it.
                log_warn!(
                    "Cluster: no replication link to this node is from replica {id}: none gave \
                     its node id, and none comes from its addresses (IPs {}, ports {}); links \
                     are attached from: {}",
                    w.ips.join(", "),
                    w.ports
                        .iter()
                        .map(|p| p.to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                    if behind.attached_from.is_empty() {
                        "none".to_string()
                    } else {
                        behind.attached_from.join(", ")
                    }
                );
            }
            let at = wanted
                .and_then(|w| w.ips.first().zip(w.ports.first()))
                .map(|(ip, port)| crate::config::host_port(ip, *port))
                .unwrap_or_default();
            return not_yet(
                &format!(
                    "this node's replica {id} at {at} has not acknowledged what arrived in time"
                ),
                true,
            );
        }
    }
    // Tests: held here, its replicas having acknowledged what arrived, before
    // the slots are taken.
    crate::aof::failpoint_noting("takeover-acknowledged", task_id);
    // The source may have changed meanwhile.
    if let Err(why) = source_still_owns(cluster, &task) {
        return not_from_the_source(why);
    }
    // And the import: still on, not canceled, not given up, and this node
    // not shutting down. From here the takeover stands (`may_take_now`).
    if let Err((why, canceled)) = cluster.slot_migrations.may_take_now(task_id) {
        return not_yet(&why, !canceled);
    }
    // Saved before the source is told: it deletes its copy when told, and a
    // restart of this node with the slots not in its config would delete
    // this one (#108). Not saved, not taken over: the slots stay with the
    // source, which keeps serving them. They are taken only once saved, so
    // there is nothing to give back: no write was served to them here, and
    // no claim of them went out (#337). Under `appendfsync always` the save
    // is synced before the slots are taken: a write to them acknowledged
    // here is on disk, and so is this node's claim of them. Otherwise the
    // sync follows on another thread.
    let take = || cluster.take_over_imported_slots(slots_of(&task.ranges), epoch);
    let taken = if crate::aof::syncs_before_acks() {
        take()
    } else {
        super::persist::with_deferred_sync(take)
    };
    if let Err(e) = taken {
        // Another node's config epoch came up to the one taken above, or a
        // handover away from this node began meanwhile: tried again, at a
        // new epoch, and a new `ARRIVED`.
        if let Some(over) = e
            .get_ref()
            .and_then(|e| e.downcast_ref::<super::EpochOvertaken>())
        {
            return not_yet(&over.to_string(), true);
        }
        if let Some(why) = e
            .get_ref()
            .and_then(|e| e.downcast_ref::<super::HandingOver>())
        {
            return not_yet(&why.0, true);
        }
        cluster.slot_migrations.takeover_undone(task_id);
        log_warn!(
            "Cluster: Could not save the cluster config while taking over slots {} ({e}); \
             leaving them with {}",
            ranges_text(&task.ranges),
            super::node_id_str(&task.source)
        );
        return Err(format!("could not save the cluster config: {e}"));
    }
    cluster
        .slot_migrations
        .update(task_id, |t| t.takeover_refusals = 0);
    cluster
        .slot_migrations
        .finish(task_id, TaskState::Completed, None);
    save_imports(cluster);
    log_info!(
        "Cluster: Slots {} imported from {} (taken over in {} ms)",
        ranges_text(&task.ranges),
        super::node_id_str(&task.source),
        started.elapsed().as_millis()
    );
    Ok(())
}

/// Whether the source of `task` is still the master of its slots, in this
/// node's view, for the destination to take them over (#516). A replica of
/// the source that has taken them over, or is being elected to, serves
/// writes that the source never sent; taken over from the source, the slots
/// would lose them.
fn source_still_owns(cluster: &ClusterState, task: &Task) -> Result<(), String> {
    if cluster.my_master_id().is_some() {
        return Err("this node has become a replica".into());
    }
    let source = super::node_id_str(&task.source).to_string();
    let master = cluster.nodes.read().get(&task.source).is_some_and(|n| {
        n.flags.contains(super::NodeFlags::MASTER) && !n.flags.contains(super::NodeFlags::FAIL)
    });
    if !master {
        return Err(format!("the source {source} is no longer a master here"));
    }
    if let Some(slot) = slots_of(&task.ranges).find(|&s| cluster.slot_owner(s) != Some(task.source))
    {
        return Err(format!(
            "slot {slot} is no longer the source's here: a replica of it may have taken it over"
        ));
    }
    // For as long as the replica voted for can still win with this vote.
    let voted = cluster.last_vote_for.lock().get(&task.source).copied();
    if let Some(at) = voted
        && at.elapsed() < cluster.failover_window()
    {
        return Err(format!(
            "this node voted for a replica of the source {source} to take its slots over {} ms ago",
            at.elapsed().as_millis()
        ));
    }
    Ok(())
}

/// `CLUSTER SYNCSLOTS FAIL <task> <reason> [start end ...]`, on the
/// destination: the source gave the attempt up. `Ok` promises that this
/// node has not taken the slots (`ranges`, or the task's own) and that the
/// attempt will not take them; the error says they have been taken, or are
/// being taken. See [`Registry::fence`].
///
/// A source asks this when it does not know whether the slots were taken
/// over: the `TAKEOVER` went unanswered. It holds writes until it knows
/// (#278). A source of an earlier version did not send the ranges, nor
/// look at the answer.
///
/// `from`, the node that asks, if it says (a source of an earlier version
/// does not): the question is heeded only from the source of the current
/// attempt. An earlier attempt's, demoted since, would fence the attempt
/// from the new owner (#516).
pub fn source_failed(
    cluster: &ClusterState,
    task_id: &str,
    error: &str,
    ranges: &[(u16, u16)],
    from: Option<NodeId>,
) -> Result<(), String> {
    if let Some(from) = from
        && let Some(task) = cluster.slot_migrations.get(task_id)
        && task.operation == Operation::Import
        && task.source != from
    {
        return Err(format!(
            "{} is not the source of this import's current attempt",
            super::node_id_str(&from)
        ));
    }
    let ranges = match ranges {
        [] => cluster
            .slot_migrations
            .get(task_id)
            .map(|t| t.ranges)
            .unwrap_or_default(),
        given => given.to_vec(),
    };
    cluster.slot_migrations.fence(task_id, error, || {
        slots_of(&ranges).any(|slot| cluster.owns_slot(slot))
    })
}

// ── For the tests of a handoff whose TAKEOVER goes unanswered ────────────────

/// `KIVIDB_TEST_TAKEOVER_DELAY_MS`, never set otherwise: the first `TAKEOVER`
/// this node is sent waits this long before it takes the slots over, as on
/// a destination too busy to get to it in time.
static TEST_TAKEOVER_DELAY: (&str, AtomicBool) =
    ("KIVIDB_TEST_TAKEOVER_DELAY_MS", AtomicBool::new(false));

/// `KIVIDB_TEST_TAKEOVER_LOST_MS`, never set otherwise: the first `TAKEOVER`
/// this node is sent takes the slots over, and then for this long neither
/// its reply nor this node's claim goes out (its cluster bus is muted), as
/// when the reply is lost and the bus is slow.
static TEST_TAKEOVER_LOST: (&str, AtomicBool) =
    ("KIVIDB_TEST_TAKEOVER_LOST_MS", AtomicBool::new(false));

/// `KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS`, never set otherwise: the first
/// `TAKEOVER` this node is sent takes the slots over and then waits this
/// long before it answers, its cluster bus running meanwhile: the source
/// hears of the takeover from this node's claim first.
static TEST_TAKEOVER_REPLY_DELAY: (&str, AtomicBool) = (
    "KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS",
    AtomicBool::new(false),
);

/// `KIVIDB_TEST_HANDOFF_DELAY_MS`, never set otherwise: the first migration
/// away from this node waits this long before its handoff, with the stream
/// still running, as a long one does, for a failover to come meanwhile.
static TEST_HANDOFF_DELAY: (&str, AtomicBool) =
    ("KIVIDB_TEST_HANDOFF_DELAY_MS", AtomicBool::new(false));

/// The delay a failpoint asks for, the first time it is reached.
fn test_failpoint(failpoint: &(&str, AtomicBool)) -> Option<Duration> {
    let ms: u64 = std::env::var(failpoint.0).ok()?.parse().ok()?;
    if failpoint.1.swap(true, Ordering::Relaxed) {
        return None;
    }
    Some(Duration::from_millis(ms))
}

/// Sleep on a command's thread (see [`off_the_runtime`]): the source's
/// question comes on a connection of its own, and has to be answered
/// meanwhile.
pub(crate) fn test_sleep(delay: Duration) {
    off_the_runtime(|| std::thread::sleep(delay));
}

/// Run `f`, which waits, on a command's thread, leaving its other tasks to
/// another worker of the multi-threaded runtime (as
/// `pause::wait_out_handoff` does).
pub(crate) fn off_the_runtime<R>(f: impl FnOnce() -> R) -> R {
    let on_multi_thread_runtime = tokio::runtime::Handle::try_current().is_ok_and(|runtime| {
        runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
    });
    if on_multi_thread_runtime {
        tokio::task::block_in_place(f)
    } else {
        f()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(args: &[&str]) -> Result<Ranges, String> {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        parse_ranges(&args)
    }

    /// The handovers under way are written down and read back as they
    /// were; a line that does not read is no handover; the file goes when
    /// the last one ends (#743).
    #[test]
    fn handovers_under_way_are_written_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut cs = ClusterState::new_enabled(None, 15000);
        cs.config_path = Some(dir.path().join("nodes.conf"));
        let dest = crate::cluster::node::generate_node_id();
        let h = PendingHandover {
            task_id: "a".repeat(40),
            dest,
            ranges: vec![(0, 100), (200, 200)],
        };
        let path = handovers_path(&cs).unwrap();
        {
            let _record = HandoverRecord::write(&cs, h.clone()).unwrap();
            assert_eq!(read_handovers_file(&path).unwrap(), vec![h.clone()]);
            assert!(check_handovers_file(&cs).is_ok());
        }
        assert!(!path.exists());
        assert_eq!(read_handovers_file(&path).unwrap(), vec![]);
        assert_eq!(parse_handover_line("x"), None);
        assert_eq!(parse_handover_line("t notanid 0-5"), None);
        let id = crate::cluster::node::node_id_str(&dest);
        assert_eq!(parse_handover_line(&format!("t {id} 9-5")), None);
        assert_eq!(parse_handover_line(&format!("t {id}")), None);
    }

    /// A `.handovers` file that is not whole is never read as fewer
    /// handovers than it may list: cut short (without its `end` line, or
    /// inside a line, a range shortened), a line that does not read, not
    /// text, or not readable at all, it is an error, and the file is left
    /// as it is (#743).
    #[test]
    fn a_handovers_file_that_is_not_whole_is_an_error_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut cs = ClusterState::new_enabled(None, 15000);
        cs.config_path = Some(dir.path().join("nodes.conf"));
        let path = handovers_path(&cs).unwrap();
        let id = crate::cluster::node::node_id_str(&crate::cluster::node::generate_node_id())
            .to_string();
        let whole = format!("t1 {id} 0-100 200-300\nt2 {id} 5-5\nend\n");
        std::fs::write(&path, &whole).unwrap();
        assert_eq!(read_handovers_file(&path).unwrap().len(), 2);
        let cut_at = whole.find("200-30").unwrap() + "200-30".len();
        let bad: Vec<Vec<u8>> = vec![
            // Cut short: no `end` line, anywhere.
            whole.as_bytes()[..cut_at].to_vec(),
            whole.trim_end_matches("end\n").as_bytes().to_vec(),
            whole.as_bytes()[..whole.len() - 1].to_vec(),
            Vec::new(),
            // A line that does not read.
            format!("t1 {id} 0-100\ngarbage here\nend\n").into_bytes(),
            format!("t1 {id} 0-100\n\nend\n").into_bytes(),
            // Not text.
            b"t1 \xff\xfe 0-1\nend\n".to_vec(),
        ];
        for content in bad {
            std::fs::write(&path, &content).unwrap();
            let err = read_handovers_file(&path).unwrap_err();
            assert!(err.to_string().contains("is unreadable"), "{err}");
            assert!(check_handovers_file(&cs).is_err());
            assert_eq!(
                std::fs::read(&path).unwrap(),
                content,
                "the file was changed"
            );
        }
        // Not readable at all: a directory where the file is.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(read_handovers_file(&path).is_err());
    }

    #[test]
    fn slot_ranges_are_pairs_in_range_and_disjoint() {
        assert_eq!(
            ranges(&["0", "1000", "2000", "3000"]),
            Ok(vec![(0, 1000), (2000, 3000)])
        );
        assert_eq!(ranges(&["5", "5"]), Ok(vec![(5, 5)]));
        assert!(ranges(&[]).is_err());
        assert!(ranges(&["0"]).is_err());
        assert!(ranges(&["10", "5"]).is_err());
        assert!(ranges(&["0", "16384"]).is_err());
        assert!(ranges(&["0", "x"]).is_err());
        assert!(ranges(&["0", "10", "10", "20"]).is_err(), "overlap");

        let r = vec![(0, 10), (20, 30)];
        assert!(in_ranges(&r, 0) && in_ranges(&r, 10) && in_ranges(&r, 25));
        assert!(!in_ranges(&r, 11) && !in_ranges(&r, 31));
        assert_eq!(ranges_text(&r), "0-10 20-30");
        assert_eq!(
            slots_of(&[(3, 5), (9, 9)]).collect::<Vec<_>>(),
            [3, 4, 5, 9]
        );
    }

    #[test]
    fn only_writes_to_the_migrating_slots_are_forwarded() {
        let cmd = |parts: &[&str]| -> Vec<Vec<u8>> {
            parts.iter().map(|p| p.as_bytes().to_vec()).collect()
        };
        let slot = key_hash_slot(b"foo");
        let mine = vec![(slot, slot)];
        let other = vec![((slot + 1) % 16384, (slot + 1) % 16384)];

        assert_eq!(concerns(&cmd(&["SET", "foo", "v"]), &mine), Ok(true));
        assert_eq!(concerns(&cmd(&["SET", "foo", "v"]), &other), Ok(false));
        // The key is found wherever the command puts it.
        assert_eq!(
            concerns(&cmd(&["XGROUP", "CREATE", "foo", "g", "$"]), &mine),
            Ok(true)
        );
        assert_eq!(
            concerns(&cmd(&["DEL", "{foo}a", "{foo}b"]), &mine),
            Ok(true)
        );
        // Keyless commands are not slot data.
        assert_eq!(concerns(&cmd(&["SELECT", "0"]), &mine), Ok(false));
        assert_eq!(concerns(&cmd(&["PING"]), &mine), Ok(false));
        // A flush cannot be replayed onto another node's slots.
        assert!(concerns(&cmd(&["FLUSHALL"]), &mine).is_err());
    }

    fn task(id: &str, ranges: Ranges) -> Task {
        Task {
            id: id.into(),
            ranges,
            source: super::super::NODE_ID_ZERO,
            dest: super::super::NODE_ID_ZERO,
            operation: Operation::Import,
            state: TaskState::InProgress,
            last_error: String::new(),
            retries: 0,
            create_time_ms: 0,
            start_time_ms: 0,
            end_time_ms: 0,
            write_pause_ms: 0,
            capture_pause_ms: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            last_activity_ms: Arc::new(AtomicU64::new(0)),
            attempt_failed: Arc::new(AtomicBool::new(false)),
            attempt_floor: Arc::new(AtomicU64::new(0)),
            taking_over: false,
            takeover_refused: String::new(),
            takeover_refusals: 0,
            ended_at: None,
            held_before: Arc::default(),
        }
    }

    /// An atomic slot migration and a legacy one (`CLUSTER SETSLOT`) refuse
    /// each other's slots (#755).
    #[test]
    fn setslot_and_an_atomic_migration_refuse_each_others_slots() {
        let cs = ClusterState::new_enabled(None, 15000);
        let other = super::super::generate_node_id();
        let registry = &cs.slot_migrations;
        registry.add(task("a", vec![(10, 20)])).unwrap();
        let setslot = |slot: u16| cs.setslot_unless_migrating(slot, || Ok(()));
        let refused = setslot(10).unwrap_err();
        assert!(
            refused.contains("active atomic slot migration"),
            "{refused}"
        );
        assert!(setslot(21).is_ok());
        // A canceled one, still cleaning up, too.
        registry.cancel(Some("a"));
        assert!(setslot(20).is_err());
        // Once one has ended, nothing waits, as in Redis: `redis-cli
        // --cluster reshard` may move the slot on at once.
        registry.finish("a", TaskState::Completed, None);
        assert!(setslot(15).is_ok());
        registry.add(task("b", vec![(30, 40)])).unwrap();
        registry.finish("b", TaskState::Canceled, None);
        assert!(setslot(35).is_ok());

        // The other way: no atomic migration of a slot in a legacy one.
        cs.migrations
            .write()
            .insert(50, MigrationState::Importing { src_id: other });
        cs.migrations
            .write()
            .insert(60, MigrationState::Migrating { dest_id: other });
        let start = |ranges: Ranges| {
            registry.add_unless(task("c", ranges.clone()), || {
                no_legacy_migration(&cs, &ranges)
            })
        };
        // Redis's reply, word for word, on either side.
        let redis = "all slot states must be STABLE to start a slot migration task.";
        assert_eq!(start(vec![(45, 55)]).unwrap_err(), redis);
        assert_eq!(start(vec![(60, 60)]).unwrap_err(), redis);
        assert!(registry.get("c").is_none());
        start(vec![(51, 59)]).unwrap();
    }

    #[test]
    fn a_slot_is_in_one_running_task_at_a_time() {
        let registry = Registry::default();
        registry.add(task("a", vec![(0, 100)])).unwrap();
        assert!(registry.add(task("b", vec![(100, 200)])).is_err());
        registry.add(task("c", vec![(101, 200)])).unwrap();

        // Once a task has finished, its slots are free again.
        registry.finish("a", TaskState::Failed, Some("boom".into()));
        let a = registry.get("a").unwrap();
        assert_eq!(
            (a.state, a.last_error.as_str()),
            (TaskState::Failed, "boom")
        );
        assert!(a.end_time_ms > 0);
        registry.add(task("d", vec![(0, 100)])).unwrap();

        // Finishing is final.
        registry.finish("a", TaskState::Completed, None);
        assert_eq!(registry.get("a").unwrap().state, TaskState::Failed);
    }

    /// A source asked to retry a task that failed here gets a fresh record
    /// under the same id, and that record is the one the retry ends.
    #[test]
    fn a_retried_task_replaces_its_failed_record() {
        let registry = Registry::default();
        registry.add(task("t", vec![(0, 10)])).unwrap();
        registry.finish("t", TaskState::Failed, Some("timed out".into()));
        registry.add(task("t", vec![(0, 10)])).unwrap();
        assert_eq!(registry.all().len(), 1);
        assert_eq!(registry.get("t").unwrap().state, TaskState::InProgress);
        registry.finish("t", TaskState::Completed, None);
        assert_eq!(registry.get("t").unwrap().state, TaskState::Completed);
    }

    /// The destination's promise to a source that does not know whether its
    /// TAKEOVER got through (#278): once it has said the slots were not
    /// taken, this attempt cannot take them; once a takeover has begun, it
    /// cannot say so.
    #[test]
    fn a_fenced_attempt_takes_nothing_over_and_a_takeover_cannot_be_fenced() {
        let registry = Registry::default();
        let not_owned = || false;

        // Fenced first: the TAKEOVER that comes after is refused.
        registry.add(task("a", vec![(0, 10)])).unwrap();
        assert_eq!(registry.fence("a", "gave up", not_owned), Ok(()));
        assert_eq!(registry.get("a").unwrap().last_error, "gave up");
        assert!(registry.begin_takeover("a", 1).is_err());
        // And it can be asked again, with the same answer.
        assert_eq!(registry.fence("a", "gave up", not_owned), Ok(()));

        // Taking over first: the source is told to ask again, then that
        // the slots are taken.
        registry.add(task("b", vec![(20, 30)])).unwrap();
        assert!(registry.begin_takeover("b", 1).is_ok());
        assert_eq!(registry.fence("b", "x", not_owned), Err(FENCE_BUSY.into()));
        registry.finish("b", TaskState::Completed, None);
        assert_eq!(registry.fence("b", "x", not_owned), Err(FENCE_TAKEN.into()));
        // A takeover that failed (its config could not be saved) is not.
        registry.add(task("c", vec![(40, 50)])).unwrap();
        assert!(registry.begin_takeover("c", 1).is_ok());
        registry.takeover_undone("c");
        assert_eq!(registry.fence("c", "x", not_owned), Ok(()));

        // Slots this node owns are taken, whether it knows the task or not:
        // it may have restarted since it took them.
        assert_eq!(
            registry.fence("gone", "x", || true),
            Err(FENCE_TAKEN.into())
        );
        assert_eq!(registry.fence("gone", "x", not_owned), Ok(()));

        // A TAKEOVER on a connection older than the current attempt is from
        // an earlier one.
        let d = task("d", vec![(60, 70)]);
        d.attempt_floor.store(100, Ordering::SeqCst);
        registry.add(d).unwrap();
        assert!(registry.begin_takeover("d", 100).is_err());
        assert!(registry.begin_takeover("d", 101).is_ok());
    }

    /// A failover of the source fences the imports from it (#516): their
    /// current attempt is given up, and its `TAKEOVER` refused. Not while one
    /// is taking the slots over, nor just after one took them from it.
    #[test]
    fn a_failover_of_the_source_fences_the_imports_from_it() {
        let source = super::super::generate_node_id();
        let other = super::super::generate_node_id();
        let registry = Registry::default();
        let from = |id: &str, ranges: Ranges, source| {
            let mut t = task(id, ranges);
            t.source = source;
            t
        };
        registry.add(from("a", vec![(0, 10)], source)).unwrap();
        registry.add(from("b", vec![(20, 30)], other)).unwrap();
        assert_eq!(registry.fence_imports(Some(source), "elected"), Ok(()));
        assert_eq!(registry.get("a").unwrap().last_error, "elected");
        assert!(registry.begin_takeover("a", 1).is_err());
        // Another source's import goes on.
        assert!(registry.begin_takeover("b", 1).is_ok());
        // One taking its slots over refuses the failover of its source, and
        // of this node (`None`)...
        let refused = registry.fence_imports(Some(other), "x").unwrap_err();
        assert!(refused.contains("taking slots 20-30 over"), "{refused}");
        assert!(registry.fence_imports(None, "x").is_err());
        // ... and once it has, its source's, for a moment.
        registry.finish("b", TaskState::Completed, None);
        let refused = registry.fence_imports(Some(other), "x").unwrap_err();
        assert!(refused.contains("took slots 20-30 over"), "{refused}");
        assert_eq!(registry.fence_imports(None, "x"), Ok(()));
    }

    /// An earlier attempt's source, still streaming, or asking whether the
    /// slots were taken, is not heeded in the next attempt (#516).
    #[test]
    fn an_earlier_attempts_source_is_not_heeded() {
        let cs = ClusterState::new_enabled(None, 15000);
        let (source, stale) = (
            super::super::generate_node_id(),
            super::super::generate_node_id(),
        );
        let mut t = task("a", vec![(0, 10)]);
        t.source = source;
        t.attempt_floor.store(100, Ordering::SeqCst);
        cs.slot_migrations.add(t).unwrap();
        // A connection made before this attempt was asked for.
        assert!(accept_apply(&cs, "a", 100).is_err());
        assert!(accept_apply(&cs, "a", 101).is_ok());
        // A FAIL from another node fences nothing.
        assert!(source_failed(&cs, "a", "x", &[], Some(stale)).is_err());
        assert!(
            !cs.slot_migrations
                .get("a")
                .unwrap()
                .attempt_failed
                .load(Ordering::SeqCst)
        );
        assert_eq!(
            source_failed(&cs, "a", "gave up", &[], Some(source)),
            Ok(())
        );
        assert!(
            accept_apply(&cs, "a", 101).is_err(),
            "the attempt is given up"
        );
        // A source that does not say who it is, as before.
        let mut t = task("b", vec![(20, 30)]);
        t.source = source;
        cs.slot_migrations.add(t).unwrap();
        assert_eq!(source_failed(&cs, "b", "x", &[], None), Ok(()));
    }

    /// `CLUSTER DROPORPHANS` leaves the keys of a slot in an atomic slot
    /// migration here, running or ended a moment ago, and of one whose keys
    /// are being deleted already (#517).
    #[test]
    fn orphans_of_a_slot_migrating_or_being_deleted_are_left() {
        use super::super::orphans::check_droppable;
        let cs = ClusterState::new_enabled(None, 15000);
        let other = super::super::generate_node_id();
        let mut node = super::super::ClusterNode::new(other, "10.0.0.1".into(), 7000, 17000);
        node.flags |= super::super::NodeFlags::MASTER;
        cs.nodes.write().insert(other, node);
        for slot in 0..100 {
            cs.slots.write()[slot] = Some(other);
        }
        assert_eq!(check_droppable(&cs, &[15, 40]), Ok(()));

        cs.slot_migrations.add(task("a", vec![(10, 20)])).unwrap();
        let refused = check_droppable(&cs, &[15]).unwrap_err();
        assert!(refused.contains("is in progress"), "{refused}");
        cs.slot_migrations.finish("a", TaskState::Completed, None);
        let refused = check_droppable(&cs, &[15]).unwrap_err();
        assert!(refused.contains("ended"), "{refused}");
        assert_eq!(check_droppable(&cs, &[40]), Ok(()));

        let run = DeleteRun::begin(&cs, [40], None);
        let refused = check_droppable(&cs, &[40]).unwrap_err();
        assert!(refused.contains("being deleted already"), "{refused}");
        drop(run);
        assert_eq!(check_droppable(&cs, &[40]), Ok(()));
    }

    #[test]
    fn cancel_targets_running_tasks() {
        let registry = Registry::default();
        registry.add(task("a", vec![(0, 1)])).unwrap();
        registry.add(task("b", vec![(2, 3)])).unwrap();
        registry.finish("b", TaskState::Completed, None);

        assert_eq!(registry.cancel(Some("b")), 0, "already finished");
        assert_eq!(registry.cancel(Some("nope")), 0);
        assert_eq!(registry.cancel(None), 1);
        assert!(registry.get("a").unwrap().cancel.load(Ordering::Relaxed));
    }

    // ── Deleting the keys of slots that left (#353) ──────────────────────

    /// The slot another master has taken from this node.
    const LOST: u16 = 1234;
    /// How many keys this node had of it.
    const OLD: usize = 2000;

    /// A hash tag of `LOST`.
    fn tag() -> String {
        (0..)
            .map(|i| format!("t{i}"))
            .find(|t| key_hash_slot(t.as_bytes()) == LOST)
            .unwrap()
    }

    fn old_key(i: usize) -> String {
        format!("{{{}}}:old:{i}", tag())
    }

    fn set(store: &crate::store::Store, key: &str, value: &str) {
        let _ = crate::store::get_shard(&store[0], key)
            .write()
            .insert_str(key, value);
    }

    /// A master that owned every slot and has lost `LOST`, with its `OLD`
    /// keys of it, to `other`.
    struct Lost {
        cluster: Arc<ClusterState>,
        other: NodeId,
        store: crate::store::Store,
        index_store: crate::vector::IndexStore,
        repl_state: Arc<ReplState>,
        hub_tx: HubTx,
        _hub_rx: crate::replication::HubRx,
    }

    impl Lost {
        fn new() -> Self {
            let cluster = ClusterState::new_enabled(None, 15000);
            cluster.claim_slot_range(0, 16383).unwrap();
            let other = crate::cluster::generate_node_id();
            let mut node = crate::cluster::ClusterNode::new(other, "10.0.0.1".into(), 7000, 17000);
            node.flags |= crate::cluster::NodeFlags::MASTER;
            cluster.nodes.write().insert(other, node);
            cluster.slots.write()[LOST as usize] = Some(other);
            let store = crate::store::new_store(1);
            for i in 0..OLD {
                set(&store, &old_key(i), "old");
            }
            let (hub_tx, _hub_rx) = crate::replication::HubTx::channel();
            Lost {
                cluster: Arc::new(cluster),
                other,
                store,
                index_store: crate::vector::new_index_store(),
                repl_state: Arc::new(ReplState::new_master()),
                hub_tx,
                _hub_rx,
            }
        }

        /// Delete the keys of `LOST` as `drop_lost_slots` does, `between`
        /// run once, after the first batch.
        fn delete(&self, between: impl FnOnce()) -> Deleted {
            self.delete_held(|| {}, between)
        }

        /// [`Self::delete`], `checked` run once too, in the first batch,
        /// once its keys are picked and before they are deleted.
        fn delete_held(&self, checked: impl FnOnce(), between: impl FnOnce()) -> Deleted {
            let own = OwnDataset::now(&self.repl_state).unwrap();
            let mut run = DeleteRun::begin(&self.cluster, [LOST], None);
            let (mut checked, mut between) = (Some(checked), Some(between));
            delete_keys(
                &self.store,
                &self.repl_state,
                &self.hub_tx,
                &mut run,
                own,
                || {
                    if let Some(checked) = checked.take() {
                        checked();
                    }
                },
                || {
                    if let Some(between) = between.take() {
                        between();
                    }
                },
            )
        }

        fn value(&self, key: &str) -> Option<Vec<u8>> {
            let shard = crate::store::get_shard(&self.store[0], key);
            match crate::read_lock!(shard).get(key)?.to_value() {
                crate::types::KiviDBValue::String(bytes) => Some(bytes.as_slice().to_vec()),
                _ => None,
            }
        }

        fn old_keys_left(&self) -> usize {
            (0..OLD)
                .filter(|&i| self.value(&old_key(i)).is_some())
                .count()
        }

        fn env(&self) -> Env {
            Env {
                store: Arc::clone(&self.store),
                index_store: Arc::clone(&self.index_store),
                repl_state: Arc::clone(&self.repl_state),
                hub_tx: self.hub_tx.clone(),
                cluster: Arc::clone(&self.cluster),
                config: Arc::new(crate::config::Config::default()),
            }
        }
    }

    /// The slot coming back to this node while its keys are deleted, each
    /// way it can, and keys written to it here then: by an import, or by
    /// clients of the node that owns it again. The deletion went on, and
    /// deleted them with the keys it had set out to delete (#353). It now
    /// stops at the slot, and keeps every one of them. On its own, with
    /// nothing coming back, it deletes them all.
    #[test]
    fn keys_written_to_a_slot_that_came_back_while_its_keys_were_deleted_are_kept() {
        let lost = Lost::new();
        let deleted = lost.delete(|| {});
        assert_eq!((deleted.removed, deleted.came_back), (OLD, 0));
        assert!(!deleted.stopped);
        assert_eq!(lost.old_keys_left(), 0);

        type Coming = fn(&Lost);
        let comings: [(&str, Coming); 7] = [
            ("SETSLOT IMPORTING", |l| {
                l.cluster.set_importing(LOST, l.other).unwrap()
            }),
            ("SETSLOT NODE", |l| {
                l.cluster.finalize_slot(LOST, l.cluster.myself()).unwrap()
            }),
            ("ADDSLOTS", |l| {
                l.cluster.release_slot(LOST).unwrap();
                l.cluster.claim_slot(LOST).unwrap();
            }),
            ("ADDSLOTSRANGE", |l| {
                l.cluster.release_slot(LOST).unwrap();
                l.cluster.claim_slot_range(LOST, LOST).unwrap();
            }),
            ("an atomic import's takeover", |l| {
                l.cluster.take_over_slots([LOST].into_iter()).unwrap()
            }),
            ("an atomic import's start", |l| {
                // What `run_import` says before it asks the source to start.
                l.cluster.slot_deletions.came_here([LOST])
            }),
            ("a failover", |l| {
                let _ = l.cluster.promote_self(l.other, 1_000_000, None, false);
            }),
        ];
        for (how, come) in comings {
            let lost = Lost::new();
            let new: Vec<String> = (0..300).map(|i| format!("{{{}}}:new:{i}", tag())).collect();
            let mut overwritten = Vec::new();
            let deleted = lost.delete(|| {
                come(&lost);
                for key in &new {
                    set(&lost.store, key, "new");
                }
                for key in (0..OLD).step_by(7).map(old_key) {
                    if lost.value(&key).is_some() {
                        set(&lost.store, &key, "new");
                        overwritten.push(key);
                    }
                }
            });
            assert!(
                deleted.removed > 0 && deleted.removed < OLD && !deleted.stopped,
                "{how}: deleted {} of {OLD}",
                deleted.removed
            );
            assert_eq!(deleted.came_back, 1, "{how}");
            assert!(!overwritten.is_empty());
            for key in new.iter().chain(&overwritten) {
                assert_eq!(
                    lost.value(key).as_deref(),
                    Some(&b"new"[..]),
                    "{how}: {key}, written after the slot came back, was deleted"
                );
            }
            assert_eq!(lost.old_keys_left(), OLD - deleted.removed, "{how}");
            assert!(!lost.cluster.slot_deletions.running([LOST].into_iter()));
        }
    }

    /// A deletion begun while an atomic import of the slot is in progress
    /// here leaves the slot: the import's keys are not the deletion's to
    /// delete, but the import's own, when it does not complete. So does one
    /// begun while the slot is being imported with `SETSLOT IMPORTING`, or
    /// is this node's again.
    #[test]
    fn a_deletion_leaves_a_slot_that_is_here_when_it_begins() {
        let lost = Lost::new();
        lost.cluster
            .slot_migrations
            .add(task("in", vec![(LOST, LOST)]))
            .unwrap();
        assert!(!DeleteRun::begin(&lost.cluster, [LOST], None).deletes_any());
        assert!(DeleteRun::begin(&lost.cluster, [LOST], Some("in")).deletes_any());
        lost.cluster
            .slot_migrations
            .finish("in", TaskState::Failed, None);
        assert!(DeleteRun::begin(&lost.cluster, [LOST], None).deletes_any());

        lost.cluster.set_importing(LOST, lost.other).unwrap();
        assert!(!DeleteRun::begin(&lost.cluster, [LOST], None).deletes_any());
        lost.cluster.clear_migration(LOST);
        lost.cluster
            .finalize_slot(LOST, lost.cluster.myself())
            .unwrap();
        assert!(!DeleteRun::begin(&lost.cluster, [LOST], None).deletes_any());
    }

    /// A deletion under way counts as running for its slots until it ends,
    /// or until the slot comes back: what gives the node a slot looks at
    /// that.
    #[test]
    fn a_deletion_is_running_until_it_ends_or_its_slot_comes_back() {
        let lost = Lost::new();
        let deletions = &lost.cluster.slot_deletions;
        let run = DeleteRun::begin(&lost.cluster, [LOST], None);
        assert!(deletions.running([LOST].into_iter()));
        assert!(!deletions.running([LOST + 1].into_iter()));
        assert_eq!(
            deletions.deleting([LOST - 1, LOST, LOST + 1].into_iter()),
            vec![LOST]
        );
        drop(run);
        assert!(!deletions.running([LOST].into_iter()));

        let lost = Lost::new();
        let deleted = lost.delete(|| {
            assert!(lost.cluster.slot_deletions.running([LOST].into_iter()));
            lost.cluster.set_importing(LOST, lost.other).unwrap();
        });
        assert_eq!(deleted.came_back, 1);
        assert!(!lost.cluster.slot_deletions.running([LOST].into_iter()));
    }

    /// A deletion stops at its next batch when the node has become a
    /// replica since it began, or has been made a master afresh: the keys
    /// it has then are a master's, or were (#348). The keys it has not
    /// deleted yet stay.
    #[test]
    fn a_deletion_stops_when_the_node_becomes_a_replica_part_way() {
        type Change = fn(&ReplState);
        let changes: [(&str, Change); 3] = [
            ("a replica", |r| r.become_slave()),
            ("a replica, then promoted", |r| {
                r.become_slave();
                r.become_master();
            }),
            ("a master afresh", |r| r.become_master()),
        ];
        for (how, change) in changes {
            let lost = Lost::new();
            let deleted = lost.delete(|| change(&lost.repl_state));
            assert!(deleted.stopped, "{how}: it did not stop");
            assert!(
                deleted.removed > 0 && deleted.removed < OLD,
                "{how}: deleted {}",
                deleted.removed
            );
            assert_eq!(lost.old_keys_left(), OLD - deleted.removed, "{how}");
        }
    }

    /// The keys of slots lost to another master are not dropped on a
    /// replica, whose keys are its master's (#348): whether the replication
    /// layer or the cluster's view says it is one. On a master they are.
    #[test]
    fn lost_slots_are_dropped_on_a_master_only() {
        let start = |lost: &Lost| {
            start_dropping(
                &lost.cluster,
                &lost.store,
                &lost.repl_state,
                &lost.hub_tx,
                vec![LOST],
            )
        };
        let lost = Lost::new();
        lost.repl_state.become_slave();
        assert!(start(&lost).is_none());
        assert_eq!(lost.old_keys_left(), OLD);

        let lost = Lost::new();
        let me = lost.cluster.myself();
        lost.cluster.nodes.write().get_mut(&me).unwrap().master_id = Some(lost.other);
        assert!(start(&lost).is_none());
        assert_eq!(lost.old_keys_left(), OLD);

        let lost = Lost::new();
        let deleted = start(&lost).unwrap().join().unwrap();
        assert_eq!((deleted.removed, deleted.stopped), (OLD, false));
        assert_eq!(lost.old_keys_left(), 0);
        assert!(!lost.cluster.slot_deletions.running([LOST].into_iter()));
    }

    /// The keys of a slot another master owns are counted as orphans on a
    /// master, but for those being deleted already, and on a replica not
    /// at all; `CLUSTER DROPORPHANS`' deletion takes them on a master only,
    /// and those alone (#517).
    #[test]
    fn orphans_are_counted_and_dropped_on_a_master_only() {
        use super::super::orphans::orphan_counts;
        let lost = Lost::new();
        let mine = "kept";
        set(&lost.store, mine, "v");
        assert_eq!(
            orphan_counts(&lost.cluster, &lost.store, &lost.repl_state),
            vec![(LOST, OLD as u64)]
        );
        // Not while a deletion of them runs.
        let run = DeleteRun::begin(&lost.cluster, [LOST], None);
        assert!(orphan_counts(&lost.cluster, &lost.store, &lost.repl_state).is_empty());
        drop(run);

        let drop_them = |lost: &Lost, confirm: Confirm<'_>| {
            drop_orphans_confirmed(
                &lost.cluster,
                &lost.store,
                &lost.repl_state,
                &lost.hub_tx,
                &[LOST],
                confirm,
            )
        };
        let all = |keys: &[crate::store::Key]| Ok(vec![true; keys.len()]);
        let replica = Lost::new();
        replica.repl_state.become_slave();
        assert!(orphan_counts(&replica.cluster, &replica.store, &replica.repl_state).is_empty());
        assert!(drop_them(&replica, &mut { all }).is_err());
        assert_eq!(replica.old_keys_left(), OLD);

        // Only the keys the owner confirms: here, those ending in an even
        // digit. The others are kept, and counted.
        let even = Lost::new();
        let dropped = drop_them(&even, &mut |keys: &[crate::store::Key]| {
            Ok(keys
                .iter()
                .map(|k| k.as_bytes().last().is_some_and(|d| d % 2 == 0))
                .collect())
        })
        .unwrap();
        assert_eq!((dropped.deleted, dropped.kept), (OLD / 2, OLD / 2));
        assert_eq!(dropped.halted, None);
        assert_eq!(even.old_keys_left(), OLD / 2);

        // Stopped by the owner part way: the rest stays.
        let halted = Lost::new();
        let mut asked = 0;
        let dropped = drop_them(&halted, &mut |keys: &[crate::store::Key]| {
            asked += 1;
            if asked > 1 {
                Err("the owner went away".to_string())
            } else {
                Ok(vec![true; keys.len()])
            }
        })
        .unwrap();
        assert_eq!(dropped.halted.as_deref(), Some("the owner went away"));
        assert!(dropped.deleted > 0 && dropped.deleted <= BATCH_KEYS);
        assert_eq!(halted.old_keys_left(), OLD - dropped.deleted);

        let dropped = drop_them(&lost, &mut { all }).unwrap();
        assert_eq!((dropped.deleted, dropped.kept), (OLD, 0));
        assert_eq!(lost.old_keys_left(), 0);
        assert!(orphan_counts(&lost.cluster, &lost.store, &lost.repl_state).is_empty());
        assert!(
            crate::store::get_shard(&lost.store[0], mine)
                .read()
                .contains_key(mine)
        );
    }

    /// A slot that comes to this node while a `CLUSTER DROPORPHANS` runs
    /// (`ADDSLOTS`, `SETSLOT IMPORTING` or `NODE`, an atomic import) keeps
    /// its keys. Taking the run for a deletion of every key of the slot,
    /// what gives the slot used to delete them all first, those the owner
    /// does not have too: maybe their only copy (#744 review). The run
    /// leaves the slot from then on, and says so. A deletion of every key
    /// (a lost slot's) is still finished first.
    #[test]
    fn a_slot_coming_here_keeps_the_keys_of_a_droporphans_run() {
        let lost = Lost::new();
        let mut came = false;
        let dropped = drop_orphans_confirmed(
            &lost.cluster,
            &lost.store,
            &lost.repl_state,
            &lost.hub_tx,
            &[LOST],
            &mut |keys: &[crate::store::Key]| {
                if !std::mem::replace(&mut came, true) {
                    assert!(
                        lost.cluster
                            .slot_deletions
                            .deleting([LOST].into_iter())
                            .is_empty()
                    );
                    delete_before_coming(&lost.env(), &[LOST], "ADDSLOTS", None).unwrap();
                    assert_eq!(lost.old_keys_left(), OLD);
                    lost.cluster.slot_deletions.came_here([LOST]);
                }
                Ok(vec![true; keys.len()])
            },
        )
        .unwrap();
        assert!(came);
        assert_eq!((dropped.deleted, dropped.kept), (0, 0));
        assert!(
            dropped
                .halted
                .as_deref()
                .is_some_and(|why| why.contains("came to this node")),
            "{dropped:?}"
        );
        assert_eq!(lost.old_keys_left(), OLD);
        assert!(!lost.cluster.slot_deletions.running([LOST].into_iter()));

        let run = DeleteRun::begin(&lost.cluster, [LOST], None);
        assert_eq!(
            lost.cluster.slot_deletions.deleting([LOST].into_iter()),
            vec![LOST]
        );
        let confirmed = DeleteRun::begin_as(&lost.cluster, [LOST], None, true);
        assert_eq!(
            lost.cluster.slot_deletions.deleting([LOST].into_iter()),
            vec![LOST]
        );
        drop(run);
        assert!(
            lost.cluster
                .slot_deletions
                .deleting([LOST].into_iter())
                .is_empty()
        );
        drop(confirmed);
        assert!(!lost.cluster.slot_deletions.running([LOST].into_iter()));
    }

    /// A `CLUSTER DROPORPHANS` asks the owner over one connection for the
    /// whole run, not one per batch, which used up this node's ports on a
    /// large one (#744 review). A kept connection closed meanwhile is
    /// replaced once and the question sent again; one that gives part of a
    /// reply is dropped, and the next question makes a new one.
    #[test]
    fn questions_to_a_node_share_one_connection() {
        use std::io::{BufRead, Write};
        let lost = Lost::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        {
            let mut nodes = lost.cluster.nodes.write();
            let node = nodes.get_mut(&lost.other).unwrap();
            node.ip = "127.0.0.1".into();
            node.client_port = port;
        }
        // Per connection the other node accepts: how many questions it
        // answers, and whether it then gives half an answer before it
        // closes it (or closes it at once).
        let script = [(2, false), (1, true), (usize::MAX, false)];
        let server = crate::cpus::spawn(move || {
            let mut accepted = 0;
            for (answers, half) in script {
                let (sock, _) = listener.accept().unwrap();
                accepted += 1;
                let mut reader = std::io::BufReader::new(sock.try_clone().unwrap());
                let mut writer = sock;
                let mut answered = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    let parts: usize = line.trim_end()[1..].parse().unwrap();
                    for _ in 0..2 * parts {
                        line.clear();
                        reader.read_line(&mut line).unwrap();
                    }
                    if answered == answers {
                        if half {
                            writer.write_all(b"+ye").unwrap();
                        }
                        break;
                    }
                    writer.write_all(b"+yes\r\n").unwrap();
                    answered += 1;
                }
            }
            accepted
        });
        let env = lost.env();
        let mut asker = NodeAsker::default();
        let mut ask = || asker.ask(&env, &lost.other, &[b"PING"]);
        // The first connection: two answers.
        assert_eq!(ask().as_deref(), Ok("yes"));
        assert_eq!(ask().as_deref(), Ok("yes"));
        // Closed with no answer: asked again on a second one.
        assert_eq!(ask().as_deref(), Ok("yes"));
        // Half an answer: an error, and the connection dropped.
        assert!(ask().is_err());
        // A third.
        assert_eq!(ask().as_deref(), Ok("yes"));
        assert_eq!(ask().as_deref(), Ok("yes"));
        assert_eq!(asker.kept(), 1);
        drop(asker);
        assert_eq!(server.join().unwrap(), 3);
    }

    /// The keys of an import that did not complete are not deleted on a
    /// replica (#348), whichever says it is one, nor in a slot this node
    /// owns. On a master they are.
    #[test]
    fn an_import_that_did_not_complete_is_deleted_on_a_master_only() {
        let import = task("in", vec![(LOST, LOST)]);
        // The old keys play the import's: none were here before it.
        *import.held_before.lock() = Held::Noted(Arc::default());
        let lost = Lost::new();
        lost.repl_state.become_slave();
        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), OLD);

        let lost = Lost::new();
        let me = lost.cluster.myself();
        lost.cluster.nodes.write().get_mut(&me).unwrap().master_id = Some(lost.other);
        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), OLD);

        let lost = Lost::new();
        lost.cluster
            .finalize_slot(LOST, lost.cluster.myself())
            .unwrap();
        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), OLD);

        let lost = Lost::new();
        lost.cluster.slot_migrations.add(import.clone()).unwrap();
        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), 0);
    }

    /// An import that did not complete deletes only the keys it brought.
    /// The keys this node held of the slot before it, orphans that may be
    /// the only copy (#517), used to be deleted with them (#745). They
    /// stay, and so does one the import wrote over, as the source sent it.
    /// A slot of the import of which it held none has all its keys deleted,
    /// as before; and an import whose source was never asked to send
    /// anything (nothing noted) deletes nothing.
    #[test]
    fn an_import_that_did_not_complete_keeps_the_keys_held_before_it() {
        const BESIDE: u16 = LOST + 1;
        let lost = Lost::new();
        lost.cluster.slots.write()[BESIDE as usize] = Some(lost.other);
        let import = task("in", vec![(LOST, BESIDE)]);
        lost.cluster.slot_migrations.add(import.clone()).unwrap();
        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), OLD);

        let held = HeldBefore::note(&lost.store, &import.ranges);
        assert_eq!(held.slots, vec![LOST]);
        assert_eq!(held.keys.len(), OLD);
        *import.held_before.lock() = Held::Noted(Arc::new(held));
        // What the import brings: keys of its own in both slots, and a new
        // value of a key held.
        let beside_tag = (0..)
            .map(|i| format!("b{i}"))
            .find(|t| key_hash_slot(t.as_bytes()) == BESIDE)
            .unwrap();
        let brought: Vec<String> = (0..300)
            .map(|i| format!("{{{}}}:new:{i}", tag()))
            .chain((0..300).map(|i| format!("{{{beside_tag}}}:new:{i}")))
            .collect();
        for key in &brought {
            set(&lost.store, key, "new");
        }
        set(&lost.store, &old_key(0), "sent");

        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), OLD);
        assert_eq!(lost.value(&old_key(0)), Some(b"sent".to_vec()));
        assert_eq!(lost.value(&old_key(1)), Some(b"old".to_vec()));
        let left: Vec<&String> = brought.iter().filter(|k| lost.value(k).is_some()).collect();
        assert!(left.is_empty(), "{} brought keys left", left.len());
        // Nothing is left running.
        assert!(
            !lost
                .cluster
                .slot_deletions
                .running([LOST, BESIDE].into_iter())
        );
    }

    /// The imports file: the import's ranges, and after `keep` those of its
    /// slots whose keys are all kept at startup (#745). A line of an
    /// earlier version has no `keep`.
    #[test]
    fn a_line_of_the_imports_file_reads_back() {
        assert_eq!(
            slot_runs([1, 2, 3, 7, 9, 10]),
            vec![(1, 3), (7, 7), (9, 10)]
        );
        assert_eq!(slot_runs([]), vec![]);
        assert_eq!(
            parse_import_line("abc 0-100 200-300"),
            Some((vec![(0, 100), (200, 300)], vec![]))
        );
        assert_eq!(
            parse_import_line("abc 0-100 200-300 keep 5-5 250-260"),
            Some((vec![(0, 100), (200, 300)], vec![(5, 5), (250, 260)]))
        );
        assert_eq!(parse_import_line("abc 0-100 keep"), None);
        assert_eq!(parse_import_line("abc 0-100 keep x"), None);
        assert_eq!(parse_import_line("abc"), None);
        assert_eq!(parse_import_line(""), None);
    }

    /// Past the bound on the keys held before an import noted by name, by
    /// count or by bytes of names, none is noted, and an import that does
    /// not complete keeps every key of the slots that had any, those it
    /// brought too: never one held before deleted (#745 review). A slot
    /// that had none is still cleaned whole.
    #[test]
    fn too_many_keys_held_before_an_import_are_all_kept() {
        const BESIDE: u16 = LOST + 1;
        let ranges = vec![(LOST, BESIDE)];
        let lost = Lost::new();
        let by_count = HeldBefore::note_at_most(&lost.store, &ranges, 100, usize::MAX);
        let by_bytes = HeldBefore::note_at_most(&lost.store, &ranges, usize::MAX, 1000);
        let under = HeldBefore::note_at_most(&lost.store, &ranges, OLD, usize::MAX);
        for held in [&by_count, &by_bytes] {
            assert!(held.whole);
            assert!(held.keys.is_empty());
            assert_eq!(held.slots, vec![LOST]);
        }
        assert!(!under.whole);
        assert_eq!(under.keys.len(), OLD);

        lost.cluster.slots.write()[BESIDE as usize] = Some(lost.other);
        let import = task("in", ranges);
        lost.cluster.slot_migrations.add(import.clone()).unwrap();
        *import.held_before.lock() = Held::Noted(Arc::new(by_count));
        let beside_tag = (0..)
            .map(|i| format!("b{i}"))
            .find(|t| key_hash_slot(t.as_bytes()) == BESIDE)
            .unwrap();
        let brought = format!("{{{}}}:new", tag());
        let beside = format!("{{{beside_tag}}}:new");
        set(&lost.store, &brought, "new");
        set(&lost.store, &beside, "new");
        delete_unowned(&lost.env(), &import);
        assert_eq!(lost.old_keys_left(), OLD);
        assert!(lost.value(&brought).is_some());
        assert!(lost.value(&beside).is_none());
    }

    /// The keys held before an import are let go of when it ends, not kept
    /// with the last 64 tasks (#745 review); and a task that has ended is
    /// not given them after.
    #[test]
    fn the_keys_held_before_an_import_go_when_it_ends() {
        let registry = Registry::default();
        let import = task("in", vec![(LOST, LOST)]);
        registry.add(import.clone()).unwrap();
        *import.held_before.lock() = Held::Noted(Arc::default());
        registry.finish("in", TaskState::Failed, None);
        assert!(matches!(import.held(), Held::Released));
        assert!(matches!(registry.get("in").unwrap().held(), Held::Released));
    }

    /// `save_imports` from many threads at once, each changing its own
    /// task's line in between, as the import threads, `CLUSTER MIGRATION
    /// IMPORT` and a `TAKEOVER` do: every file written reads back whole,
    /// and the last one is the tasks as they are, not a look taken before
    /// another task changed (#745 review).
    #[test]
    fn imports_written_at_once_read_back_whole_and_last() {
        let dir = tempfile::tempdir().unwrap();
        let cluster = Arc::new(ClusterState::new_enabled(
            Some(dir.path().join("nodes.conf")),
            15000,
        ));
        let path = imports_path(&cluster).unwrap();
        const THREADS: u16 = 8;
        let threads: Vec<_> = (0..THREADS)
            .map(|i| {
                let cluster = Arc::clone(&cluster);
                let path = path.clone();
                crate::cpus::spawn(move || {
                    let first = i * 100;
                    let import = task(&format!("t{i}"), vec![(first, first + 99)]);
                    cluster.slot_migrations.add(import.clone()).unwrap();
                    for round in 0..200u16 {
                        let held = HeldBefore {
                            slots: vec![first + round % 100],
                            ..Default::default()
                        };
                        *import.held_before.lock() = Held::Noted(Arc::new(held));
                        save_imports(&cluster);
                        let text = std::fs::read_to_string(&path).unwrap();
                        for line in text.lines() {
                            assert!(parse_import_line(line).is_some(), "{line:?}");
                        }
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let last = std::fs::read_to_string(&path).unwrap();
        let mut lines: Vec<&str> = last.lines().collect();
        lines.sort_unstable();
        let mut want: Vec<String> = (0..THREADS)
            .map(|i| {
                let first = i * 100;
                // Of the last round, 199.
                let kept = first + 99;
                format!("t{i} {first}-{} keep {kept}-{kept}", first + 99)
            })
            .collect();
        want.sort_unstable();
        assert_eq!(lines, want);
    }

    /// The slot comes back while a batch of its deletion has picked its
    /// keys and not deleted them yet, as nothing gives it back by a command
    /// (a failover), and a write that locks no key (`write_order`: a
    /// transaction's, a script's, a write of keys of several shards) writes
    /// every old key again. The coming used to go through at once, and the
    /// batch then deleted the write's keys of it (#353). The coming now
    /// waits until the batch has deleted them, and the write comes after:
    /// every key it wrote is kept.
    #[test]
    fn a_slot_that_comes_back_during_a_batch_waits_for_its_deletes() {
        use std::sync::atomic::AtomicBool;
        let lost = Lost::new();
        let came = Arc::new(AtomicBool::new(false));
        let mut writer = None;
        let deleted = lost.delete_held(
            || {
                let (cluster, store) = (Arc::clone(&lost.cluster), Arc::clone(&lost.store));
                let came_there = Arc::clone(&came);
                writer = Some(crate::cpus::spawn(move || {
                    cluster.slot_deletions.came_here([LOST]);
                    came_there.store(true, Ordering::SeqCst);
                    // Locking no key, as a transaction's commands do.
                    for i in 0..OLD {
                        set(&store, &old_key(i), "new");
                    }
                }));
                // Long enough for a coming that does not wait to have come,
                // and the write to have begun.
                let until = Instant::now() + Duration::from_secs(1);
                while !came.load(Ordering::SeqCst) && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(5));
                }
                std::thread::sleep(Duration::from_millis(50));
            },
            || {},
        );
        writer.unwrap().join().unwrap();
        // 0 if the deletion was done before the coming got its turn.
        assert!(deleted.came_back <= 1);
        let lost_writes = (0..OLD)
            .filter(|&i| lost.value(&old_key(i)).as_deref() != Some(&b"new"[..]))
            .count();
        assert_eq!(
            lost_writes, 0,
            "writes made once the slot came back were deleted"
        );
    }

    /// A batch holds the counts while it deletes, and what gives this node
    /// a slot waits for them holding the slot table (here `ADDSLOTS` of
    /// another slot). A walk of the keyspace that looked each key's slot up
    /// with the key's shard locked (`CLUSTER SLOT-STATS`) then waited for
    /// the slot table, the batch for the walk's shard, and the giving for
    /// the batch: for good, and the node with them (#353). The walk now
    /// reads the slot table before it locks a shard, and all three end.
    #[test]
    fn a_keyspace_walk_beside_a_held_batch_and_a_slot_given_does_not_deadlock() {
        const OTHER: u16 = 9000;
        let lost = Lost::new();
        lost.cluster.release_slot(OTHER).unwrap();
        let cluster = Arc::clone(&lost.cluster);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        crate::cpus::spawn(move || {
            let mut others = Vec::new();
            let deleted = lost.delete_held(
                || {
                    let cluster = Arc::clone(&lost.cluster);
                    others.push(crate::cpus::spawn(move || {
                        cluster.claim_slot(OTHER).unwrap();
                    }));
                    // Until the giving holds the slot table, waiting for the
                    // batch.
                    let until = Instant::now() + Duration::from_secs(5);
                    while lost.cluster.slots.try_read().is_some() && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    let (cluster, store) = (Arc::clone(&lost.cluster), Arc::clone(&lost.store));
                    others.push(crate::cpus::spawn(move || {
                        let counts =
                            crate::commands::cluster::key_counts_per_slot(&store[0], &cluster);
                        assert!(!counts.contains_key(&LOST));
                    }));
                    // Long enough for the walk to have locked a shard.
                    std::thread::sleep(Duration::from_millis(200));
                },
                || {},
            );
            for other in others {
                other.join().unwrap();
            }
            let _ = done_tx.send(deleted.removed);
        });
        let removed = done_rx
            .recv_timeout(Duration::from_secs(20))
            .expect("the batch, the walk and the giving waited for each other");
        assert_eq!(removed, OLD);
        assert!(cluster.owns_slot(OTHER));
    }

    /// What gives this node a slot by a command first deletes, itself, the
    /// keys it still had of it, when a deletion of them is under way: the
    /// slot comes back with none of them (#353). Inside a transaction, which
    /// holds every other command back, it is refused, `TRYAGAIN`, and the
    /// keys stay. With no deletion under way, it deletes nothing; nor on a
    /// replica.
    #[test]
    fn keys_still_being_deleted_go_before_the_slot_comes_back() {
        let lost = Lost::new();
        assert_eq!(
            delete_before_coming(&lost.env(), &[LOST], "ADDSLOTS", None),
            Ok(())
        );
        assert_eq!(lost.old_keys_left(), OLD);

        let under_way = DeleteRun::begin(&lost.cluster, [LOST], None);
        {
            let _transaction = crate::command_gate::enter_alone();
            let refused = delete_before_coming(&lost.env(), &[LOST], "ADDSLOTS", None).unwrap_err();
            assert!(refused.starts_with("TRYAGAIN"), "{refused}");
        }
        assert_eq!(lost.old_keys_left(), OLD);
        assert_eq!(
            delete_before_coming(&lost.env(), &[LOST, LOST + 1], "ADDSLOTS", None),
            Ok(())
        );
        assert_eq!(lost.old_keys_left(), 0);
        drop(under_way);

        let lost = Lost::new();
        let under_way = DeleteRun::begin(&lost.cluster, [LOST], None);
        lost.repl_state.become_slave();
        assert_eq!(
            delete_before_coming(&lost.env(), &[LOST], "ADDSLOTS", None),
            Ok(())
        );
        assert_eq!(lost.old_keys_left(), OLD);
        drop(under_way);

        // An atomic import's own slots are not left out as being imported.
        let lost = Lost::new();
        let under_way = DeleteRun::begin(&lost.cluster, [LOST], None);
        lost.cluster
            .slot_migrations
            .add(task("in", vec![(LOST, LOST)]))
            .unwrap();
        assert_eq!(
            delete_before_coming(&lost.env(), &[LOST], "an atomic import", Some("in")),
            Ok(())
        );
        assert_eq!(lost.old_keys_left(), 0);
        drop(under_way);
    }

    fn parts(args: &[&str]) -> Vec<Vec<u8>> {
        args.iter().map(|a| a.as_bytes().to_vec()).collect()
    }

    fn tagged(name: &str) -> String {
        format!("{{{}}}:{name}", tag())
    }

    /// Which commands from the tap a capture sends on: a write of a key
    /// not taken yet is left out; a write of one taken, or one the first
    /// cut did not list, is sent on; a write naming both kinds, or a `SORT`
    /// reading keys it does not name, is left out and the keys it names are
    /// taken again. Once every key is taken, every write of the slots goes.
    #[test]
    fn a_capture_sends_on_the_writes_the_destination_can_apply() {
        let (a, b, c, d) = (tagged("a"), tagged("b"), tagged("c"), tagged("d"));
        let listed: Vec<Box<[u8]>> = [&a, &b].iter().map(|k| Box::from(k.as_bytes())).collect();
        let mut capture = Capture::new(vec![(LOST, LOST)], listed);
        let route = |capture: &mut Capture, args: &[&str]| capture.route(&parts(args));
        assert_eq!(route(&mut capture, &["SET", &a, "1"]), Ok(false));
        assert_eq!(route(&mut capture, &["SET", &c, "1"]), Ok(true));
        assert_eq!(route(&mut capture, &["SET", "elsewhere", "1"]), Ok(false));
        assert!(route(&mut capture, &["FLUSHALL"]).is_err());
        // `c` names a key not taken yet: `c` is taken again.
        assert_eq!(route(&mut capture, &["RENAME", &a, &c]), Ok(false));
        assert!(capture.pending(c.as_bytes()));
        assert_eq!(route(&mut capture, &["SET", &c, "2"]), Ok(false));
        // A pattern reads keys the command does not name.
        assert_eq!(
            route(
                &mut capture,
                &["SORT", &d, "BY", &format!("{}*", tagged("w_")), "STORE", &d]
            ),
            Ok(false)
        );
        assert!(capture.pending(d.as_bytes()));
        let taken = |keys: &[&String]| -> Vec<Captured> {
            keys.iter()
                .map(|k| Captured {
                    key: crate::store::Key::new(k.as_bytes()),
                    value: None,
                    expires_at: 0,
                    blessed: false,
                    sent_before: false,
                })
                .collect()
        };
        capture.taken(&taken(&[&a, &c]));
        assert_eq!(route(&mut capture, &["SET", &a, "3"]), Ok(true));
        assert_eq!(route(&mut capture, &["RENAME", &a, &c]), Ok(true));
        assert_eq!(route(&mut capture, &["RENAME", &a, &b]), Ok(false));
        assert!(capture.pending(a.as_bytes()) && !capture.pending(c.as_bytes()));
        assert!(!capture.done());
        capture.taken(&taken(&[&a, &b, &c, &d]));
        assert!(capture.done());
        assert_eq!(route(&mut capture, &["RENAME", &a, &b]), Ok(true));
        assert_eq!(
            route(
                &mut capture,
                &["SORT", &d, "BY", &format!("{}*", tagged("w_")), "STORE", &d]
            ),
            Ok(true)
        );
    }

    /// `BLESS` reaches the destination only for keys kept out of eviction,
    /// and a `BLESS CLEAR` only for a key it may hold marked: a capture in
    /// which no key is marked sends nothing of `BLESS`.
    #[test]
    fn bless_is_sent_only_for_marked_keys() {
        let mut capture = Capture::new(vec![(0, 16383)], Vec::new());
        let captured = |key: &str, blessed: bool, sent_before: bool| Captured {
            key: crate::store::Key::new(key.as_bytes()),
            value: Some(crate::types::KiviDBValue::String(
                crate::types::SharedBytes::from("v"),
            )),
            expires_at: 0,
            blessed,
            sent_before,
        };
        let blesses = |commands: &[Vec<Vec<u8>>]| -> Vec<String> {
            commands
                .iter()
                .filter(|c| c[0] == b"BLESS")
                .map(|c| {
                    format!(
                        "{} {}",
                        String::from_utf8_lossy(&c[1]),
                        String::from_utf8_lossy(&c[2])
                    )
                })
                .collect()
        };
        let mut commands = Vec::new();
        for key in ["a", "b"] {
            capture
                .restore(captured(key, false, false), &mut commands, false)
                .unwrap();
            capture
                .restore(captured(key, false, true), &mut commands, false)
                .unwrap();
        }
        assert_eq!(commands.len(), 4);
        assert!(blesses(&commands).is_empty());

        let mut commands = Vec::new();
        capture
            .restore(captured("m", true, false), &mut commands, false)
            .unwrap();
        capture
            .restore(captured("m", true, true), &mut commands, false)
            .unwrap();
        capture
            .restore(captured("m", false, true), &mut commands, false)
            .unwrap();
        capture
            .restore(captured("m", false, true), &mut commands, false)
            .unwrap();
        assert_eq!(blesses(&commands), ["SET m", "SET m", "CLEAR m"]);

        // Marked there by a routed write: cleared when sent again unmarked.
        let mut commands = Vec::new();
        let routed: Vec<Vec<u8>> = ["BLESS", "SET", "r", "NO-EVICT"]
            .iter()
            .map(|s| s.as_bytes().to_vec())
            .collect();
        capture.routed(&routed);
        capture
            .restore(captured("r", false, true), &mut commands, false)
            .unwrap();
        capture
            .restore(captured("r", false, true), &mut commands, false)
            .unwrap();
        assert_eq!(blesses(&commands), ["CLEAR r"]);
    }

    /// The destination, as far as the strings of the test below go: what
    /// the capture sends it, applied.
    fn apply(dest: &mut HashMap<Vec<u8>, Vec<u8>>, cmd: &[Vec<u8>]) {
        match cmd[0].as_slice() {
            b"SET" => {
                dest.insert(cmd[1].clone(), cmd[2].clone());
            }
            b"DEL" => {
                for key in &cmd[1..] {
                    dest.remove(key);
                }
            }
            b"APPEND" => dest
                .entry(cmd[1].clone())
                .or_default()
                .extend_from_slice(&cmd[2]),
            b"RENAME" => {
                let value = dest
                    .remove(&cmd[1])
                    .expect("RENAME of a key the destination has");
                dest.insert(cmd[2].clone(), value);
            }
            b"MSET" => {
                for pair in cmd[1..].chunks(2) {
                    dest.insert(pair[0].clone(), pair[1].clone());
                }
            }
            other => panic!("unexpected {}", String::from_utf8_lossy(other)),
        }
    }

    /// One round of a capture, as `migrate_out` makes it, with `written`
    /// the writes made since the last cut: the keys it takes go to `dest`
    /// as strings.
    fn capture_round(
        env: &Env,
        capture: &mut Capture,
        written: &mut Vec<Vec<Vec<u8>>>,
        dest: &mut HashMap<Vec<u8>, Vec<u8>>,
    ) -> usize {
        let finish = capture.must_finish();
        let mut sent = Vec::new();
        let mut route = |capture: &mut Capture| {
            for cmd in written.drain(..) {
                if capture.route(&cmd).unwrap() {
                    sent.push(cmd);
                }
            }
        };
        if finish {
            route(capture);
        }
        let round = capture.take(env, !finish);
        route(capture);
        for cmd in &sent {
            apply(dest, cmd);
        }
        capture.taken(&round);
        capture.round_done();
        let n = round.len();
        for key in round {
            let name = key.key.as_bytes().to_vec();
            match &key.value {
                Some(crate::types::KiviDBValue::String(bytes)) => {
                    dest.insert(name, bytes.as_slice().to_vec());
                }
                Some(_) => panic!("a string was expected"),
                None if key.sent_before => {
                    dest.remove(&name);
                }
                None => assert!(!dest.contains_key(&name), "the destination never had it"),
            }
        }
        n
    }

    /// Keys written, deleted, created, renamed and run past their time
    /// between the first cut and the round that takes them, and after it,
    /// over several rounds: the destination ends with every key of the
    /// slot as the source has it, each with the last value written.
    #[test]
    fn keys_written_between_the_cut_and_their_copy_arrive_as_last_written() {
        let node = Lost::new();
        let env = node.env();
        let store = &node.store;
        let now = now_ms();
        let shard = |key: &str| crate::store::get_shard(&store[0], key);
        let (a, b, gone, soon) = (tagged("a"), tagged("b"), tagged("gone"), tagged("soon"));
        set(store, &a, "1");
        set(store, &b, "2");
        let _ = shard(&gone)
            .write()
            .insert_str_expiring(&gone, "x", Some(now - 1));
        let _ = shard(&soon)
            .write()
            .insert_str_expiring(&soon, "y", Some(now + 500));
        let listed = Capture::list(&env, &[(LOST, LOST)]);
        assert_eq!(listed.len(), OLD + 3, "the key past its time is left out");
        let mut capture = Capture::new(vec![(LOST, LOST)], listed);
        let mut dest = HashMap::new();
        let mut written: Vec<Vec<Vec<u8>>> = Vec::new();
        let write = |cmd: &[&str], written: &mut Vec<Vec<Vec<u8>>>| {
            let key = cmd[1];
            match cmd[0] {
                "SET" => set(store, key, cmd[2]),
                "DEL" => {
                    crate::commands::helpers::delete_key(store, 0, key);
                }
                "APPEND" => {
                    let old = node.value(key).unwrap_or_default();
                    set(
                        store,
                        key,
                        &format!("{}{}", String::from_utf8(old).unwrap(), cmd[2]),
                    );
                }
                "RENAME" => {
                    let old = node.value(key).unwrap();
                    crate::commands::helpers::delete_key(store, 0, key);
                    set(store, cmd[2], std::str::from_utf8(&old).unwrap());
                }
                other => panic!("{other}"),
            }
            written.push(parts(cmd));
        };
        // Between the first cut and any copy.
        let new = tagged("new");
        write(&["SET", &a, "10"], &mut written);
        write(&["DEL", &b], &mut written);
        write(&["SET", &new, "n"], &mut written);
        write(&["APPEND", &old_key(1999), "+"], &mut written);
        std::thread::sleep(Duration::from_millis(600));
        let mut rounds = 0;
        let mut moved = 0;
        while !capture.done() {
            capture_round(&env, &mut capture, &mut written, &mut dest);
            rounds += 1;
            // Between rounds: keys taken already, keys not taken yet, and
            // writes that name one of each.
            write(&["APPEND", &a, "x"], &mut written);
            write(&["APPEND", &old_key(rounds * 7), "y"], &mut written);
            let target = tagged(&format!("moved{rounds}"));
            write(&["SET", &target, "t"], &mut written);
            write(
                &["RENAME", &old_key(OLD - 1 - moved), &target],
                &mut written,
            );
            moved += 1;
            write(&["DEL", &old_key(rounds * 11)], &mut written);
            assert!(rounds < 100, "the capture does not end");
        }
        assert!(rounds >= 2, "{rounds} round(s)");
        // From here on, writes go as they come.
        for cmd in written.drain(..) {
            if capture.route(&cmd).unwrap() {
                apply(&mut dest, &cmd);
            }
        }
        let mut source = HashMap::new();
        for shard in store[0].iter() {
            for entry in crate::read_lock!(shard).entries() {
                let live = entry.expires().is_none_or(|at| at > now_ms());
                if key_hash_slot(entry.key()) == LOST && live {
                    let value = node
                        .value(std::str::from_utf8(entry.key()).unwrap())
                        .unwrap();
                    source.insert(entry.key().to_vec(), value);
                }
            }
        }
        assert_eq!(dest.len(), source.len());
        for (key, value) in &source {
            assert_eq!(
                dest.get(key),
                Some(value),
                "{}",
                String::from_utf8_lossy(key)
            );
        }
        let last = format!("10{}", "x".repeat(rounds));
        assert_eq!(dest.get(a.as_bytes()), Some(&last.into_bytes()));
        assert!(
            !dest.contains_key(b.as_bytes()),
            "a key deleted in the window is absent"
        );
        assert!(
            !dest.contains_key(soon.as_bytes()),
            "a key past its time is absent"
        );
        assert!(!dest.contains_key(gone.as_bytes()));
        assert_eq!(dest.get(new.as_bytes()).map(Vec::as_slice), Some(&b"n"[..]));
    }

    /// Between every two rounds, each key taken already is written in one
    /// `MSET` with a key not taken yet, so every round sets more keys to be
    /// taken again than it takes. Listed keys are still taken every round,
    /// one last round takes every key left in one hold, and the destination
    /// ends with every key as the source has it.
    #[test]
    fn a_capture_ends_while_writes_keep_naming_taken_and_pending_keys() {
        let node = Lost::new();
        let env = node.env();
        let store = &node.store;
        let listed = Capture::list(&env, &[(LOST, LOST)]);
        let mut capture = Capture::new(vec![(LOST, LOST)], listed);
        let mut dest = HashMap::new();
        let mut written: Vec<Vec<Vec<u8>>> = Vec::new();
        let mut rounds = 0;
        let mut fresh_before = capture.fresh.len();
        let mut finished_at_once = false;
        let keys: Vec<String> = (0..OLD).map(old_key).collect();
        while !capture.done() {
            let finish = capture.must_finish();
            capture_round(&env, &mut capture, &mut written, &mut dest);
            rounds += 1;
            if finish {
                assert!(capture.done(), "the last round takes every key left");
                finished_at_once = true;
            }
            if fresh_before > 0 {
                assert!(capture.fresh.len() < fresh_before, "round {rounds}");
            }
            fresh_before = capture.fresh.len();
            let (pending, taken): (Vec<&String>, Vec<&String>) =
                keys.iter().partition(|k| capture.pending(k.as_bytes()));
            if pending.is_empty() {
                continue;
            }
            let value = format!("r{rounds}");
            for (i, key) in taken.iter().enumerate() {
                let other = pending[i % pending.len()];
                set(store, key, &value);
                set(store, other, &value);
                written.push(parts(&["MSET", key, &value, other, &value]));
            }
            assert!(
                rounds <= OLD + LATE_ROUNDS as usize + 1,
                "the capture does not end"
            );
        }
        assert!(finished_at_once, "{rounds} round(s)");
        assert!(capture.retaken > 0);
        for key in &keys {
            assert_eq!(dest.get(key.as_bytes()), node.value(key).as_ref(), "{key}");
        }
    }
}
