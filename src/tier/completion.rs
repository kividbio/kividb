//! The answer to work another thread does: awaited by a task, or waited for
//! by a thread.

use parking_lot::Mutex;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

struct State<T> {
    answer: Option<io::Result<T>>,
    /// Whoever waits for the answer.
    waker: Option<Waker>,
}

/// Work that will be done. A dropped one is not cancelled: its answer goes
/// nowhere.
pub struct Completion<T>(Arc<Mutex<State<T>>>);

/// The side that does the work. Dropping it without an answer gives an
/// error, so that nobody waits for good.
pub struct Completer<T>(Option<Arc<Mutex<State<T>>>>);

/// The two ends of one piece of work.
pub fn completion<T>() -> (Completer<T>, Completion<T>) {
    let state = Arc::new(Mutex::new(State {
        answer: None,
        waker: None,
    }));
    (Completer(Some(state.clone())), Completion(state))
}

impl<T> Completer<T> {
    pub fn complete(mut self, answer: io::Result<T>) {
        self.give(answer);
    }

    fn give(&mut self, answer: io::Result<T>) {
        let Some(state) = self.0.take() else { return };
        let waker = {
            let mut state = state.lock();
            state.answer = Some(answer);
            state.waker.take()
        };
        // Not under the lock: a waker may run what waits, here.
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Drop for Completer<T> {
    fn drop(&mut self) {
        self.give(Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "the storage tier stopped before it answered",
        )));
    }
}

impl<T> Completion<T> {
    /// Work already done.
    pub fn ready(answer: io::Result<T>) -> Self {
        Completion(Arc::new(Mutex::new(State {
            answer: Some(answer),
            waker: None,
        })))
    }

    /// Waits on this thread.
    pub fn wait(mut self) -> io::Result<T> {
        struct Unpark(std::thread::Thread);
        impl Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut context = Context::from_waker(&waker);
        loop {
            if let Poll::Ready(answer) = Pin::new(&mut self).poll(&mut context) {
                return answer;
            }
            std::thread::park();
        }
    }
}

impl<T> Future for Completion<T> {
    type Output = io::Result<T>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        // A waker is anyone's code, and the last of one may hold the other
        // end: it is cloned and dropped with the lock free.
        let waker = context.waker().clone();
        let replaced = {
            let mut state = self.0.lock();
            if let Some(answer) = state.answer.take() {
                return Poll::Ready(answer);
            }
            state.waker.replace(waker)
        };
        drop(replaced);
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_thread_waits_for_the_answer() {
        let (completer, completion) = completion();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            completer.complete(Ok(7));
        });
        assert_eq!(completion.wait().unwrap(), 7);
        worker.join().unwrap();
        assert_eq!(Completion::ready(Ok(8)).wait().unwrap(), 8);
    }

    #[test]
    fn work_that_is_dropped_answers_with_an_error() {
        let (completer, completion) = completion::<()>();
        let worker = std::thread::spawn(move || drop(completer));
        assert_eq!(
            completion.wait().unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn a_task_awaits_the_answer() {
        let (completer, completion) = completion();
        let task = tokio::spawn(completion);
        tokio::task::yield_now().await;
        completer.complete(Ok("read"));
        assert_eq!(task.await.unwrap().unwrap(), "read");
    }

    /// Dropped by the second poll, a waker that holds the other end answers
    /// from inside that poll.
    #[test]
    fn a_replaced_waker_may_hold_the_completer() {
        struct Holds(#[allow(dead_code)] Completer<()>);
        #[allow(clippy::manual_noop_waker)] // what matters is what it holds
        impl Wake for Holds {
            fn wake(self: Arc<Self>) {}
        }
        let (completer, mut completion) = completion::<()>();
        let holds = Waker::from(Arc::new(Holds(completer)));
        assert!(
            Pin::new(&mut completion)
                .poll(&mut Context::from_waker(&holds))
                .is_pending()
        );
        drop(holds);
        let _ = Pin::new(&mut completion).poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(
            completion.wait().unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn an_answer_nobody_waits_for_is_dropped() {
        let (completer, completion) = completion();
        drop(completion);
        completer.complete(Ok(1));
    }
}
