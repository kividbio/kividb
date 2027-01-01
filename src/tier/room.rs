//! How much of `maxdisk` files take, in bytes.
//!
//! The rules are in `docs/design/tiered-storage-disk-specification.md` (8.3).

use super::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

/// What the files may take together.
pub struct Room {
    most: u64,
    /// The sum of the [`Charge`]s there are. More than `most` only by those of
    /// [`Charge::always`].
    taken: Mutex<u64>,
    /// How long those files are now.
    lengths: AtomicU64,
    /// How many there are: each has one [`Charge`].
    files: AtomicU64,
    /// A start, or the load of a full sync: `most` is no bound.
    loading: AtomicBool,
}

impl Room {
    pub fn new(most: u64) -> Self {
        Room {
            most,
            taken: Mutex::new(0),
            lengths: AtomicU64::new(0),
            files: AtomicU64::new(0),
            loading: AtomicBool::new(false),
        }
    }

    /// The bytes of the files there are, each once.
    pub fn lengths(&self) -> u64 {
        self.lengths.load(Relaxed)
    }

    /// What the files may still grow by.
    pub fn to_grow(&self) -> u64 {
        self.taken.lock().saturating_sub(self.lengths())
    }

    pub fn set_loading(&self, loading: bool) {
        self.loading.store(loading, Relaxed);
    }

    pub fn is_loading(&self) -> bool {
        self.loading.load(Relaxed)
    }

    #[cfg(test)]
    pub fn most(&self) -> u64 {
        self.most
    }

    /// How many files have room: the segments, whatever their lengths, and the
    /// manifests.
    pub fn files(&self) -> u64 {
        self.files.load(Relaxed)
    }

    #[cfg(test)]
    pub fn taken(&self) -> u64 {
        *self.taken.lock()
    }
}

/// The room of one file, at the most it may grow to. It is taken before the
/// file is made, and goes with it from owner to owner: a file linked in several
/// directories has several, who share it. Dropping it gives the room back, so
/// whoever has it keeps it for as long as the file is there.
#[must_use]
pub struct Charge {
    room: Arc<Room>,
    bytes: u32,
    /// How long the file is now.
    len: AtomicU32,
}

impl Charge {
    /// Takes this many, or nothing when fewer are left.
    pub fn take(room: &Arc<Room>, bytes: u32) -> Option<Self> {
        let mut taken = room.taken.lock();
        let sum = taken.checked_add(bytes.into());
        *taken = sum.filter(|&sum| sum <= room.most)?;
        drop(taken);
        Some(Self::of(room, bytes))
    }

    fn of(room: &Arc<Room>, bytes: u32) -> Self {
        room.files.fetch_add(1, Relaxed);
        Charge {
            room: room.clone(),
            bytes,
            len: AtomicU32::new(0),
        }
    }

    /// Takes as many as a file has that is there, or has to be: what a start
    /// finds, and the manifest of a checkpoint, whose snapshot is what lets go of
    /// others.
    pub fn always(room: &Arc<Room>, bytes: u32) -> Self {
        *room.taken.lock() += u64::from(bytes);
        Self::of(room, bytes)
    }

    pub fn bytes(&self) -> u32 {
        self.bytes
    }

    #[cfg(all(test, kividb_loom))]
    pub fn room(&self) -> &Room {
        &self.room
    }

    /// How long the file is now.
    pub fn length(&self) -> u32 {
        self.len.load(Relaxed)
    }

    /// The file is this long now. One caller at a time.
    pub fn set_len(&self, len: u32) {
        let before = self.len.swap(len, Relaxed);
        if len >= before {
            self.room.lengths.fetch_add((len - before).into(), Relaxed);
        } else {
            self.room.lengths.fetch_sub((before - len).into(), Relaxed);
        }
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.set_len(0);
        self.room.files.fetch_sub(1, Relaxed);
        *self.room.taken.lock() -= u64::from(self.bytes);
    }
}

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    #[test]
    fn a_charge_is_given_only_where_all_of_it_fits() {
        let room = Arc::new(Room::new(100));
        let take = |len| Charge::take(&room, len);
        assert!(take(101).is_none());
        let first = take(60).unwrap();
        assert!(take(41).is_none());
        assert_eq!(room.taken(), 60, "a refusal takes nothing");
        let second = take(40).unwrap();
        assert!(take(1).is_none());
        drop(first);
        assert_eq!(room.taken(), 40);
        assert!(take(61).is_none());
        let third = take(60).unwrap();
        assert_eq!((second.bytes(), third.bytes(), room.taken()), (40, 60, 100));
        assert_eq!(room.files(), 2);
        let found = Charge::always(&room, 7);
        assert_eq!((room.taken(), room.files()), (107, 3));
        drop((second, third, found));
        assert_eq!((room.taken(), room.files()), (0, 0));
        assert!(Charge::take(&Arc::new(Room::new(0)), 1).is_none());
    }

    #[test]
    fn a_sum_past_the_largest_number_is_refused() {
        let room = Arc::new(Room::new(u64::MAX));
        *room.taken.lock() = u64::MAX - 5;
        assert!(Charge::take(&room, 6).is_none());
        assert!(Charge::take(&room, u32::MAX).is_none());
        let last = Charge::take(&room, 5).unwrap();
        assert_eq!(room.taken(), u64::MAX);
        drop(last);
        assert_eq!(room.taken(), u64::MAX - 5);
    }

    #[test]
    fn threads_never_take_more_than_there_is() {
        const MOST: u64 = 1000;
        let room = Arc::new(Room::new(MOST));
        // Added to after a charge is taken, and taken off before it is dropped.
        let held = AtomicU64::new(0);
        let refused = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for seed in 0..8 {
                let (room, held, refused) = (&room, &held, &refused);
                scope.spawn(move || {
                    let mut rng = StdRng::seed_from_u64(seed);
                    let mut mine = Vec::new();
                    for _ in 0..20_000 {
                        if rng.gen_bool(0.6) {
                            let Some(charge) = Charge::take(room, rng.gen_range(1..400)) else {
                                refused.fetch_add(1, Relaxed);
                                continue;
                            };
                            let len = u64::from(charge.bytes());
                            assert!(held.fetch_add(len, Relaxed) + len <= MOST);
                            mine.push(charge);
                        } else if let Some(charge) = mine.pop() {
                            held.fetch_sub(charge.bytes().into(), Relaxed);
                        }
                    }
                    for charge in mine {
                        held.fetch_sub(charge.bytes().into(), Relaxed);
                    }
                });
            }
        });
        assert!(refused.into_inner() > 0);
        assert_eq!(room.taken(), 0);
    }
}

/// `RUSTFLAGS="--cfg kividb_loom" cargo test --release --lib tier::room`
#[cfg(all(test, kividb_loom))]
mod loom_tests {
    use super::*;
    use loom::thread;

    /// The two that do not fit together leave the third its room all the time,
    /// also while one of them is refused.
    #[test]
    fn a_charge_that_is_refused_takes_no_room_meanwhile() {
        loom::model(|| {
            let room = Arc::new(Room::new(3));
            let others = [(); 2].map(|()| {
                let room = room.clone();
                thread::spawn(move || Charge::take(&room, 2))
            });
            let mine = Charge::take(&room, 1).expect("one of them has two at the most");
            let others = others.map(|other| other.join().unwrap());
            assert_eq!(others.iter().flatten().count(), 1);
            assert_eq!(room.taken(), 3);
            drop((mine, others));
            assert_eq!(room.taken(), 0);
        });
    }
}
