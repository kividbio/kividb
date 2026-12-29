//! Reads that are answered later: those that wait to be admitted, in the
//! order they came, and those that are, each for a thread that reads it.
//!
//! - A read that waits holds its pin: no memory for its record, and no place
//!   among the admitted. At its deadline it fails with `WouldBlock`.
//! - One that is admitted holds its pin, its place and its bytes until the
//!   system call that reads it has returned, whoever stopped waiting for it.
//!   Its deadline is behind it: how long the disk takes is not bounded here.
//! - One that is done holds nothing here by the time it is answered. The
//!   record then belongs to who asked for it: it still counts as allocated
//!   (`memory_use`), but no longer towards [`ReadLimits::bytes`]. Otherwise a
//!   thread that has answers it did not look at yet could wait for a read
//!   that waits for their bytes.

use super::sync::{Condvar, Level, Mutex, MutexGuard, Order, assert_unlocked, wait_until};
use super::{Buf, Completer, Completion, completion};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

/// How much is read at once, and how much waits for that.
#[derive(Clone, Copy, Debug)]
pub struct ReadLimits {
    /// The threads that read, a record at a time each.
    pub threads: usize,
    /// The reads admitted at once. Never more are than there are threads: an
    /// admitted read has no deadline any more, so it waits for no thread.
    pub admitted: usize,
    /// The bytes of the records that are being read, headers included. The
    /// longest record has to fit.
    pub bytes: u64,
    /// The reads that wait to be admitted. One more is refused: it fails with
    /// `WouldBlock` at once, whatever its deadline.
    pub waiting: usize,
}

impl ReadLimits {
    fn have_room(&self, reading: usize, bytes: u64) -> bool {
        reading < self.admitted.min(self.threads) && bytes <= self.bytes
    }
}

/// `P` holds a record where it is.
pub struct Reads<P> {
    limits: ReadLimits,
    /// Held for no longer than it takes to change it: not while a record is
    /// read, a pin is dropped or a read is answered.
    queue: Mutex<Queue<P>>,
    /// Told of each admitted read, and of the end.
    admitted: Condvar,
    /// Told of a deadline before all others, and of the end.
    deadline: Condvar,
}

struct Queue<P> {
    /// By the order they came in.
    waiting: BTreeMap<u64, Waiting<P>>,
    /// Of the same reads, with that order.
    deadlines: BTreeSet<(Instant, u64)>,
    came: u64,
    /// Those that no thread has taken yet.
    admitted: VecDeque<Request<P>>,
    /// Of all admitted reads, until their system calls have returned.
    reading: usize,
    bytes: u64,
    /// Those that found as many waiting as may.
    refused: u64,
    stopped: bool,
}

struct Waiting<P> {
    deadline: Instant,
    request: Request<P>,
}

/// Its pin goes before it is answered, also when it is only dropped.
struct Request<P> {
    pinned: P,
    bytes: u64,
    completer: Completer<Buf>,
}

impl<P> Request<P> {
    fn fail(self, kind: io::ErrorKind) {
        drop(self.pinned);
        self.completer.complete(Err(kind.into()));
    }
}

impl<P> Reads<P> {
    /// `InvalidInput` when nothing would be read, or not a record of
    /// `longest` bytes.
    pub fn new(limits: ReadLimits, longest: u32) -> io::Result<Self> {
        if !limits.have_room(0, longest.into()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Reads {
            limits,
            queue: Mutex::new(Queue {
                waiting: BTreeMap::new(),
                deadlines: BTreeSet::new(),
                came: 0,
                admitted: VecDeque::new(),
                reading: 0,
                bytes: 0,
                refused: 0,
                stopped: false,
            }),
            admitted: Condvar::new(),
            deadline: Condvar::new(),
        })
    }

    /// The lock is the only one its thread has.
    fn lock(&self) -> (MutexGuard<'_, Queue<P>>, Order) {
        assert_unlocked();
        let order = Order::enter(Level::Reads);
        (self.queue.lock(), order)
    }

