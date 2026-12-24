// src/cluster/lanes.rs
//
// Asking other nodes something, on threads kept for it.
//
// A search across a cluster, and a change of an index's definition, need the
// answers of other masters. The thread that serves a client does not wait for
// them. It leaves the questions here, and the client's command is parked, as
// a blocking command is: asleep, holding no command gate, no walk lock, no
// worker of the runtime and no io_uring thread. When the last answer is in,
// the command is dispatched again.
//
// Why no circle of nodes waits for each other. A question put to a node is
// answered by a thread that serves that node's clients, from that node's own
// keys. For that it needs its turn on the thread, and the gates. Whoever has
// those has them for work of the node's own, a transaction or a script
// included (a search inside one is answered from the node's own keys, see
// `search::coordinates`), and never while it waits for another node: the only
// threads that wait for one are the lanes', which serve no client and hold
// nothing. So every wait here is for work that ends by itself.
//
// Each node has a lane: a queue, and threads that take the questions in the
// order they came. A node that is slow, or does not answer at all, fills its
// own lane and no other's. A lane has as many threads as a node keeps
// connections to another (`search::Pool`), and all of them together no more
// than `THREADS_MAX`, but two each at least. Threads are started as they are
// needed, and end after `IDLE_MAX` without a question.
//
// A question waits for its turn until its asker gives it up (`Asking::late`).
// One whose asker has gone, or been told to give up, is passed over, so a
// client that left holds no place, and the queue of a search's lane is never
// longer than there are clients.
//
// A change of a definition is seen through, whether or not its client stays,
// and the changes reach a node in the order they were left: those lanes have
// one thread each (`Lanes::in_order`). A change waits for the ones before it,
// but no longer than `BEHIND_MAX` for a node that answers none of them, and
// behind `QUEUED_MAX` others at most; else it is not sent, and its reply says
// so.
//
// What the answers take. A question that has all of its answers but one holds
// them while it waits for that one, and so may every client's. So a question
// begins only while the answers held, with those expected by it and by the
// others under way, take `HELD_MAX` or less (`Budget`), or nothing is under
// way. One that has begun is never held up by this: what it waits for is a turn
// and an answer, not what others hold, and it lets go of its own once it has
// them all or gives up. What a node's answer will take is guessed from its last
// ones.

use crate::cpus::BuilderExt as _;
use parking_lot::{Condvar, Mutex};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Where a node is asked: its host and client port.
pub(crate) type At = (String, u16);

/// The threads of all the lanes together, but for the two each may have.
const THREADS_MAX: usize = 512;
const IDLE_MAX: Duration = Duration::from_secs(10);
/// A question that has waited this long for a turn, with not one answered in
/// that lane meanwhile, is given up: the node does not answer.
const QUIET_MAX: Duration = Duration::from_secs(10);
/// A question waits this long for its turn at least, however short the time it
/// has: a thread that is free, or has just been started, takes it sooner.
const TURN_MIN: Duration = Duration::from_millis(100);
/// How long a question waits for its turn once its client has shut its side
/// for writing: it may still read the reply, or have gone altogether.
const SHUT_MAX: Duration = Duration::from_secs(1);

/// What the answers held may take, with those expected.
const HELD_MAX: usize = 64 << 20;
/// What an answer is taken to be before any has come.
const UNKNOWN: usize = HELD_MAX / 8;
/// The kinds of question told apart in what their answers take.
const KINDS: usize = 2;
/// In lanes that keep the order: how long a question waits for a node that
/// answers none, and behind how many.
const BEHIND_MAX: Duration = Duration::from_secs(5);
const QUEUED_MAX: usize = 1024;

type ByNode = Mutex<ahash::AHashMap<At, Arc<Lane>>>;

/// The lanes to the other nodes, by address.
pub(crate) struct Lanes {
    lanes: Arc<ByNode>,
    /// The threads of one lane, where there are few lanes.
    most: AtomicUsize,
    in_order: bool,
    budget: Arc<Budget>,
}

