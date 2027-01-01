//! Whether demotion is stopped after a failed sync, and the one retry at a time
//! that can end that.
//!
//! The rules are in `docs/design/tiered-storage-disk-architecture.md` (7.3).

use super::sync::{Arc, AtomicBool, Mutex};
use std::io;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// Until the first retry. Each failure after that doubles it, up to
/// [`LONGEST`]. Loom knows no time: in its models a retry waits for none.
const SHORTEST: Duration = match cfg!(all(test, kividb_loom)) {
    true => Duration::ZERO,
    false => Duration::from_millis(100),
};
const LONGEST: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct SyncStop {
    /// Whether `state` has a stop, for appends to see without its lock. Relaxed
    /// is enough: whoever learns of the failure from the segment does so behind
    /// that one's lock, which is taken after this is set.
    is_stopped: AtomicBool,
    /// Taken with a segment's `syncing` or the store's `making` held. No lock is
    /// taken with it.
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Syncs and retries that failed since the store was opened.
    failures: u64,
    stopped: Option<Stopped>,
    /// There is a [`Retry`], maybe of before the latest failure.
    retrying: bool,
}

struct Stopped {
    delay: Duration,
    until: Instant,
}

impl SyncStop {
    /// Nothing while demotion goes on. While it is stopped, `WouldBlock`, or the
    /// retry for the first who asks once the delay has passed.
    pub fn admit(stop: &Arc<Self>) -> io::Result<Option<Retry>> {
        if !stop.is_stopped() {
            return Ok(None);
        }
        let mut state = stop.state.lock();
        let Some(stopped) = &state.stopped else {
            return Ok(None);
        };
        if state.retrying || Instant::now() < stopped.until {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        state.retrying = true;
        Ok(Some(Retry {
            stop: stop.clone(),
            failures: state.failures,
            end: End::Failed,
        }))
    }

    /// Called before anyone can learn of the failure from the segment: whoever
    /// does finds demotion stopped.
    pub fn sync_failed(&self) {
        self.fail(&mut self.state.lock());
    }

    fn fail(&self, state: &mut State) {
        state.failures += 1;
        let longer = |last: &Stopped| (last.delay * 2).min(LONGEST);
        let delay = state.stopped.as_ref().map_or(SHORTEST, longer);
        let until = Instant::now() + delay;
        state.stopped = Some(Stopped { delay, until });
        self.is_stopped.store(true, Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(Relaxed)
    }

    #[cfg(test)]
    pub fn delay(&self) -> Option<Duration> {
        self.state
            .lock()
            .stopped
            .as_ref()
            .map(|stopped| stopped.delay)
    }

    /// Has the delay pass this long from now.
    #[cfg(test)]
    pub fn set_left(&self, left: Duration) {
        if let Some(stopped) = &mut self.state.lock().stopped {
            stopped.until = Instant::now() + left;
        }
    }
}

/// The right to end the stop, which one at a time has. It is taken before the
/// bytes are written whose sync is the retry, and goes with them from owner to
/// owner. Dropping it counts as a failure, so that nobody can keep it.
#[must_use]
pub struct Retry {
    stop: Arc<SyncStop>,
    /// How many there were when it began. With more by its end, its sync says
    /// nothing of the latest.
    failures: u64,
    end: End,
}

enum End {
    Synced,
    NoRoom,
    Failed,
}

impl Retry {
    /// What was written since it began is synced.
    pub fn synced(mut self) {
        self.end = End::Synced;
    }

    /// Nothing was tried: the next one need not wait.
    pub fn no_room(mut self) {
        self.end = End::NoRoom;
    }
}

impl Drop for Retry {
    fn drop(&mut self) {
        let mut state = self.stop.state.lock();
        state.retrying = false;
        if state.failures != self.failures {
            return;
        }
        match self.end {
            End::Synced => {
                state.stopped = None;
                self.stop.is_stopped.store(false, Relaxed);
            }
            End::NoRoom => {}
            End::Failed => self.stop.fail(&mut state),
        }
    }
}

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;

    fn admit(stop: &Arc<SyncStop>) -> Option<Retry> {
        SyncStop::admit(stop).unwrap()
    }

    fn refused(stop: &Arc<SyncStop>) -> bool {
        assert!(stop.is_stopped());
        let refused = SyncStop::admit(stop).err();
        refused.is_some_and(|e| e.kind() == io::ErrorKind::WouldBlock)
    }

    fn retry(stop: &Arc<SyncStop>) -> Retry {
        stop.set_left(Duration::from_secs(3600));
        assert!(refused(stop), "before the delay has passed");
        stop.set_left(Duration::ZERO);
        admit(stop).expect("the retry")
    }

    fn delay(stop: &SyncStop) -> u128 {
        stop.delay().unwrap().as_millis()
    }

    #[test]
    fn each_failure_doubles_the_delay_and_a_success_ends_it() {
        let stop = Arc::<SyncStop>::default();
        assert!(admit(&stop).is_none() && !stop.is_stopped());
        for _ in 0..2 {
            let began = Instant::now();
            stop.sync_failed();
            let until = stop.state.lock().stopped.as_ref().unwrap().until;
            assert!(until >= began + SHORTEST && until <= Instant::now() + SHORTEST);
            let mut delays = vec![delay(&stop)];
            for _ in 0..11 {
                drop(retry(&stop));
                delays.push(delay(&stop));
            }
            assert_eq!(delays[..4], [100, 200, 400, 800]);
            assert_eq!(delays[9..], [51_200, 60_000, 60_000]);
            retry(&stop).synced();
            assert!(admit(&stop).is_none() && !stop.is_stopped());
        }
    }

    #[test]
    fn there_is_one_retry_at_a_time() {
        let stop = Arc::<SyncStop>::default();
        stop.sync_failed();
        let first = retry(&stop);
        stop.set_left(Duration::ZERO);
        assert!(refused(&stop));
        // Also when a failure begins another delay meanwhile.
        stop.sync_failed();
        stop.set_left(Duration::ZERO);
        assert!(refused(&stop));
        drop(first);
        assert!(admit(&stop).is_some());
    }

    #[test]
    fn a_retry_says_nothing_of_a_failure_after_it_began() {
        let stop = Arc::<SyncStop>::default();
        stop.sync_failed();
        let first = retry(&stop);
        stop.sync_failed();
        assert_eq!(delay(&stop), 200);
        first.synced();
        // Nor does it count as another when it fails too.
        let second = retry(&stop);
        stop.sync_failed();
        drop(second);
        assert_eq!(delay(&stop), 400);
        retry(&stop).synced();
        assert!(!stop.is_stopped());
    }

    #[test]
    fn a_retry_with_no_room_leaves_the_delay_as_it_was() {
        let stop = Arc::<SyncStop>::default();
        stop.sync_failed();
        retry(&stop).no_room();
        for _ in 0..3 {
            admit(&stop).expect("at once").no_room();
        }
        assert!(stop.is_stopped());
        assert_eq!(delay(&stop), 100);
    }
}

/// `RUSTFLAGS="--cfg kividb_loom" cargo test --release --lib tier::stop`
#[cfg(all(test, kividb_loom))]
mod loom_tests {
    use super::*;
    use loom::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use loom::thread;