    /// Reads a record that takes `bytes`, its header included. Never waits.
    /// With room and nobody before it, it is admitted whatever its deadline.
    pub fn read(&self, pinned: P, bytes: u32, deadline: Instant) -> Completion<Buf> {
        let (completer, completion) = completion();
        let request = Request {
            pinned,
            bytes: bytes.into(),
            completer,
        };
        let refused = {
            let (mut queue, _order) = self.lock();
            let bytes = queue.bytes + request.bytes;
            if queue.stopped {
                Some((request, io::ErrorKind::BrokenPipe))
            } else if queue.waiting.is_empty() && self.limits.have_room(queue.reading, bytes) {
                self.admit(&mut queue, request);
                None
            } else if queue.waiting.len() < self.limits.waiting {
                self.keep_waiting(&mut queue, request, deadline);
                None
            } else {
                queue.refused += 1;
                Some((request, io::ErrorKind::WouldBlock))
            }
        };
        if let Some((request, kind)) = refused {
            request.fail(kind);
        }
        completion
    }

    fn admit(&self, queue: &mut Queue<P>, request: Request<P>) {
        queue.reading += 1;
        queue.bytes += request.bytes;
        queue.admitted.push_back(request);
        self.admitted.notify_one();
    }

    fn keep_waiting(&self, queue: &mut Queue<P>, request: Request<P>, deadline: Instant) {
        let at = queue.came;
        queue.came += 1;
        queue.waiting.insert(at, Waiting { deadline, request });
        queue.deadlines.insert((deadline, at));
        if queue.deadlines.first() == Some(&(deadline, at)) {
            self.deadline.notify_one();
        }
    }

    /// To be called whenever a place or bytes are given back, or the first
    /// read that waits is gone. None goes before one that came earlier, though
    /// it would fit: a long record would wait for as long as short ones come.
    ///
    /// Deadlines are not looked at: a read past its own that gets a place before
    /// [`expire`] fails it is read. A value a moment late is better than none.
    ///
    /// [`expire`]: Reads::expire
    fn admit_waiting(&self, queue: &mut Queue<P>) {
        while let Some(first) = queue.waiting.first_entry() {
            let bytes = queue.bytes + first.get().request.bytes;
            if !self.limits.have_room(queue.reading, bytes) {
                break;
            }
            let (at, Waiting { deadline, request }) = first.remove_entry();
            queue.deadlines.remove(&(deadline, at));
            self.admit(queue, request);
        }
    }

    /// The next admitted read, once there is one. `None` after [`stop`] when
    /// none is left.
    ///
    /// [`stop`]: Reads::stop
    fn next(&self) -> Option<Admitted<'_, P>> {
        let (mut queue, _order) = self.lock();
        loop {
            if let Some(request) = queue.admitted.pop_front() {
                let place = Place {
                    reads: self,
                    bytes: request.bytes,
                };
                return Some(Admitted {
                    pinned: request.pinned,
                    place,
                    completer: request.completer,
                });
            }
            if queue.stopped {
                return None;
            }
            queue = wait_until(&self.admitted, queue, None);
        }
    }

    /// What each of [`ReadLimits::threads`] threads does.
    pub fn read_until_stopped(&self, read: impl Fn(&P) -> io::Result<Buf>) {
        while let Some(admitted) = self.next() {
            // A panic has been reported, and drops what the read held, which
            // answers it. The thread is still counted on.
            let _ = catch_unwind(AssertUnwindSafe(|| admitted.finish(&read)));
        }
    }

    /// Fails the reads whose deadline is not after `now`, or some of them:
    /// whether there were any.
    fn expire(&self, now: Instant) -> bool {
        const AT_ONCE: usize = 64;
        let mut expired = Vec::new();
        {
            let (mut queue, _order) = self.lock();
            while expired.len() < AT_ONCE
                && let Some(&(deadline, at)) = queue.deadlines.first()
                && deadline <= now
            {
                queue.deadlines.pop_first();
                expired.extend(queue.waiting.remove(&at));
            }
            if !expired.is_empty() {
                self.admit_waiting(&mut queue);
            }
        }
        let any = !expired.is_empty();
        for waiting in expired {
            waiting.request.fail(io::ErrorKind::WouldBlock);
        }
        any
    }

    /// What one more thread does. It never waits for the disk, so reads fail in
    /// time though every other thread is stuck in one.
    pub fn expire_until_stopped(&self) {
        loop {
            if self.expire(Instant::now()) {
                continue;
            }
            let (queue, _order) = self.lock();
            if queue.stopped {
                return;
            }
            let first = queue.deadlines.first().map(|&(deadline, _)| deadline);
            drop(wait_until(&self.deadline, queue, first));
        }
    }

    /// Fails what waits, and what comes from now on, with `BrokenPipe`. What is
    /// admitted is still read: the threads end after that, which takes as long
    /// as the disk does.
    pub fn stop(&self) {
        let waiting = {
            let (mut queue, _order) = self.lock();
            queue.stopped = true;
            queue.deadlines.clear();
            self.admitted.notify_all();
            self.deadline.notify_all();
            std::mem::take(&mut queue.waiting)
        };
        drop(waiting);
    }

    /// Reads admitted and not yet done, and those refused so far because too
    /// many waited.
    pub fn counts(&self) -> (u64, u64) {
        let (queue, _order) = self.lock();
        (queue.reading as u64, queue.refused)
    }
}