/// What the answers of all questions under way take, with those expected.
struct Budget {
    used: AtomicUsize,
    /// A question was held up by it: the lanes are woken when it falls.
    short: AtomicBool,
    lanes: Arc<ByNode>,
}

impl Budget {
    fn take(self: &Arc<Self>, bytes: usize) -> Option<Held> {
        for last in [false, true] {
            let mut used = self.used.load(Ordering::SeqCst);
            while used == 0 || used.saturating_add(bytes) <= HELD_MAX {
                let more = used.saturating_add(bytes);
                let taken =
                    self.used
                        .compare_exchange(used, more, Ordering::SeqCst, Ordering::SeqCst);
                match taken {
                    Ok(_) => {
                        let budget = Arc::clone(self);
                        return Some(Held { budget, bytes });
                    }
                    Err(now) => used = now,
                }
            }
            if !last {
                // Then once more: it may have fallen before this was seen.
                self.short.store(true, Ordering::SeqCst);
            }
        }
        None
    }

    /// After it fell. With no lock held.
    fn fell(&self) {
        if self.short.swap(false, Ordering::SeqCst) {
            for lane in self.lanes.lock().values() {
                // With the queue locked: a thread that has looked waits by now.
                let _queue = lane.queue.lock();
                lane.ready.notify_all();
            }
        }
    }
}

/// A question's share of a [`Budget`], until dropped.
pub(crate) struct Held {
    budget: Arc<Budget>,
    bytes: usize,
}

impl Held {
    /// Of what it has, `expected` turned out to be `bytes`. [`Budget::fell`] is
    /// for the caller.
    fn turned_out(&mut self, expected: usize, bytes: usize) {
        self.budget.used.fetch_add(bytes, Ordering::SeqCst);
        self.budget.used.fetch_sub(expected, Ordering::SeqCst);
        self.bytes = self.bytes + bytes - expected;
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Ordering::SeqCst);
        self.budget.fell();
    }
}

impl Default for Lanes {
    fn default() -> Self {
        let lanes: Arc<ByNode> = Default::default();
        Self {
            lanes: Arc::clone(&lanes),
            most: AtomicUsize::new(super::search::POOL_IDLE_MAX),
            in_order: false,
            budget: Arc::new(Budget {
                used: AtomicUsize::new(0),
                short: AtomicBool::new(false),
                lanes,
            }),
        }
    }
}

struct Lane {
    queue: Mutex<Queue>,
    ready: Condvar,
    made: Instant,
    /// When a question was last answered, in milliseconds after `made`.
    answered: AtomicU64,
    in_order: bool,
    expected: Arc<Expected>,
}

/// What a node's next answer is taken to be, by the kind of the question: the
/// largest of its last ones, where each counts for an eighth less with every
/// one that follows. `usize::MAX`: none has come.
struct Expected([AtomicUsize; KINDS]);

impl Expected {
    fn learn(&self, kind: usize, bytes: usize) {
        let last = self.0[kind].load(Ordering::Relaxed);
        let faded = if last == usize::MAX {
            0
        } else {
            last - last / 8
        };
        self.0[kind].store(bytes.max(faded), Ordering::Relaxed);
    }

    /// Of each of `nodes`. Of one that is not known, the most of the others.
    fn of(nodes: &[Arc<Expected>], kind: usize) -> Vec<usize> {
        let mut each: Vec<usize> = nodes
            .iter()
            .map(|node| node.0[kind].load(Ordering::Relaxed))
            .collect();
        let known = each.iter().filter(|&&bytes| bytes != usize::MAX).max();
        let unknown = known.copied().unwrap_or(UNKNOWN);
        for bytes in &mut each {
            if *bytes == usize::MAX {
                *bytes = unknown;
            }
        }
        each
    }
}

#[derive(Default)]
struct Queue {
    turns: VecDeque<Turn>,
    threads: usize,
    /// Of them, those waiting for a question.
    idle: usize,
}

/// The place of one part of a question in a lane.
struct Turn {
    question: Arc<dyn Question>,
    part: usize,
}