    #[test]
    fn a_failure_during_a_retry_is_not_forgotten() {
        loom::model(|| {
            let stop = Arc::<SyncStop>::default();
            stop.sync_failed();
            let retry = SyncStop::admit(&stop).unwrap().unwrap();
            let other = {
                let stop = stop.clone();
                thread::spawn(move || stop.sync_failed())
            };
            retry.synced();
            other.join().unwrap();
            assert!(stop.is_stopped());
            SyncStop::admit(&stop).unwrap().unwrap().synced();
            assert!(!stop.is_stopped());
        });
    }

    /// However each of them ends, and with a failure at any time.
    #[test]
    fn no_two_retries_are_under_way() {
        loom::model(|| {
            let stop = Arc::<SyncStop>::default();
            stop.sync_failed();
            let under_way = Arc::new(AtomicUsize::new(0));
            let threads = [true, false].map(|synced| {
                let (stop, under_way) = (stop.clone(), under_way.clone());
                thread::spawn(move || {
                    let Ok(Some(retry)) = SyncStop::admit(&stop) else {
                        return;
                    };
                    assert_eq!(under_way.fetch_add(1, Relaxed), 0);
                    under_way.fetch_sub(1, Relaxed);
                    match synced {
                        true => retry.synced(),
                        false => drop(retry),
                    }
                })
            });
            stop.sync_failed();
            for thread in threads {
                thread.join().unwrap();
            }
            assert!(SyncStop::admit(&stop).is_ok(), "nobody has it");
        });
    }
}