/// A read that a thread has taken. What it holds goes in this order, also when
/// reading panics.
struct Admitted<'a, P> {
    pinned: P,
    place: Place<'a, P>,
    completer: Completer<Buf>,
}

impl<P> Admitted<'_, P> {
    fn finish(self, read: impl Fn(&P) -> io::Result<Buf>) {
        let answer = read(&self.pinned);
        drop(self.pinned);
        drop(self.place);
        self.completer.complete(answer);
    }
}

/// An admitted read's place and its bytes, given back when this is dropped.
struct Place<'a, P> {
    reads: &'a Reads<P>,
    bytes: u64,
}

impl<P> Drop for Place<'_, P> {
    fn drop(&mut self) {
        let (mut queue, _order) = self.reads.lock();
        queue.reading -= 1;
        queue.bytes -= self.bytes;
        self.reads.admit_waiting(&mut queue);
    }
}

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;
    use std::io::ErrorKind::{BrokenPipe, InvalidInput, Other, WouldBlock};
    use std::pin::Pin;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
    use std::sync::{Arc, mpsc};
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::Duration;

    /// A key, held for as long as there is another of these.
    type Key = Arc<u64>;

    const LIMITS: ReadLimits = ReadLimits {
        threads: 2,
        admitted: 2,
        bytes: 100,
        waiting: 1000,
    };

    fn new(limits: ReadLimits) -> Reads<Key> {
        Reads::new(limits, 100).unwrap()
    }

    fn later(seconds: u64) -> Instant {
        Instant::now() + Duration::from_secs(seconds)
    }

    /// Waiting, admitted, and the bytes of those.
    fn state(reads: &Reads<Key>) -> (usize, usize, u64) {
        let (queue, _order) = reads.lock();
        assert_eq!(queue.waiting.len(), queue.deadlines.len());
        (queue.waiting.len(), queue.reading, queue.bytes)
    }

    /// A read that a thread takes now.
    fn take(reads: &Reads<Key>) -> Admitted<'_, Key> {
        assert!(!reads.lock().0.admitted.is_empty(), "none is admitted");
        reads.next().unwrap()
    }

    fn give(key: &Key) -> io::Result<Buf> {
        Ok(Buf::new(key.to_le_bytes()))
    }

    /// The key it was for.
    fn finish(admitted: Admitted<'_, Key>) -> u64 {
        let key = *admitted.pinned;
        admitted.finish(give);
        key
    }

    fn key_of(answer: io::Result<Buf>) -> u64 {
        u64::from_le_bytes((*answer.unwrap()).try_into().unwrap())
    }

    fn kind(answer: Option<io::Result<Buf>>) -> io::ErrorKind {
        answer.expect("it is answered").unwrap_err().kind()
    }

    /// Without waiting for it.
    fn answer(completion: &mut Completion<Buf>) -> Option<io::Result<Buf>> {
        match Pin::new(completion).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(answer) => Some(answer),
            Poll::Pending => None,
        }
    }

    /// Runs the threads of `reads` around `run`, which ends with their end.
    fn with_threads<T>(
        reads: &Reads<Key>,
        read: impl Fn(&Key) -> io::Result<Buf> + Sync,
        run: impl FnOnce() -> T,
    ) -> T {
        std::thread::scope(|scope| {
            struct Stop<'a>(&'a Reads<Key>);
            impl Drop for Stop<'_> {
                fn drop(&mut self) {
                    self.0.stop();
                }
            }
            for _ in 0..reads.limits.threads {
                scope.spawn(|| reads.read_until_stopped(&read));
            }
            scope.spawn(|| reads.expire_until_stopped());
            let _stop = Stop(reads);
            run()
        })
    }

    #[test]
    fn limits_that_let_nothing_be_read_are_refused() {
        for refused in [
            ReadLimits {
                threads: 0,
                ..LIMITS
            },
            ReadLimits {
                admitted: 0,
                ..LIMITS
            },
            ReadLimits {
                bytes: 99,
                ..LIMITS
            },
        ] {
            let error = Reads::<Key>::new(refused, 100).err().unwrap();
            assert_eq!(error.kind(), InvalidInput, "{refused:?}");
        }
        new(ReadLimits {
            waiting: 0,
            ..LIMITS
        });
    }

    #[test]
    fn a_read_is_admitted_while_there_is_room() {
        let past = Instant::now();
        for (threads, admitted, bytes, room) in [
            (3, 8, 10, 3),
            (8, 3, 10, 3),
            (8, 8, 30, 3),
            (8, 8, 33, 3),
            (8, 8, 34, 2),
            (8, 8, 100, 1),
        ] {
            let reads = new(ReadLimits {
                threads,
                admitted,
                ..LIMITS
            });
            let mut asked: Vec<_> = (0..4)
                .map(|key| reads.read(Key::new(key), bytes, past))
                .collect();
            let held = room as u64 * u64::from(bytes);
            assert_eq!(state(&reads), (4 - room, room, held));
            assert!(reads.expire(Instant::now()));
            assert_eq!(state(&reads), (0, room, held));
            for (key, completion) in asked.iter_mut().enumerate() {
                if key < room {
                    assert_eq!(finish(take(&reads)), key as u64);
                    assert_eq!(key_of(answer(completion).unwrap()), key as u64);
                } else {
                    assert_eq!(kind(answer(completion)), WouldBlock);
                }
            }
            assert_eq!(state(&reads), (0, 0, 0));
        }
    }

    /// Short records go on coming, and there is always room for one of them.
    #[test]
    fn a_long_record_waits_for_none_that_came_after_it() {
        let reads = new(ReadLimits {
            threads: 8,
            admitted: 8,
            ..LIMITS
        });
        let mut asked = Vec::new();
        let mut ask = |key, bytes| asked.push(reads.read(Key::new(key), bytes, later(60)));
        (0..4).for_each(|key| ask(key, 10));
        ask(4, 100);
        (5..9).for_each(|key| ask(key, 10));
        for key in 0..4 {
            assert_eq!(finish(take(&reads)), key);
            ask(9 + key, 10);
            let short = 3 - key as usize;
            match short {
                0 => assert_eq!(state(&reads), (8, 1, 100)),
                _ => assert_eq!(state(&reads), (6 + key as usize, short, 10 * short as u64)),
            }
        }
        for key in 4..13 {
            assert_eq!(finish(take(&reads)), key);
        }
        assert_eq!(state(&reads), (0, 0, 0));
        for (key, completion) in (0..).zip(&mut asked) {
            assert_eq!(key_of(answer(completion).unwrap()), key);
        }
    }

    #[test]
    fn a_read_that_waits_fails_at_its_deadline_wherever_it_is() {
        let reads = new(LIMITS);
        let (soon, late) = (later(10), later(60));
        let keys: Vec<_> = (0..6).map(Key::new).collect();
        let ask = |key: usize, bytes, deadline| reads.read(keys[key].clone(), bytes, deadline);
        let _first = ask(0, 60, soon);
        // Does not fit, and holds up those behind it.
        let mut front = ask(1, 90, soon + Duration::from_secs(1));
        let mut asked = [ask(2, 30, late), ask(3, 5, soon), ask(4, 5, late)];
        assert_eq!(state(&reads), (4, 1, 60));

        assert!(!reads.expire(soon - Duration::from_millis(1)));
        assert!(reads.expire(soon));
        assert_eq!(kind(answer(&mut asked[1])), WouldBlock);
        assert_eq!(Arc::strong_count(&keys[3]), 1, "its pin is gone");
        assert_eq!(state(&reads), (3, 1, 60), "the front still does not fit");
        assert!(answer(&mut front).is_none());

        assert!(reads.expire(soon + Duration::from_secs(1)));
        assert_eq!(kind(answer(&mut front)), WouldBlock);
        // One place was free all the time.
        assert_eq!(state(&reads), (1, 2, 90));
        assert_eq!(finish(take(&reads)), 0);
        assert_eq!([(); 2].map(|()| finish(take(&reads))), [2, 4]);
        assert!(!reads.expire(late + Duration::from_secs(1)));
        assert_eq!(state(&reads), (0, 0, 0));
    }

    #[test]
    fn many_deadlines_pass_at_once() {
        let reads = new(LIMITS);
        let _admitted = reads.read(Key::new(0), 100, later(60));
        let past = Instant::now();
        let mut asked: Vec<_> = (1..=200)
            .map(|key| reads.read(Key::new(key), 1, past))
            .collect();
        while reads.expire(past) {}
        assert_eq!(state(&reads), (0, 1, 100));
        assert_eq!(reads.counts(), (1, 0), "they were not refused");
        assert!(
            asked
                .iter_mut()
                .all(|asked| kind(answer(asked)) == WouldBlock)
        );
    }

    #[test]
    fn no_more_wait_than_may() {
        let reads = new(ReadLimits {
            waiting: 2,
            ..LIMITS
        });
        let keys: Vec<_> = (0..6).map(Key::new).collect();
        let ask = |key: usize| reads.read(keys[key].clone(), 50, later(60));
        let _asked = [0, 1, 2, 3].map(ask);
        assert_eq!(state(&reads), (2, 2, 100));
        assert_eq!(kind(answer(&mut ask(4))), WouldBlock);
        assert_eq!(Arc::strong_count(&keys[4]), 1);
        assert_eq!(state(&reads), (2, 2, 100));
        finish(take(&reads));
        assert!(answer(&mut ask(5)).is_none());
        assert_eq!(state(&reads), (2, 2, 100));
    }

    /// All are of one segment. No read ends and no answer is dropped before the
    /// last is refused.
    #[test]
    fn a_refused_read_keeps_nothing() {
        let reads = new(ReadLimits {
            waiting: 3,
            ..LIMITS
        });
        let segment = Key::new(7);
        let ask = || reads.read(segment.clone(), 50, later(60));
        let mut accepted = [(); 5].map(|()| ask());
        let mut refused = Vec::new();
        for n in 1..=100 {
            refused.push(ask());
            assert_eq!(Arc::strong_count(&segment), 1 + accepted.len());
            assert_eq!(state(&reads), (3, 2, 100));
            assert_eq!(reads.counts(), (2, n));
        }
        for (ended, completion) in (1..).zip(&mut accepted) {
            assert_eq!(finish(take(&reads)), 7);
            assert_eq!(key_of(answer(completion).unwrap()), 7);
            assert_eq!(Arc::strong_count(&segment), 6 - ended);
        }
        assert_eq!((state(&reads), reads.counts()), ((0, 0, 0), (0, 100)));
        for completion in &mut refused {
            assert_eq!(kind(answer(completion)), WouldBlock);
        }
    }

    #[test]
    fn each_refusal_is_counted_once() {
        let reads = new(ReadLimits {
            waiting: 2,
            ..LIMITS
        });
        let refused = AtomicU64::new(0);
        with_threads(&reads, give, || {
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        for _ in 0..1000 {
                            let asked =
                                [1, 2, 3].map(|key| reads.read(Key::new(key), 50, later(60)));
                            for (key, completion) in (1..).zip(asked) {
                                match completion.wait() {
                                    Err(e) if e.kind() == WouldBlock => {
                                        refused.fetch_add(1, SeqCst);
                                    }
                                    answer => assert_eq!(key_of(answer), key),
                                }
                            }
                        }
                    });
                }
            });
        });
        let refused = refused.into_inner();
        assert_ne!(refused, 0, "else this shows nothing");
        assert_eq!(reads.counts(), (0, refused));
    }

    /// Nobody waits for it any more, and its deadline is long past.
    #[test]
    fn an_admitted_read_keeps_what_it_holds_until_it_ends() {
        let reads = new(LIMITS);
        let key = Key::new(1);
        drop(reads.read(key.clone(), 80, Instant::now()));
        let mut behind = reads.read(Key::new(2), 80, later(60));
        assert!(!reads.expire(later(30)));
        assert_eq!((state(&reads), Arc::strong_count(&key)), ((1, 1, 80), 2));
        let taken = take(&reads);
        taken.finish(|key| {
            assert_eq!((state(&reads), Arc::strong_count(key)), ((1, 1, 80), 2));
            give(key)
        });
        assert_eq!((state(&reads), Arc::strong_count(&key)), ((0, 1, 80), 1));
        assert!(answer(&mut behind).is_none());
        finish(take(&reads));
        assert_eq!(key_of(answer(&mut behind).unwrap()), 2);
    }

    /// Whoever is told of an answer may begin another read, there and then: no
    /// lock is held, and the pin, the place and the bytes are free.
    #[test]
    fn a_read_holds_nothing_once_it_is_answered() {
        type State = (usize, usize, u64);
        struct Told {
            reads: Arc<Reads<Key>>,
            key: Key,
            seen: Mutex<Vec<(usize, State)>>,
        }
        impl Wake for Told {
            fn wake(self: Arc<Self>) {
                let seen = (Arc::strong_count(&self.key), state(&self.reads));
                drop(self.reads.read(Key::new(9), 1, later(60)));
                self.seen.lock().push(seen);
            }
        }
        /// The second is what another read holds, which this one waits for.
        type End = (fn(&Reads<Key>), State);
        let ends: [End; 5] = [
            (|reads| take(reads).finish(give), (0, 0, 0)),
            (
                |reads| take(reads).finish(|_| Err(io::ErrorKind::OutOfMemory.into())),
                (0, 0, 0),
            ),
            (
                |reads| {
                    let broken = || take(reads).finish(|_| panic!("it is broken"));
                    catch_unwind(AssertUnwindSafe(broken)).unwrap_err();
                },
                (0, 0, 0),
            ),
            (|reads| assert!(reads.expire(later(60))), (0, 1, 100)),
            (Reads::stop, (0, 1, 100)),
        ];
        for (end, left) in ends {
            let reads = Arc::new(new(LIMITS));
            let _before = (left.1 > 0).then(|| reads.read(Key::new(0), 100, later(60)));
            let told = Arc::new(Told {
                reads: reads.clone(),
                key: Key::new(1),
                seen: Mutex::default(),
            });
            let mut asked = reads.read(told.key.clone(), 100, later(30));
            let waker = Waker::from(told.clone());
            let polled = Pin::new(&mut asked).poll(&mut Context::from_waker(&waker));
            assert!(polled.is_pending());
            end(&reads);
            assert_eq!(*told.seen.lock(), [(1, left)]);
            assert!(answer(&mut asked).is_some());
        }
    }

    /// What the answers take is not for the reads to wait for: whoever has them
    /// may be who waits.
    #[test]
    fn answers_that_nobody_takes_hold_up_nothing() {
        let reads = new(LIMITS);
        with_threads(&reads, give, || {
            let asked: Vec<_> = (0..50)
                .map(|key| reads.read(Key::new(key), 100, later(60)))
                .collect();
            assert_eq!(key_of(reads.read(Key::new(50), 100, later(60)).wait()), 50);
            for (key, completion) in (0..).zip(asked) {
                assert_eq!(key_of(completion.wait()), key);
            }
        });
    }

    #[test]
    fn a_read_that_fails_or_panics_costs_no_place_and_no_thread() {
        let reads = new(LIMITS);
        let read = |key: &Key| match **key % 3 {
            0 => Err(io::Error::other("the disk is broken")),
            1 => panic!("so is the program"),
            _ => give(key),
        };
        with_threads(&reads, read, || {
            for key in 0..30 {
                let answer = reads.read(Key::new(key), 100, later(60)).wait();
                match key % 3 {
                    0 => assert_eq!(answer.unwrap_err().kind(), Other),
                    1 => assert_eq!(answer.unwrap_err().kind(), BrokenPipe),
                    _ => assert_eq!(key_of(answer), key),
                }
                assert_eq!(state(&reads), (0, 0, 0));
            }
        });
    }

    #[test]
    fn what_is_admitted_is_read_after_a_stop() {
        let reads = new(LIMITS);
        let keys: Vec<_> = (0..4).map(Key::new).collect();
        let ask = |key: usize| reads.read(keys[key].clone(), 50, later(60));
        let mut asked = [0, 1, 2].map(ask);
        let taken = take(&reads);
        reads.stop();
        assert_eq!(kind(answer(&mut asked[2])), BrokenPipe);
        assert_eq!(kind(answer(&mut ask(3))), BrokenPipe);
        assert_eq!([2, 3].map(|key| Arc::strong_count(&keys[key])), [1, 1]);
        assert_eq!(state(&reads), (0, 2, 100));
        assert_eq!([finish(taken), finish(take(&reads))], [0, 1]);
        assert!(reads.next().is_none());
        for (key, completion) in (0..).zip(&mut asked[..2]) {
            assert_eq!(key_of(answer(completion).unwrap()), key);
        }
        assert_eq!((state(&reads), reads.counts()), ((0, 0, 0), (0, 0)));
        reads.expire_until_stopped();
    }

    /// Reads that end when the test says so.
    struct Stuck {
        /// The keys of those begun.
        begun: mpsc::Receiver<u64>,
        begins: mpsc::Sender<u64>,
        gate: std::sync::RwLock<()>,
    }

    impl Stuck {
        fn new() -> Self {
            let (begins, begun) = mpsc::channel();
            Stuck {
                begun,
                begins,
                gate: Default::default(),
            }
        }
    }

    /// Every thread that reads is stuck for as long as the test likes.
    #[test]
    fn deadlines_are_kept_while_the_disk_is_stuck() {
        let reads = &new(LIMITS);
        let Stuck {
            begun,
            begins,
            gate,
        } = Stuck::new();
        let shut = gate.write().unwrap();
        let read = |key: &Key| {
            begins.send(**key).unwrap();
            drop(gate.read().unwrap());
            give(key)
        };
        with_threads(reads, read, move || {
            let stuck = [0, 1].map(|key| reads.read(Key::new(key), 10, Instant::now()));
            let mut keys = [(); 2].map(|()| begun.recv().unwrap());
            keys.sort();
            assert_eq!(keys, [0, 1]);
            // The thread for the deadlines waits for this one first.
            let mut snapshot = reads.read(Key::new(2), 10, later(60));
            std::thread::sleep(Duration::from_millis(20));
            for after in [40, 5, 20] {
                let deadline = Instant::now() + Duration::from_millis(after);
                let error = reads.read(Key::new(3), 10, deadline).wait().unwrap_err();
                assert_eq!(error.kind(), WouldBlock);
                assert!(Instant::now() >= deadline);
            }
            assert_eq!(state(reads), (1, 2, 20));
            assert!(answer(&mut snapshot).is_none());
            drop(shut);
            for (key, completion) in (0..).zip(stuck.into_iter().chain([snapshot])) {
                assert_eq!(key_of(completion.wait()), key);
            }
        });
    }

    /// Commands, a snapshot and a sweep ask for records of all lengths. What is
    /// read at once stays within the limits, and each gets its own.
    #[test]
    fn what_is_read_at_once_is_bounded() {
        const LIMIT: ReadLimits = ReadLimits {
            threads: 8,
            admitted: 6,
            bytes: 64 << 10,
            waiting: 1000,
        };
        let reads = Reads::new(LIMIT, 64 << 10).unwrap();
        let (at_once, bytes) = (AtomicUsize::new(0), AtomicU64::new(0));
        let (most, most_bytes) = (AtomicUsize::new(0), AtomicU64::new(0));
        // A key is also its record's length.
        let read = |key: &Key| {
            most.fetch_max(at_once.fetch_add(1, SeqCst) + 1, SeqCst);
            most_bytes.fetch_max(bytes.fetch_add(**key, SeqCst) + **key, SeqCst);
            std::thread::sleep(Duration::from_micros(200));
            at_once.fetch_sub(1, SeqCst);
            bytes.fetch_sub(**key, SeqCst);
            give(key)
        };
        with_threads(&reads, read, || {
            std::thread::scope(|scope| {
                for (together, seconds, len) in [(32, 60, 20 << 10), (64, 5, 1 << 10), (1, 5, 100)]
                {
                    let reads = &reads;
                    scope.spawn(move || {
                        for round in 0..20 {
                            let keys = (0..together).map(|n| len + round * together + n);
                            let asked: Vec<_> = keys
                                .map(|key| {
                                    (key, reads.read(Key::new(key), key as u32, later(seconds)))
                                })
                                .collect();
                            for (key, completion) in asked {
                                assert_eq!(key_of(completion.wait()), key);
                            }
                        }
                    });
                }
            });
        });
        assert_eq!(state(&reads), (0, 0, 0));
        let most = most.into_inner();
        assert!((4..=6).contains(&most), "{most}");
        let most_bytes = most_bytes.into_inner();
        assert!((40 << 10..=64 << 10).contains(&most_bytes), "{most_bytes}");
    }
}

