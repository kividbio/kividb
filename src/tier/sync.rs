//! The locks and atomics of the disk store, or Loom's in its model tests.

#[cfg(not(all(test, kividb_loom)))]
pub use parking_lot::{Condvar, Mutex, MutexGuard, RwLock};
#[cfg(not(all(test, kividb_loom)))]
pub use std::{
    sync::atomic::{AtomicBool, AtomicU64},
    sync::{Arc, mpsc},
    thread::{Thread, park, park_timeout},
};

#[cfg(all(test, kividb_loom))]
pub use loom::{
    sync::atomic::{AtomicBool, AtomicU64},
    sync::{Arc, Condvar, MutexGuard, mpsc},
    thread::{Thread, park},
};
#[cfg(all(test, kividb_loom))]
pub use model::{Mutex, RwLock};

use std::cell::Cell;
use std::fs::File;
use std::io;
use std::time::Instant;

/// Loom's locks, called as `parking_lot`'s are.
#[cfg(all(test, kividb_loom))]
mod model {
    use loom::sync::{MutexGuard, RwLockReadGuard, RwLockWriteGuard};

    #[derive(Debug, Default)]
    pub struct Mutex<T>(loom::sync::Mutex<T>);

    impl<T> Mutex<T> {
        pub fn new(value: T) -> Self {
            Mutex(loom::sync::Mutex::new(value))
        }

        pub fn lock(&self) -> MutexGuard<'_, T> {
            self.0.lock().unwrap()
        }
    }

    pub struct RwLock<T>(loom::sync::RwLock<T>);

    impl<T> RwLock<T> {
        pub fn new(value: T) -> Self {
            RwLock(loom::sync::RwLock::new(value))
        }

        pub fn read(&self) -> RwLockReadGuard<'_, T> {
            self.0.read().unwrap()
        }

        pub fn write(&self) -> RwLockWriteGuard<'_, T> {
            self.0.write().unwrap()
        }
    }
}

/// As [`wait_until`]: in Loom's models only `unpark` ends the wait.
#[cfg(all(test, kividb_loom))]
pub fn park_timeout(_: std::time::Duration) {
    park();
}

/// Waits to be notified, and no longer than `until`. Loom knows no time: in
/// its models only a notification ends the wait.
pub fn wait_until<'a, T>(
    condvar: &Condvar,
    guard: MutexGuard<'a, T>,
    until: Option<Instant>,
) -> MutexGuard<'a, T> {
    #[cfg(all(test, kividb_loom))]
    return {
        let _ = until;
        condvar.wait(guard).unwrap()
    };
    #[cfg(not(all(test, kividb_loom)))]
    {
        let mut guard = guard;
        match until {
            Some(until) => drop(condvar.wait_until(&mut guard, until)),
            None => condvar.wait(&mut guard),
        }
        guard
    }
}

/// The locks of the disk store that are not held during I/O, in the only
/// order a thread takes them. The engine's shard lock comes before them all,
/// but for `Open`, which is not taken with that held.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Level {
    Unlocked,
    /// What takes the next records.
    Open,
    Table,
    Chunk,
    Slot,
    /// An index of the table of segments.
    Index,
    /// What a segment's state is behind.
    Segment,
    /// The reads that wait, and those that are admitted. Taken with no other
    /// held, and none is taken with it.
    Reads,
}

#[cfg(not(all(test, kividb_loom)))]
thread_local! {
    static HELD: Cell<Level> = const { Cell::new(Level::Unlocked) };
}
#[cfg(all(test, kividb_loom))]
loom::thread_local! {
    static HELD: Cell<Level> = Cell::new(Level::Unlocked);
}

/// Kept for as long as a lock of its level is held. In debug builds, a lock
/// taken out of order, or a second one of the same level, panics.
pub struct Order {
    before: Level,
}

impl Order {
    #[inline]
    pub fn enter(level: Level) -> Self {
        if !cfg!(debug_assertions) {
            return Order { before: level };
        }
        let before = HELD.with(Cell::get);
        assert!(before < level, "{level:?} locked with {before:?} held");
        HELD.with(|held| held.set(level));
        Order { before }
    }
}

impl Drop for Order {
    #[inline]
    fn drop(&mut self) {
        if cfg!(debug_assertions) {
            HELD.with(|held| held.set(self.before));
        }
    }
}

/// For what waits for the disk: in debug builds, panics with one of the locks
/// held.
pub fn assert_unlocked() {
    if cfg!(debug_assertions) {
        let held = HELD.with(Cell::get);
        assert!(held == Level::Unlocked, "a wait with {held:?} held");
    }
}

#[cfg(all(test, kividb_loom))]
loom::lazy_static! {
    static ref FILES: loom::sync::atomic::AtomicUsize = Default::default();
}

/// Right before a segment's file is read or written. Loom does not see files:
/// it runs threads in every order they come here.
#[inline]
pub fn before_file_access() {
    #[cfg(all(test, kividb_loom))]
    FILES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Loom's models sync no file: that would take hours and show nothing more.
pub fn sync_data(file: &File) -> io::Result<()> {
    before_file_access();
    match cfg!(all(test, kividb_loom)) {
        true => Ok(()),
        false => file.sync_data(),
    }
}