trait Question: Send + Sync {
    /// Whether it has begun, or, if `begin`, may now ([`Budget`]).
    fn begun(&self, begin: bool) -> bool;
    /// How long ago it was put.
    fn age(&self) -> Duration;
    /// Whether the asker still waits.
    fn wanted(&self) -> bool;
    /// Ask node `part`, and say whether it answered.
    fn ask(&self, part: usize) -> bool;
    /// Node `part` is not asked: why.
    fn refuse(&self, part: usize, why: String);
    /// Whether its client has been gone from its writing side for too long
    /// for it to wait for its turn any longer.
    fn overstays(&self) -> bool;
}

/// What is asked of each node, given its address.
type Ask<T> = Box<dyn Fn(&At) -> Result<T, String> + Send + Sync>;
/// What is done with the answers, in the order of the nodes, once all are in.
type Done<T> = Box<dyn FnOnce(Vec<Result<T, String>>, Option<Held>) + Send>;
/// The kind of a question, and how its answers are weighed.
type Weighed<T> = (usize, fn(&T) -> usize);

struct Weighing<T> {
    of: Weighed<T>,
    budget: Arc<Budget>,
    nodes: Vec<Arc<Expected>>,
    /// Once begun, its share, and what of it is expected of each node.
    share: Mutex<Option<(Held, Vec<usize>)>>,
}

struct Asked<T> {
    nodes: Vec<At>,
    ask: Ask<T>,
    since: Instant,
    parts: Mutex<Parts<T>>,
    given_up: AtomicBool,
    shut: AtomicBool,
    weighing: Option<Weighing<T>>,
}

struct Parts<T> {
    answers: Vec<Option<Result<T, String>>>,
    started: Vec<bool>,
    left: usize,
    done: Option<Done<T>>,
}

/// A question under way. Dropped, it is given up: the nodes that have not
/// been asked yet are not.
pub(crate) struct Asking<T: Send + 'static> {
    asked: Arc<Asked<T>>,
    lanes: Vec<Arc<Lane>>,
    seen_through: bool,
}

impl<T: Send + 'static> Drop for Asking<T> {
    fn drop(&mut self) {
        if self.seen_through || self.asked.parts.lock().left == 0 {
            return;
        }
        self.asked.given_up.store(true, Ordering::Release);
        for lane in &self.lanes {
            let mut queue = lane.queue.lock();
            queue.turns.retain(|turn| {
                !std::ptr::addr_eq(Arc::as_ptr(&turn.question), Arc::as_ptr(&self.asked))
            });
        }
    }
}

impl<T: Send> Asked<T> {
    fn answered(&self, part: usize, answer: Result<T, String>) {
        if let Some(weighing) = &self.weighing {
            let (kind, weigh) = weighing.of;
            let bytes = answer.as_ref().map_or(0, weigh);
            if answer.is_ok() {
                weighing.nodes[part].learn(kind, bytes);
            }
            if let Some((held, expected)) = weighing.share.lock().as_mut() {
                held.turned_out(expected[part], bytes);
            }
            weighing.budget.fell();
        }
        let finished = {
            let mut parts = self.parts.lock();
            if parts.answers[part].is_none() {
                parts.left -= 1;
            }
            parts.answers[part] = Some(answer);
            if parts.left == 0 {
                let answers = std::mem::take(&mut parts.answers);
                parts.done.take().map(|done| (done, answers))
            } else {
                None
            }
        };
        if let Some((done, answers)) = finished {
            let share = self.weighing.as_ref().and_then(|w| w.share.lock().take());
            done(
                answers.into_iter().flatten().collect(),
                share.map(|(held, _)| held),
            );
        }
    }
}

impl<T: Send> Question for Asked<T> {
    fn begun(&self, begin: bool) -> bool {
        let Some(weighing) = &self.weighing else {
            return true;
        };
        let mut share = weighing.share.lock();
        if share.is_none() && begin {
            let expected = Expected::of(&weighing.nodes, weighing.of.0);
            let held = weighing.budget.take(expected.iter().sum());
            *share = held.map(|held| (held, expected));
        }
        share.is_some()
    }

    fn age(&self) -> Duration {
        self.since.elapsed()
    }