/// `RUSTFLAGS="--cfg kividb_loom" cargo test --release --lib tier::reads`
#[cfg(all(test, kividb_loom))]
mod loom_tests {
    use super::super::disk::loom_tests::wait;
    use super::*;
    use loom::sync::Arc;
    use loom::thread;
    use std::io::ErrorKind::{BrokenPipe, WouldBlock};
    use std::time::Duration;

    fn explore(
        admitted: usize,
        waiting: usize,
        run: impl Fn(Arc<Reads<u8>>) + Send + Sync + 'static,
    ) {
        let limits = ReadLimits {
            threads: admitted,
            admitted,
            bytes: 10,
            waiting,
        };
        let mut model = loom::model::Builder::new();
        model.preemption_bound = Some(3);
        model.check(move || run(Arc::new(Reads::new(limits, 10).unwrap())));
    }

    fn later() -> Instant {
        Instant::now() + Duration::from_secs(1000)
    }

    /// A thread that reads. Loom's own panics end the model here.
    fn reader(reads: &Arc<Reads<u8>>) -> thread::JoinHandle<()> {
        let reads = reads.clone();
        thread::spawn(move || {
            while let Some(admitted) = reads.next() {
                admitted.finish(|key| Ok(Buf::new([*key])));
            }
        })
    }

    fn check_empty(reads: &Reads<u8>) {
        let (queue, _order) = reads.lock();
        assert!(queue.waiting.is_empty() && queue.deadlines.is_empty());
        assert!(queue.admitted.is_empty());
        assert_eq!((queue.reading, queue.bytes), (0, 0));
    }

    /// Two ask at once, and there is room for one.
    #[test]
    fn a_read_that_waits_is_admitted_when_another_ends() {
        for threads in [1, 2] {
            explore(threads, 10, move |reads| {
                let readers: Vec<_> = (0..threads).map(|_| reader(&reads)).collect();
                let other = {
                    let reads = reads.clone();
                    thread::spawn(move || {
                        assert_eq!(*wait(reads.read(1, 10, later())).unwrap(), [1]);
                    })
                };
                assert_eq!(*wait(reads.read(2, 10, later())).unwrap(), [2]);
                other.join().unwrap();
                reads.stop();
                readers
                    .into_iter()
                    .for_each(|reader| reader.join().unwrap());
                check_empty(&reads);
            });
        }
    }

    /// The second does not fit beside the first, and its deadline passes as that
    /// ends. The third fits once the second is gone, or is done.
    #[test]
    fn a_read_is_admitted_or_fails_at_its_deadline() {
        explore(2, 10, |reads| {
            let deadline = later();
            let asked = [
                reads.read(1, 5, deadline),
                reads.read(2, 10, deadline),
                reads.read(3, 5, deadline + Duration::from_secs(1)),
            ];
            let reader = reader(&reads);
            let expires = {
                let reads = reads.clone();
                thread::spawn(move || while reads.expire(deadline) {})
            };
            let [first, second, third] = asked.map(wait);
            assert_eq!(*first.unwrap(), [1]);
            match second {
                Ok(read) => assert_eq!(*read, [2]),
                Err(e) => assert_eq!(e.kind(), WouldBlock),
            }
            assert_eq!(*third.unwrap(), [3]);
            expires.join().unwrap();
            reads.stop();
            reader.join().unwrap();
            check_empty(&reads);
        });
    }