    fn wanted(&self) -> bool {
        !self.given_up.load(Ordering::Acquire)
    }

    fn ask(&self, part: usize) -> bool {
        self.parts.lock().started[part] = true;
        let ask = std::panic::AssertUnwindSafe(|| (self.ask)(&self.nodes[part]));
        let answer = std::panic::catch_unwind(ask).unwrap_or_else(|_| Err("panicked".into()));
        // An error the node sent is an answer too: only `Asking::late` asks,
        // of a lane with a node that does not answer at all.
        let answered = answer.is_ok();
        self.answered(part, answer);
        answered
    }

    fn refuse(&self, part: usize, why: String) {
        self.parts.lock().started[part] = true;
        self.answered(part, Err(why));
    }

    fn overstays(&self) -> bool {
        self.shut.load(Ordering::Acquire) && self.since.elapsed() > SHUT_MAX
    }
}

impl<T: Send + 'static> Asking<T> {
    /// The nodes asked, in the order of their answers.
    pub(crate) fn nodes(&self) -> &[At] {
        &self.asked.nodes
    }

    /// Every node is asked, though nobody waits for the answers.
    pub(crate) fn see_through(mut self) {
        self.seen_through = true;
    }

    /// The client has shut its side for writing.
    pub(crate) fn client_shut(&self) {
        self.asked.shut.store(true, Ordering::Release);
    }

    /// Why the nodes that have not been asked yet are not waited for any
    /// longer: it is past `deadline` (and [`TURN_MIN`]), or their lanes have been quiet for
    /// [`QUIET_MAX`]. Those that have been asked are waited for whatever the
    /// time: what is asked of them has a limit of its own.
    pub(crate) fn late(&self, deadline: Option<Instant>) -> Option<Vec<String>> {
        let now = Instant::now();
        let waited = now - self.asked.since;
        let past = waited >= TURN_MIN && deadline.is_some_and(|at| now >= at);
        let parts = self.asked.parts.lock();
        let late: Vec<String> = (0..self.lanes.len())
            .filter(|&i| !parts.started.get(i).copied().unwrap_or(true))
            .filter(|&i| past || (waited >= QUIET_MAX && self.lanes[i].quiet_for() >= QUIET_MAX))
            .map(|i| {
                let (host, port) = &self.asked.nodes[i];
                format!(
                    "{host}:{port}: not asked: {} ms went by in the queue for it",
                    waited.as_millis()
                )
            })
            .collect();
        (!late.is_empty()).then_some(late)
    }

    /// How long to wait before [`Self::late`] is asked again.
    pub(crate) fn look_again(&self, deadline: Option<Instant>) -> Duration {
        let now = Instant::now();
        match deadline {
            Some(at) if at > now => (at - now).clamp(TURN_MIN, QUIET_MAX),
            // Its time has just run out, since it was looked at last.
            Some(_) if self.asked.parts.lock().started.contains(&false) => TURN_MIN,
            _ => QUIET_MAX,
        }
    }
}

impl Lanes {
    /// Lanes of one thread each: a node is asked things in the order they were
    /// put, one at a time.
    pub(crate) fn in_order() -> Self {
        Self {
            in_order: true,
            ..Self::default()
        }
    }

    /// As many threads to a lane as the node has command threads, if that is
    /// more than [`super::search::POOL_IDLE_MAX`]: as many as there are
    /// connections kept to one node.
    pub(crate) fn size_for(&self, threads: usize) {
        self.most
            .store(threads.max(super::search::POOL_IDLE_MAX), Ordering::Relaxed);
    }

    /// Put a question to each of `nodes`; `done` is given their answers, on a
    /// thread of a lane, once all are in. `ask` is to have a time limit.
    pub(crate) fn ask<T: Send + 'static>(
        &self,
        nodes: Vec<At>,
        ask: impl Fn(&At) -> Result<T, String> + Send + Sync + 'static,
        done: impl FnOnce(Vec<Result<T, String>>) + Send + 'static,
    ) -> Asking<T> {
        self.ask_weighed(nodes, None, ask, move |answers, _| done(answers))
    }

    /// [`Self::ask`], for answers that take memory worth counting: `done` is
    /// given their share of it too, to be dropped once they are.
    pub(crate) fn ask_weighed<T: Send + 'static>(
        &self,
        nodes: Vec<At>,
        weighed: Option<Weighed<T>>,
        ask: impl Fn(&At) -> Result<T, String> + Send + Sync + 'static,
        done: impl FnOnce(Vec<Result<T, String>>, Option<Held>) + Send + 'static,
    ) -> Asking<T> {
        let n = nodes.len();
        let most = match self.in_order {
            true => 1,
            false => self
                .most
                .load(Ordering::Relaxed)
                .min(THREADS_MAX / n.max(1))
                .max(2),
        };
        let lanes: Vec<Arc<Lane>> = {
            let mut lanes = self.lanes.lock();
            if lanes.len() > n {
                // Of nodes that are asked no more: their threads end.
                lanes.retain(|at, lane| nodes.contains(at) || !lane.at_rest());
            }
            nodes
                .iter()
                .map(|at| match lanes.get(at) {
                    Some(lane) => Arc::clone(lane),
                    None => {
                        let lane = Arc::new(Lane::new(self.in_order));
                        lanes.insert(at.clone(), Arc::clone(&lane));
                        lane
                    }
                })
                .collect()
        };
        let asked = Arc::new(Asked {
            nodes,
            ask: Box::new(ask),
            since: Instant::now(),
            parts: Mutex::new(Parts {
                answers: (0..n).map(|_| None).collect(),
                started: vec![false; n],
                left: n,
                done: Some(Box::new(done)),
            }),
            given_up: AtomicBool::new(false),
            shut: AtomicBool::new(false),
            weighing: weighed.map(|of| Weighing {
                of,
                budget: Arc::clone(&self.budget),
                nodes: lanes.iter().map(|l| Arc::clone(&l.expected)).collect(),
                share: Mutex::new(None),
            }),
        });
        for (part, lane) in lanes.iter().enumerate() {
            let question: Arc<dyn Question> = asked.clone();
            lane.queue(Turn { question, part }, most);
        }
        Asking {
            asked,
            lanes,
            seen_through: false,
        }
    }
}

impl Lane {
    fn new(in_order: bool) -> Self {
        let none_yet = |_| AtomicUsize::new(usize::MAX);
        Self {
            in_order,
            expected: Arc::new(Expected(std::array::from_fn(none_yet))),
            queue: Default::default(),
            ready: Condvar::new(),
            made: Instant::now(),
            answered: AtomicU64::new(0),
        }
    }

    fn at_rest(&self) -> bool {
        let queue = self.queue.lock();
        queue.turns.is_empty() && queue.threads == queue.idle
    }

    fn quiet_for(&self) -> Duration {
        let answered = Duration::from_millis(self.answered.load(Ordering::Relaxed));
        self.made.elapsed().saturating_sub(answered)
    }

    fn queue(self: &Arc<Self>, turn: Turn, most: usize) {
        let mut queue = self.queue.lock();
        if self.in_order && queue.turns.len() >= QUEUED_MAX {
            drop(queue);
            let why = format!("not asked: {QUEUED_MAX} others wait for it");
            turn.question.refuse(turn.part, why);
            return;
        }
        queue.turns.push_back(turn);
        if queue.idle >= queue.turns.len() || queue.threads >= most {
            drop(queue);
            self.ready.notify_one();
            return;
        }
        let lane = Arc::clone(self);
        let started = std::thread::Builder::new()
            .name("kividb-ask".into())
            .spawn_released(move || lane.serve());
        match started {
            Ok(_) => queue.threads += 1,
            // It waits for a thread there is.
            Err(_) if queue.threads > 0 => {}
            Err(e) => {
                let turn = queue.turns.pop_back().expect("pushed above");
                drop(queue);
                turn.question
                    .refuse(turn.part, format!("no thread could be started: {e}"));
            }
        }
    }