    /// Two ask at once, there is room for one, and none may wait.
    #[test]
    fn a_read_is_admitted_or_refused_and_counted() {
        /// Whether it was refused.
        fn ask(reads: &Reads<u8>, key: u8) -> u64 {
            match wait(reads.read(key, 10, later())) {
                Ok(read) => {
                    assert_eq!(*read, [key]);
                    0
                }
                Err(e) => {
                    assert_eq!(e.kind(), WouldBlock);
                    1
                }
            }
        }
        explore(1, 0, |reads| {
            let reader = reader(&reads);
            let other = {
                let reads = reads.clone();
                thread::spawn(move || ask(&reads, 1))
            };
            let refused = ask(&reads, 2) + other.join().unwrap();
            assert!(refused < 2);
            reads.stop();
            reader.join().unwrap();
            assert_eq!(reads.counts(), (0, refused));
            check_empty(&reads);
        });
    }

    /// Every read is answered, and every thread ends, whenever the stop comes.
    #[test]
    fn a_stop_leaves_nobody_waiting() {
        explore(1, 10, |reads| {
            let reader = reader(&reads);
            let expires = {
                let reads = reads.clone();
                thread::spawn(move || reads.expire_until_stopped())
            };
            let asks = {
                let reads = reads.clone();
                thread::spawn(move || {
                    let asked = [1, 2].map(|key| reads.read(key, 10, later()));
                    for (key, answer) in (1..).zip(asked.map(wait)) {
                        match answer {
                            Ok(read) => assert_eq!(*read, [key]),
                            Err(e) => assert_eq!(e.kind(), BrokenPipe),
                        }
                    }
                })
            };
            reads.stop();
            asks.join().unwrap();
            reader.join().unwrap();
            expires.join().unwrap();
            check_empty(&reads);
        });
    }
}