    /// The first in the queue that has begun, or may.
    fn next(queue: &mut Queue) -> Option<Turn> {
        let mut begin = true;
        let at = queue.turns.iter().position(|turn| {
            let question = &turn.question;
            if !question.wanted() || question.overstays() {
                return true;
            }
            let begun = question.begun(begin);
            // The first that may not holds up those behind it that have not.
            begin &= begun;
            begun
        })?;
        queue.turns.remove(at)
    }

    fn serve(&self) {
        let mut queue = self.queue.lock();
        loop {
            let Some(turn) = Self::next(&mut queue) else {
                queue.idle += 1;
                let timed_out = self.ready.wait_for(&mut queue, IDLE_MAX).timed_out();
                queue.idle -= 1;
                if timed_out && queue.turns.is_empty() {
                    queue.threads -= 1;
                    return;
                }
                continue;
            };
            drop(queue);
            if turn.question.overstays() {
                turn.question
                    .refuse(turn.part, "its client shut its side while it waited".into());
            } else if self.in_order
                && turn.question.age() >= BEHIND_MAX
                && self.quiet_for() >= BEHIND_MAX
            {
                let waited = turn.question.age().as_millis();
                let why = format!("not asked: {waited} ms went by in the queue for it");
                turn.question.refuse(turn.part, why);
            } else if turn.question.wanted() && turn.question.ask(turn.part) {
                let at = self.made.elapsed().as_millis() as u64;
                self.answered.store(at, Ordering::Relaxed);
            }
            drop(turn);
            queue = self.queue.lock();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn node(port: u16) -> At {
        ("h".into(), port)
    }

    /// Lanes of two threads.
    fn narrow() -> Lanes {
        let lanes = Lanes::default();
        lanes.most.store(2, Ordering::Relaxed);
        lanes
    }

    /// A gate the asks of a test wait at.
    #[derive(Clone, Default)]
    struct Shut(Arc<(Mutex<bool>, Condvar)>);

    impl Shut {
        fn pass(&self) {
            let mut open = self.0.0.lock();
            while !*open {
                self.0.1.wait(&mut open);
            }
        }
        fn open(&self) {
            *self.0.0.lock() = true;
            self.0.1.notify_all();
        }
    }

    const SOON: Duration = Duration::from_secs(20);

    #[test]
    fn answers_come_in_the_order_of_the_nodes_and_threads_are_kept() {
        let lanes = narrow();
        for round in 0..50u16 {
            let (tx, rx) = mpsc::channel();
            let asking = lanes.ask(
                vec![node(1), node(2), node(3)],
                move |at| {
                    if at.1 == 2 {
                        Err(format!("{round}"))
                    } else {
                        Ok(at.1 + round)
                    }
                },
                move |answers| tx.send(answers).unwrap(),
            );
            let answers = rx.recv_timeout(SOON).unwrap();
            assert_eq!(
                answers,
                [Ok(1 + round), Err(round.to_string()), Ok(3 + round)]
            );
            drop(asking);
        }
        for lane in lanes.lanes.lock().values() {
            assert!(lane.queue.lock().threads <= 2);
        }
        // A node asked no more: its lane goes.
        let (tx, rx) = mpsc::channel();
        while lanes.lanes.lock().values().any(|lane| !lane.at_rest()) {
            std::thread::yield_now();
        }
        let _asking = lanes.ask(vec![node(1)], |_| Ok(()), move |_| tx.send(()).unwrap());
        rx.recv_timeout(SOON).unwrap();
        assert_eq!(lanes.lanes.lock().len(), 1);
    }

    /// A node that does not answer fills its own lane only; what waits for a
    /// turn in it is taken in order; one given up is passed over; and one
    /// whose time runs out in the queue says so, one being asked does not.
    #[test]
    fn a_node_that_does_not_answer_holds_its_own_lane_only() {
        let lanes = narrow();
        let shut = Shut::default();
        let (order, asked) = mpsc::channel();
        let ask = |name: &'static str| {
            let (shut, order) = (shut.clone(), order.clone());
            let (tx, rx) = mpsc::channel();
            let asking = lanes.ask(
                vec![node(1)],
                move |_| {
                    order.send(name).unwrap();
                    shut.pass();
                    Ok(name)
                },
                move |_| tx.send(()).unwrap(),
            );
            (asking, rx)
        };
        let (first, first_done) = ask("first");
        let (second, _second_done) = ask("second");
        let mut held = [
            asked.recv_timeout(SOON).unwrap(),
            asked.recv_timeout(SOON).unwrap(),
        ];
        held.sort_unstable();
        assert_eq!(held, ["first", "second"]);
        let (third, third_done) = ask("third");
        let (gone, gone_done) = ask("gone");
        let (fourth, fourth_done) = ask("fourth");

        // The other lane is as quick as ever.
        let (tx, rx) = mpsc::channel();
        let _other = lanes.ask(vec![node(2)], |_| Ok(()), move |_| tx.send(()).unwrap());
        rx.recv_timeout(SOON).unwrap();

        let now = Some(Instant::now());
        assert_eq!(third.late(now), None, "its turn may be about to come");
        std::thread::sleep(TURN_MIN);
        assert_eq!(third.look_again(now), TURN_MIN);
        assert_eq!(first.look_again(now), QUIET_MAX);
        assert_eq!(first.late(now), None);
        assert_eq!(second.late(now), None);
        let late = third.late(now).unwrap();
        assert!(late[0].starts_with("h:1: not asked: "), "{late:?}");
        assert_eq!(third.late(None), None);
        assert_eq!(fourth.late(Some(Instant::now() + SOON)), None);
        assert!(fourth.look_again(Some(Instant::now() + SOON)) <= QUIET_MAX);
        assert!(asked.try_recv().is_err());

        drop(gone);
        shut.open();
        for done in [first_done, third_done, fourth_done] {
            done.recv_timeout(SOON).unwrap();
        }
        assert!(gone_done.recv_timeout(SOON).is_err(), "asked for no one");
        let mut rest: Vec<_> = asked.try_iter().collect();
        rest.sort_unstable();
        assert_eq!(rest, ["fourth", "third"]);
    }

    /// One at a time, in the order put; those behind a node that answers none
    /// give up, and more than may wait are not taken.
    #[test]
    fn a_lane_in_order_asks_one_thing_at_a_time() {
        let lanes = Lanes::in_order();
        let shut = Shut::default();
        let (order, asked) = mpsc::channel();
        let (tx, answers) = mpsc::channel();
        for i in 0..QUEUED_MAX + 2 {
            let (shut, order, tx) = (shut.clone(), order.clone(), tx.clone());
            lanes
                .ask(
                    vec![node(1)],
                    move |_| {
                        order.send(i).unwrap();
                        shut.pass();
                        Ok(())
                    },
                    move |answers| tx.send((i, answers[0].clone())).unwrap(),
                )
                .see_through();
            if i == 0 {
                assert_eq!(asked.recv_timeout(SOON), Ok(0));
            }
        }
        let (last, why) = answers.recv_timeout(SOON).unwrap();
        assert_eq!(last, QUEUED_MAX + 1);
        assert!(why.unwrap_err().starts_with("not asked: "));
        assert!(asked.try_recv().is_err(), "one at a time");
        shut.open();
        for i in 0..=QUEUED_MAX {
            assert_eq!(answers.recv_timeout(SOON).unwrap(), (i, Ok(())));
        }
        assert!(asked.try_iter().eq(1..=QUEUED_MAX));

        // Quiet for too long: the one being asked fails, and those behind it.
        let (tx, answers) = mpsc::channel();
        for i in 0..3 {
            let tx = tx.clone();
            lanes
                .ask(
                    vec![node(1)],
                    |_| {
                        std::thread::sleep(BEHIND_MAX + Duration::from_millis(100));
                        Err::<(), _>("timed out".into())
                    },
                    move |answers| tx.send((i, answers[0].clone().unwrap_err())).unwrap(),
                )
                .see_through();
        }
        assert_eq!(answers.recv_timeout(SOON).unwrap(), (0, "timed out".into()));
        for i in 1..3 {
            let (which, why) = answers.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(which, i);
            assert!(why.starts_with("not asked: "), "{why}");
        }
    }

    /// Questions begin while what is held and expected fits; one that has begun
    /// is asked of every node, whatever the others hold; and the rest follow as
    /// the answers are let go of.
    #[test]
    fn questions_begin_as_the_answers_held_allow() {
        const MB: usize = 1 << 20;
        let lanes = Lanes::default();
        let shut = Shut::default();
        let (began, begun) = mpsc::channel();
        let (tx, answers) = mpsc::channel();
        let ask = |bytes: usize| {
            let (shut, began, tx) = (shut.clone(), began.clone(), tx.clone());
            lanes.ask_weighed(
                vec![node(1), node(2)],
                Some((0, |&bytes| bytes)),
                move |at| {
                    if at.1 == 2 {
                        shut.pass();
                        return Ok(0);
                    }
                    began.send(()).unwrap();
                    Ok(bytes)
                },
                move |all, held| tx.send((all, held)).unwrap(),
            )
        };
        let first = ask(8 * MB);
        begun.recv_timeout(SOON).unwrap();
        while lanes.budget.used.load(Ordering::SeqCst) != 8 * MB + UNKNOWN {
            std::thread::yield_now();
        }
        let more: Vec<_> = (0..40).map(|_| ask(8 * MB)).collect();
        // Until none begins any more: each is taken to be 16 MB until the
        // second node has answered.
        let mut count = 1;
        while begun.recv_timeout(Duration::from_millis(500)).is_ok() {
            count += 1;
        }
        assert!((4..=8).contains(&count), "{count}");
        assert!(lanes.budget.used.load(Ordering::SeqCst) <= HELD_MAX);
        shut.open();
        for _ in 0..41 {
            let (all, held) = answers.recv_timeout(SOON).unwrap();
            assert_eq!(all, [Ok(8 * MB), Ok(0)]);
            drop(held);
        }
        // One that is larger than all may take goes alone.
        let large = ask(2 * HELD_MAX);
        let (_, held) = answers.recv_timeout(SOON).unwrap();
        assert_eq!(held.unwrap().bytes, 2 * HELD_MAX);
        assert_eq!(lanes.budget.used.load(Ordering::SeqCst), 0);
        drop((first, more, large));
    }

    /// Two threads each at least, however many nodes there are.
    #[test]
    fn many_nodes_share_the_threads() {
        let lanes = Lanes::default();
        lanes.size_for(64);
        let shut = Shut::default();
        let nodes: Vec<At> = (0..100).map(node).collect();
        let mut asking = Vec::new();
        let mut done = Vec::new();
        for _ in 0..8 {
            let shut = shut.clone();
            let (tx, rx) = mpsc::channel();
            asking.push(lanes.ask(
                nodes.clone(),
                move |_| {
                    shut.pass();
                    Ok(())
                },
                move |answers| tx.send(answers.len()).unwrap(),
            ));
            done.push(rx);
        }
        for lane in lanes.lanes.lock().values() {
            assert_eq!(lane.queue.lock().threads, THREADS_MAX / 100);
        }
        shut.open();
        for rx in done {
            assert_eq!(rx.recv_timeout(SOON).unwrap(), 100);
        }
    }

    /// Once its client has shut its side, a question waits a second for its
    /// turn, and is refused then.
    #[test]
    fn a_question_of_a_client_that_shut_its_side_does_not_stay() {
        let lanes = narrow();
        let shut = Shut::default();
        let mut held = Vec::new();
        for _ in 0..2 {
            let shut = shut.clone();
            held.push(lanes.ask(
                vec![node(1)],
                move |_| {
                    shut.pass();
                    Ok(())
                },
                |_| {},
            ));
        }
        let (tx, rx) = mpsc::channel();
        let asking = lanes.ask(
            vec![node(1)],
            |_| Ok(()),
            move |answers| tx.send(answers).unwrap(),
        );
        asking.client_shut();
        std::thread::sleep(SHUT_MAX + Duration::from_millis(100));
        shut.open();
        let answers = rx.recv_timeout(SOON).unwrap();
        assert!(answers[0].as_ref().unwrap_err().contains("client"));
    }
}
