//! The extent table: where each record on disk is, by its id.
//!
//! The rules are in `docs/design/tiered-storage-disk-architecture.md` (2,
//! "Locking", and 5). A slot is 8 bytes. Slots come in chunks of 65,536, and
//! the ids that are free in a chunk are a list through their own slots.
//!
//! Locks are taken in this order: the table's, a chunk's, a slot's. None is
//! held across I/O or a call to the engine.

use super::ExtentId;
use super::format::invalid;
use super::sync::{AtomicBool, AtomicU64, Level, Mutex, MutexGuard, Order};
use std::io;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, OnceLock};

/// The segment index in a slot that holds no location.
const NOWHERE: u32 = (1 << 31) - 1;
/// Set by a release while a capture has the turn.
const MARK: u64 = 1 << 32;
/// How many chunks each part of the directory is for.
const PART: usize = 32;

/// Where a record is: its segment, by index in the table of segments, and
/// its offset there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    segment: u32,
    offset: u32,
}

impl Place {
    pub const MAX_SEGMENT: u32 = NOWHERE - 1;

    /// `None` for a segment past [`Place::MAX_SEGMENT`].
    pub fn new(segment: u32, offset: u32) -> Option<Self> {
        (segment <= Self::MAX_SEGMENT).then_some(Place { segment, offset })
    }

    pub fn segment(self) -> u32 {
        self.segment
    }

    pub fn offset(self) -> u32 {
        self.offset
    }

    fn bits(self) -> u64 {
        u64::from(self.segment) << 33 | u64::from(self.offset)
    }
}

/// What became of an id that was released.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Released {
    /// It is free. Its record was here.
    Free(Place),
    /// It keeps its location until [`ExtentTable::sweep`].
    Marked,
}

/// What a slot says. Its bits: a segment's index (31), the mark (1), an
/// offset (32).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// `next` is the id after it on its chunk's list, 0 at the end.
    Free {
        next: u32,
    },
    /// Taken from the list, with no location yet. During a start, also an id
    /// that is not bound yet.
    Reserved,
    At(Place),
    /// Released while a capture has the turn, which may be yet to ask where
    /// the record is.
    Marked(Place),
}

impl Slot {
    fn encode(self) -> u64 {
        let nowhere = u64::from(NOWHERE) << 33;
        match self {
            Slot::Free { next } => nowhere | u64::from(next),
            Slot::Reserved => nowhere | MARK,
            Slot::At(place) => place.bits(),
            Slot::Marked(place) => place.bits() | MARK,
        }
    }

    fn decode(bits: u64) -> Self {
        let (segment, low) = ((bits >> 33) as u32, bits as u32);
        let place = Place {
            segment,
            offset: low,
        };
        match (segment, bits & MARK != 0) {
            (NOWHERE, true) => Slot::Reserved,
            (NOWHERE, false) => Slot::Free { next: low },
            (_, true) => Slot::Marked(place),
            (_, false) => Slot::At(place),
        }
    }

    /// Read and written with the slot's lock held, which orders them.
    fn read(slot: &AtomicU64) -> Self {
        Slot::decode(slot.load(Relaxed))
    }

    fn write(self, slot: &AtomicU64) {
        slot.store(self.encode(), Relaxed);
    }
}

/// The slots of a chunk, in one allocation: that is what goes back to the
/// system when the chunk is returned.
type Slots = Arc<Box<[AtomicU64]>>;

struct Chunk<const GROUPS: usize> {
    /// The chunk's lock.
    free: Mutex<Free>,
    /// The locks of the slots, each for as many as the others. They stay when
    /// the slots go, and each has its own handle to them, `None` while the
    /// chunk is not in the table: a look at an id takes this lock and no
    /// other, and what it looks at cannot go meanwhile.
    groups: [Mutex<Option<Slots>>; GROUPS],
}

/// A chunk's list of free ids.
#[derive(Default)]
struct Free {
    /// 0 when there is none.
    first: u32,
    count: usize,
    /// How many of the chunk's slots are marked. They are not free.
    marked: usize,
}

/// The sizes are smaller in tests: slots to a lock, locks to a chunk, and
/// chunks at most.
pub struct ExtentTable<
    const GROUP: usize = 256,
    const GROUPS: usize = 256,
    const CHUNKS: usize = 65_536,
> {
    /// How many chunks there are. The table's lock.
    chunks: Mutex<usize>,
    /// Parts are added and never go, so a chunk's locks are found without
    /// another one, whether its slots are there or not.
    directory: Box<[OnceLock<Box<[Chunk<GROUPS>]>>]>,
    /// A bit for each chunk that may have a free id. One that has is never
    /// without its bit; `take` clears the others when it meets them.
    with_free: Box<[AtomicU64]>,
    /// Set by whoever leaves the two chunks at the top all free, and cleared
    /// by [`ExtentTable::take_may_shrink`].
    may_shrink: AtomicBool,
    /// A capture has the turn: a release marks its slot. Looked at with the
    /// chunk's lock held, which makes relaxed enough: a release that goes by
    /// what it was before [`ExtentTable::sweep`] cleared it has the chunk before
    /// the sweep comes there.
    marking: AtomicBool,
}

impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize>
    ExtentTable<GROUP, GROUPS, CHUNKS>
{
    /// The ids of a chunk.
    const IDS: usize = GROUP * GROUPS;
    const PART: usize = if CHUNKS < PART { CHUNKS } else { PART };
    /// The slots, and their `Arc` with its two counts.
    const CHUNK_BYTES: usize =
        Self::IDS * size_of::<u64>() + size_of::<Box<[AtomicU64]>>() + 2 * size_of::<usize>();
    const PART_BYTES: usize = Self::PART * size_of::<Chunk<GROUPS>>();

    #[allow(clippy::new_without_default)] // It allocates.
    pub fn new() -> Self {
        const { assert!(Self::IDS > 1 && Self::IDS as u64 * CHUNKS as u64 <= 1 << 32) };
        ExtentTable {
            chunks: Mutex::new(0),
            directory: (0..CHUNKS.div_ceil(PART))
                .map(|_| OnceLock::new())
                .collect(),
            with_free: (0..CHUNKS.div_ceil(64))
                .map(|_| AtomicU64::new(0))
                .collect(),
            may_shrink: AtomicBool::new(false),
            marking: AtomicBool::new(false),
        }
    }

    /// Takes a free id, of the lowest chunk that has one.
    ///
    /// When there is none the table has to grow, and `may_grow` is asked
    /// whether it may allocate that many bytes. It is asked with no lock of
    /// the table held, so it may release ids, and one that became free
    /// meanwhile is taken instead. Its answer holds for one chunk: another
    /// thread that uses it up makes this one ask again. It reserves nothing:
    /// what is allocated is counted when it is.
    ///
    /// `OutOfMemory`, with the table as it was, when `may_grow` says no, when
    /// every id is in use, or when there is no memory for the chunk's slots or
    /// for a part of the directory. The few bytes that the handles to the
    /// slots share are allocated as anywhere else: without memory for them the
    /// process ends.
    pub fn take(
        &self,
        may_grow: impl Fn(usize) -> bool,
    ) -> io::Result<Reserved<'_, GROUP, GROUPS, CHUNKS>> {
        let reserved = |id| Reserved { table: self, id };
        if let Some(id) = self.lowest_with_free().and_then(|n| self.pop(n)) {
            return Ok(reserved(id));
        }
        let mut allowed = None;
        loop {
            let chunks = {
                let _order = Order::enter(Level::Table);
                let mut chunks = self.chunks.lock();
                while let Some(n) = self.lowest_with_free() {
                    if let Some(id) = self.pop_or_clear(n) {
                        return Ok(reserved(id));
                    }
                }
                if *chunks == CHUNKS {
                    return Err(io::ErrorKind::OutOfMemory.into());
                }
                if allowed == Some(*chunks) {
                    return self.grow(&mut chunks).map(reserved);
                }
                *chunks
            };
            if !may_grow(self.growth(chunks)) {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            allowed = Some(chunks);
        }
    }

    /// Calls `f` with where the record is, while that cannot change: what
    /// keeps the segment (a pin) is taken in `f`, before a release can clear
    /// the slot. `f` uses no other slot and does not wait.
    ///
    /// `None` when the id has no location, or is released. An id kept after its
    /// release may by then be another record's, which nothing here can tell.
    pub fn locate<R>(&self, id: ExtentId, f: impl FnOnce(Place) -> R) -> Option<R> {
        self.slot(id.0, |slot| match Slot::read(slot) {
            Slot::At(place) => Some(f(place)),
            _ => None,
        })?
    }

    /// The same for a capture that has the turn: an id released since it took
    /// that is found too.
    pub fn locate_captured<R>(&self, id: ExtentId, f: impl FnOnce(Place) -> R) -> Option<R> {
        self.slot(id.0, |slot| match Slot::read(slot) {
            Slot::At(place) | Slot::Marked(place) => Some(f(place)),
            _ => None,
        })?
    }

    /// Frees an id, which its one owner calls once, or marks it while a capture
    /// has the turn. `None`, and nothing is changed, when the id has no location
    /// or is marked already. Allocates nothing, returns no chunk and does not
    /// take the table's lock: what it leaves for [`ExtentTable::shrink`],
    /// `take_may_shrink` tells.
    ///
    /// `marked` is called for an id that is marked, with its slot locked: what it
    /// does is done by the time the sweep finds the mark. As in
    /// [`ExtentTable::locate`], it does not wait.
    pub fn release_or_mark(&self, id: ExtentId, marked: impl FnOnce(Place)) -> Option<Released> {
        let n = id.0 as usize / Self::IDS;
        let (released, all_free) = {
            let _order = Order::enter(Level::Chunk);
            let mut free = self.chunk(n)?.free.lock();
            if self.marking.load(Relaxed) {
                self.slot(id.0, |slot| match Slot::read(slot) {
                    Slot::At(place) => {
                        marked(place);
                        Slot::Marked(place).write(slot);
                        Some(())
                    }
                    _ => None,
                })??;
                free.marked += 1;
                (Released::Marked, false)
            } else {
                let place = self.free_in(&mut free, n, id.0, |slot| match slot {
                    Slot::At(place) => Some(place),
                    _ => None,
                })?;
                (Released::Free(place), free.count == Self::usable(n))
            }
        };
        if all_free {
            self.tell_of_two(n);
        }
        Some(released)
    }

    /// Has releases mark their slots from here on, until the sweep. Whoever
    /// releases an id after the capture's cut comes after this.
    pub fn start_marking(&self) {
        self.marking.store(true, Relaxed);
    }

    /// Frees every id that was released since [`ExtentTable::start_marking`], and
    /// calls `freed` with where each one's record was, with no lock held. No mark
    /// is left once this returns. Releases go on meanwhile: a chunk is locked for
    /// as long as it takes to look at the slots of one lock.
    pub fn sweep(&self, mut freed: impl FnMut(Place)) {
        self.marking.store(false, Relaxed);
        let chunks = {
            let _order = Order::enter(Level::Table);
            *self.chunks.lock()
        };
        let mut marked = Vec::with_capacity(GROUP);
        for n in 0..chunks {
            for group in 0..GROUPS {
                if !self.find_marked(n, group, &mut marked) {
                    break;
                }
                for id in marked.drain(..) {
                    let place = self.free(id, |slot| match slot {
                        Slot::Marked(place) => Some(place),
                        _ => None,
                    });
                    freed(place.expect("only the sweep frees a marked id"));
                }
            }
        }
    }

    /// Puts the marked ids behind one of a chunk's locks into `found`. `false`
    /// when the chunk has none at all.
    fn find_marked(&self, n: usize, group: usize, found: &mut Vec<u32>) -> bool {
        let Some(chunk) = self.chunk(n) else {
            return false;
        };
        let _order = Order::enter(Level::Chunk);
        if chunk.free.lock().marked == 0 {
            return false;
        }
        let _order = Order::enter(Level::Slot);
        let slots = chunk.groups[group].lock();
        let first = group * GROUP;
        for (at, slot) in slots
            .iter()
            .flat_map(|slots| &slots[first..first + GROUP])
            .enumerate()
        {
            if let Slot::Marked(_) = Slot::read(slot) {
                found.push((n * Self::IDS + first + at) as u32);
            }
        }
        true
    }

    /// Gives an id of a start its location: it is the one the record had. The
    /// chunks up to the id's are added, and none of their ids is free before
    /// [`ExtentTable::bound`]: a chunk would be returned otherwise before its ids
    /// are bound. `InvalidData` when the id is bound already or is no record's,
    /// `OutOfMemory` when there is no room for it, or `may_grow` says so, which is
    /// asked as in [`ExtentTable::take`].
    ///
    /// Nothing but this is called before `bound`.
    pub fn bind(
        &self,
        id: ExtentId,
        at: Place,
        may_grow: impl Fn(usize) -> bool,
    ) -> io::Result<()> {
        let n = id.0 as usize / Self::IDS;
        if n >= CHUNKS {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        if id.0 == 0 {
            return Err(invalid("a record cannot have the id 0"));
        }
        loop {
            let bound = self.slot(id.0, |slot| {
                let unbound = Slot::read(slot) == Slot::Reserved;
                if unbound {
                    Slot::At(at).write(slot);
                }
                unbound
            });
            match bound {
                Some(true) => return Ok(()),
                Some(false) => return Err(invalid("an id is named twice")),
                None => {}
            }
            let chunks = {
                let _order = Order::enter(Level::Table);
                *self.chunks.lock()
            };
            if !may_grow(self.growth(chunks)) {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            let _order = Order::enter(Level::Table);
            let mut now = self.chunks.lock();
            if *now == chunks {
                let _order = Order::enter(Level::Chunk);
                let slots = Self::new_slots(chunks, |_| Slot::Reserved)?;
                drop(self.add_chunk(&mut now, slots, Free::default())?);
            }
        }
    }

    /// Every id is bound: the others are free from here on.
    pub fn bound(&self) {
        let chunks = {
            let _order = Order::enter(Level::Table);
            *self.chunks.lock()
        };
        for n in 0..chunks {
            let all_free = {
                let _order = Order::enter(Level::Chunk);
                let chunk = self.chunk(n).expect("it is in the table");
                let mut free = chunk.free.lock();
                // The lowest is given out first.
                let first = (n * Self::IDS).max(1);
                for id in (first..(n + 1) * Self::IDS).rev() {
                    self.free_in(&mut free, n, id as u32, |slot| {
                        (slot == Slot::Reserved).then_some(())
                    });
                }
                free.count == Self::usable(n)
            };
            if all_free {
                self.tell_of_two(n);
            }
        }
    }

    /// Whether chunks may be left for [`ExtentTable::shrink`], by a release or
    /// by an id given back unused. Only one caller is told so, and has `shrink`
    /// run after this.
    ///
    /// Relaxed is enough, as the free ids are counted behind the chunks' locks:
    /// if that `shrink` looks at a chunk before its last id is freed, the flag
    /// is set after this call, and stays set for the next one.
    pub fn take_may_shrink(&self) -> bool {
        self.may_shrink.load(Relaxed) && self.may_shrink.swap(false, Relaxed)
    }

    /// The bytes of the table and of the chunks in it. A chunk that `shrink`
    /// has just taken out is not counted, though its memory goes a moment
    /// later: up to one more chunk is allocated for each thread in there.
    pub fn bytes(&self) -> usize {
        let _order = Order::enter(Level::Table);
        let chunks = self.chunks.lock();
        let parts = self.directory.iter().filter(|part| part.get().is_some());
        size_of_val(&*self.directory)
            + size_of_val(&*self.with_free)
            + parts.count() * Self::PART_BYTES
            + *chunks * Self::CHUNK_BYTES
    }

    /// What a chunk above the first `chunks` ones allocates.
    fn growth(&self, chunks: usize) -> usize {
        let part = &self.directory[chunks / PART];
        Self::CHUNK_BYTES
            + if part.get().is_none() {
                Self::PART_BYTES
            } else {
                0
            }
    }

    /// The chunk's ids less the one that is never given out.
    fn usable(n: usize) -> usize {
        Self::IDS - usize::from(n == 0)
    }

    fn chunk(&self, n: usize) -> Option<&Chunk<GROUPS>> {
        self.directory.get(n / PART)?.get()?.get(n % PART)
    }

    /// Runs `f` on an id's slot, with its lock held. `None` when the id's
    /// chunk is not in the table.
    fn slot<R>(&self, id: u32, f: impl FnOnce(&AtomicU64) -> R) -> Option<R> {
        let (n, at) = (id as usize / Self::IDS, id as usize % Self::IDS);
        let chunk = self.chunk(n)?;
        let _order = Order::enter(Level::Slot);
        let slots = chunk.groups[at / GROUP].lock();
        Some(f(&slots.as_ref()?[at]))
    }

    fn lowest_with_free(&self) -> Option<usize> {
        self.with_free.iter().enumerate().find_map(|(i, word)| {
            let word = word.load(Relaxed);
            (word != 0).then(|| i * 64 + word.trailing_zeros() as usize)
        })
    }

    fn pop(&self, n: usize) -> Option<u32> {
        let _order = Order::enter(Level::Chunk);
        let mut free = self.chunk(n)?.free.lock();
        self.pop_from(&mut free)
    }

    /// With the table's lock held. A chunk's bit is cleared only under both
    /// locks, and after another look at its list.
    fn pop_or_clear(&self, n: usize) -> Option<u32> {
        let _order = Order::enter(Level::Chunk);
        let mut free = self.chunk(n)?.free.lock();
        let id = self.pop_from(&mut free);
        if id.is_none() {
            self.with_free[n / 64].fetch_and(!(1 << (n % 64)), Relaxed);
        }
        id
    }

    /// The first id of a chunk's list, with the chunk's lock held.
    fn pop_from(&self, free: &mut Free) -> Option<u32> {
        let id = free.first;
        if id == 0 {
            return None;
        }
        let next = self.slot(id, |slot| match Slot::read(slot) {
            Slot::Free { next } => {
                Slot::Reserved.write(slot);
                next
            }
            other => unreachable!("id {id} is on a free list and {other:?}"),
        });
        free.first = next.expect("a chunk with free ids is in the table");
        free.count -= 1;
        Some(id)
    }

    /// Frees an id if `held` finds in its slot what the caller holds.
    fn free<R>(&self, id: u32, held: impl FnOnce(Slot) -> Option<R>) -> Option<R> {
        let n = id as usize / Self::IDS;
        let (was, all_free) = {
            let _order = Order::enter(Level::Chunk);
            let mut free = self.chunk(n)?.free.lock();
            let was = self.free_in(&mut free, n, id, held)?;
            (was, free.count == Self::usable(n))
        };
        if all_free {
            self.tell_of_two(n);
        }
        Some(was)
    }

    /// The same with the chunk's lock held, and what may be left for `shrink`
    /// not told.
    fn free_in<R>(
        &self,
        free: &mut Free,
        n: usize,
        id: u32,
        held: impl FnOnce(Slot) -> Option<R>,
    ) -> Option<R> {
        let (was, marked) = self.slot(id, |slot| {
            let found = Slot::read(slot);
            let was = held(found)?;
            Slot::Free { next: free.first }.write(slot);
            Some((was, matches!(found, Slot::Marked(_))))
        })??;
        free.first = id;
        free.count += 1;
        free.marked -= usize::from(marked);
        if free.count == 1 {
            self.with_free[n / 64].fetch_or(1 << (n % 64), Relaxed);
        }
        Some(was)
    }

    /// Called after the last id of chunk `n` became free, with no lock held. Of
    /// two that become free at once, whoever looks last sees both. If the one
    /// above them goes meanwhile, `shrink` looks at them after that.
    fn tell_of_two(&self, n: usize) {
        let top = if self.all_free(n + 1) { n + 1 } else { n };
        let two = top > n || n > 0 && self.all_free(n - 1);
        if two && !self.in_table(top + 1) {
            self.may_shrink.store(true, Relaxed);
        }
    }

    /// Adds a chunk above the others, with the table's lock held, and takes
    /// its first id.
    fn grow(&self, chunks: &mut usize) -> io::Result<u32> {
        let n = *chunks;
        let first = n * Self::IDS;
        let slots = Self::new_slots(n, |id| match id {
            0 => Slot::Reserved,
            _ if id + 1 == first + Self::IDS => Slot::Free { next: 0 },
            _ => Slot::Free {
                next: id as u32 + 1,
            },
        })?;
        let free = Free {
            first: first.max(1) as u32,
            count: Self::usable(n),
            marked: 0,
        };
        let _order = Order::enter(Level::Chunk);
        // Taken before another thread can empty the chunk.
        let mut free = self.add_chunk(chunks, slots, free)?;
        Ok(self.pop_from(&mut free).expect("a new chunk has free ids"))
    }

    /// Adds a chunk above the others, with the table's lock held and
    /// [`Level::Chunk`] entered. Gives its lock.
    fn add_chunk(
        &self,
        chunks: &mut usize,
        slots: Slots,
        list: Free,
    ) -> io::Result<MutexGuard<'_, Free>> {
        let n = *chunks;
        let part = &self.directory[n / PART];
        if part.get().is_none() {
            let mut new = Vec::new();
            new.try_reserve_exact(Self::PART)?;
            new.extend((0..Self::PART).map(|_| Chunk {
                free: Mutex::new(Free::default()),
                groups: std::array::from_fn(|_| Mutex::new(None)),
            }));
            let _ = part.set(new.into_boxed_slice());
        }
        let chunk = self.chunk(n).expect("its part is there");
        let mut free = chunk.free.lock();
        *free = list;
        for group in &chunk.groups {
            let _order = Order::enter(Level::Slot);
            *group.lock() = Some(slots.clone());
        }
        if free.count > 0 {
            self.with_free[n / 64].fetch_or(1 << (n % 64), Relaxed);
        }
        *chunks += 1;
        Ok(free)
    }

    /// The slots of chunk `n`, with what `slot` gives for each id.
    fn new_slots(n: usize, slot: impl Fn(usize) -> Slot) -> io::Result<Slots> {
        let first = n * Self::IDS;
        let mut slots = Vec::new();
        slots.try_reserve_exact(Self::IDS)?;
        slots.extend((first..first + Self::IDS).map(|id| AtomicU64::new(slot(id).encode())));
        Ok(Arc::new(slots.into_boxed_slice()))
    }

    fn in_table(&self, n: usize) -> bool {
        let _order = Order::enter(Level::Slot);
        self.chunk(n)
            .is_some_and(|chunk| chunk.groups[0].lock().is_some())
    }

    /// Whether the chunk is in the table, with none of its ids in use.
    fn all_free(&self, n: usize) -> bool {
        let _order = Order::enter(Level::Chunk);
        self.chunk(n)
            .is_some_and(|chunk| chunk.free.lock().count == Self::usable(n))
    }

    /// Returns the chunks at the top whose ids are all free, but for the lowest
    /// of them. That one is there for the next ids: else an append and a
    /// release at a chunk's edge would allocate and free one each time.
    ///
    /// Takes longer the more there are: not for a thread that holds a lock.
    pub fn shrink(&self) {
        loop {
            let slots = {
                let _order = Order::enter(Level::Table);
                let mut chunks = self.chunks.lock();
                if *chunks < 2 || !self.all_free(*chunks - 2) {
                    return;
                }
                let top = *chunks - 1;
                let _order = Order::enter(Level::Chunk);
                let Some(chunk) = self.chunk(top) else {
                    return;
                };
                let mut free = chunk.free.lock();
                if free.count != Self::usable(top) {
                    return;
                }
                *free = Free::default();
                self.with_free[top / 64].fetch_and(!(1 << (top % 64)), Relaxed);
                *chunks = top;
                chunk.groups.each_ref().map(|group| {
                    let _order = Order::enter(Level::Slot);
                    group.lock().take()
                })
            };
            // Their memory goes with no lock held.
            drop(slots);
        }
    }
}

/// An id taken from the table, with no location yet. Dropped, it is free
/// again.
pub struct Reserved<'a, const GROUP: usize, const GROUPS: usize, const CHUNKS: usize> {
    table: &'a ExtentTable<GROUP, GROUPS, CHUNKS>,
    id: u32,
}

impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize>
    Reserved<'_, GROUP, GROUPS, CHUNKS>
{
    pub fn id(&self) -> ExtentId {
        ExtentId(self.id)
    }

    /// Gives the id its location. It is the caller's from here on, until its
    /// release.
    pub fn place(self, at: Place) -> ExtentId {
        let id = ExtentId(self.id);
        self.table
            .slot(self.id, |slot| Slot::At(at).write(slot))
            .expect("a chunk stays while one of its ids is taken");
        std::mem::forget(self);
        id
    }
}

impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize> Drop
    for Reserved<'_, GROUP, GROUPS, CHUNKS>
{
    fn drop(&mut self) {
        self.table
            .free(self.id, |slot| (slot == Slot::Reserved).then_some(()));
    }
}

#[cfg(test)]
impl<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize>
    ExtentTable<GROUP, GROUPS, CHUNKS>
{
    /// A release while no capture has the turn.
    pub fn release(&self, id: ExtentId) -> Option<Place> {
        match self.release_or_mark(id, |_| panic!("it is marked"))? {
            Released::Free(place) => Some(place),
            Released::Marked => unreachable!(),
        }
    }

    /// Checks the table against itself while nothing else uses it: each id is
    /// on its chunk's list or in use, never both or neither. Gives how many
    /// are in use, and how many chunks there are.
    fn check(&self) -> (usize, usize) {
        let chunks = *self.chunks.lock();
        let mut in_use = 0;
        for n in 0..CHUNKS {
            let bit = self.with_free[n / 64].load(Relaxed) >> (n % 64) & 1 == 1;
            let Some(chunk) = self.chunk(n) else {
                assert!(n >= chunks && !bit, "chunk {n}");
                continue;
            };
            let free = chunk.free.lock();
            assert_eq!(free.marked, self.marked_in(n), "chunk {n}");
            let mut groups = chunk.groups.iter().map(|group| group.lock().is_some());
            assert!(groups.all(|there| there == (n < chunks)), "chunk {n}");
            if n >= chunks {
                assert_eq!((free.first, free.count, bit), (0, 0, false), "chunk {n}");
                continue;
            }
            let ids = (n * Self::IDS) as u64..((n + 1) * Self::IDS) as u64;
            let slot = |id| self.slot(id, Slot::read).unwrap();
            let (mut listed, mut id) = (0, free.first);
            while id != 0 {
                assert!(
                    ids.contains(&u64::from(id)),
                    "{id} on the list of chunk {n}"
                );
                let Slot::Free { next } = slot(id) else {
                    panic!("{id} is on a list and in use");
                };
                (listed, id) = (listed + 1, next);
                assert!(listed <= free.count, "the list of chunk {n} is too long");
            }
            assert_eq!(listed, free.count, "chunk {n}");
            let marked_free = ids
                .filter(|&id| matches!(slot(id as u32), Slot::Free { .. }))
                .count();
            assert_eq!(marked_free, listed, "a free id of chunk {n} is lost");
            assert!(bit || listed == 0, "chunk {n} has free ids and no bit");
            in_use += Self::usable(n) - listed;
        }
        let two_free = chunks > 1 && self.all_free(chunks - 1) && self.all_free(chunks - 2);
        assert!(
            !two_free || self.may_shrink.load(Relaxed),
            "two free chunks at the top, and nobody is told"
        );
        (in_use, chunks)
    }

    fn marked_in(&self, n: usize) -> usize {
        let ids = n * Self::IDS..(n + 1) * Self::IDS;
        let marked = |id: &usize| {
            let slot = self.slot(*id as u32, Slot::read);
            matches!(slot, Some(Slot::Marked(_)))
        };
        ids.filter(marked).count()
    }
}

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};

    /// 8 ids to a chunk, 64 in all.
    type Small = ExtentTable<4, 2, 8>;

    fn place(n: u32) -> Place {
        Place::new(n % 1000, n).unwrap()
    }

    fn add<const A: usize, const B: usize, const C: usize>(table: &ExtentTable<A, B, C>) -> u32 {
        let reserved = table.take(|_| true).unwrap();
        let at = place(reserved.id().0);
        reserved.place(at).0
    }

    fn at<const A: usize, const B: usize, const C: usize>(
        table: &ExtentTable<A, B, C>,
        id: u32,
    ) -> Option<Place> {
        table.locate(ExtentId(id), |place| place)
    }

    fn full<T>(taken: io::Result<T>) {
        let error = taken.err().expect("refused");
        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
    }

    #[test]
    fn a_slot_has_the_accepted_bits() {
        let at = |segment, offset| Slot::At(Place::new(segment, offset).unwrap());
        for (slot, bits) in [
            (at(0, 0), 0),
            (at(1, 2), 1 << 33 | 2),
            (at(0, u32::MAX), 0xffff_ffff),
            (at(Place::MAX_SEGMENT, 0), 0xffff_fffc_0000_0000),
            (at(Place::MAX_SEGMENT, u32::MAX), 0xffff_fffc_ffff_ffff),
            (Slot::Free { next: 0 }, 0xffff_fffe_0000_0000),
            (Slot::Free { next: u32::MAX }, 0xffff_fffe_ffff_ffff),
            (Slot::Reserved, 0xffff_ffff_0000_0000),
        ] {
            assert_eq!(slot.encode(), bits, "{slot:?}");
            assert_eq!(Slot::decode(bits), slot);
            if let Slot::At(place) = slot {
                assert_eq!(bits & MARK, 0);
                let marked = Slot::Marked(place);
                assert_eq!(marked.encode(), bits | MARK, "it keeps the location");
                assert_eq!(Slot::decode(bits | MARK), marked);
            }
        }
        assert_eq!(Place::MAX_SEGMENT, 0x7fff_fffe);
        assert_eq!(Place::new(Place::MAX_SEGMENT + 1, 0), None);
        assert_eq!(Place::new(u32::MAX, 0), None);
    }

    #[test]
    fn an_id_without_a_location_is_not_found() {
        let table = Small::new();
        assert_eq!(at(&table, 1), None, "no chunk");
        let id = add(&table);
        assert_eq!((id, at(&table, id)), (1, Some(place(1))));
        // Id 0, a free one, one of a chunk that is not there, and past them all.
        for id in [0, 2, 8, 64, u32::MAX] {
            assert_eq!(at(&table, id), None, "{id}");
            assert_eq!(table.release(ExtentId(id)), None, "{id}");
        }
        let reserved = table.take(|_| true).unwrap();
        assert_eq!(at(&table, reserved.id().0), None);
        assert_eq!(table.release(reserved.id()), None, "it is not placed");
        assert_eq!(table.check(), (2, 1));
    }

    #[test]
    fn a_released_id_is_used_again() {
        let table = Small::new();
        let ids: Vec<u32> = (0..5).map(|_| add(&table)).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5]);
        assert_eq!(table.release(ExtentId(2)), Some(place(2)));
        assert_eq!(table.release(ExtentId(2)), None, "released twice");
        assert_eq!(table.release(ExtentId(4)), Some(place(4)));
        assert_eq!(table.check(), (3, 1));
        assert_eq!([add(&table), add(&table), add(&table)], [4, 2, 6]);
        assert_eq!(table.check(), (6, 1));
    }

    #[test]
    fn an_abandoned_id_is_free_again() {
        let table = Small::new();
        let kept = add(&table);
        let first = table.take(|_| true).unwrap();
        let second = table.take(|_| true).unwrap();
        assert_eq!((first.id().0, second.id().0), (2, 3));
        drop(first);
        assert_eq!(table.check(), (2, 1));
        assert_eq!(add(&table), 2);
        drop(second);
        // The only id of a chunk: the chunk stays, for the next one.
        for _ in table.check().0..7 {
            add(&table);
        }
        let above = table.take(|_| true).unwrap();
        assert_eq!((above.id().0, table.check().1), (8, 2));
        drop(above);
        assert_eq!(table.check(), (7, 2));
        assert_eq!(at(&table, kept), Some(place(kept)));
    }

    #[test]
    fn the_lowest_chunk_with_a_free_id_is_used() {
        let table = Small::new();
        let ids: Vec<u32> = (0..40).map(|_| add(&table)).collect();
        assert_eq!(ids, Vec::from_iter(1..=40));
        assert_eq!(table.check(), (40, 6));
        for id in [33, 9, 17, 10] {
            table.release(ExtentId(id)).unwrap();
        }
        let refuse = |_| panic!("asked to grow");
        let mut again = Vec::new();
        for _ in 0..4 {
            again.push(table.take(refuse).unwrap().place(place(0)).0);
        }
        assert_eq!(again, [10, 9, 17, 33]);
        assert_eq!(add(&table), 41);
    }

    #[test]
    fn only_free_top_chunks_are_returned() {
        let table = Small::new();
        for _ in 1..32 {
            add(&table);
        }
        let release = |ids: std::ops::Range<u32>| {
            ids.for_each(|id| assert!(table.release(ExtentId(id)).is_some()));
            table.check();
            if table.take_may_shrink() {
                table.shrink();
            }
            table.check()
        };
        assert_eq!(release(8..24), (15, 4), "free, and not at the top");
        assert_eq!(release(25..32), (8, 4), "one id keeps the top one");
        assert_eq!(at(&table, 24), Some(place(24)));
        assert_eq!(release(24..25), (7, 2), "all that are free but the lowest");
        assert_eq!(at(&table, 24), None);
        assert_eq!(release(1..8), (0, 1));
        assert_eq!(add(&table), 7, "the last one released");
        assert_eq!(table.check(), (1, 1));
    }

    #[test]
    fn a_table_that_was_used_keeps_one_chunk() {
        let table = Small::new();
        let unused = table.bytes();
        table.shrink();
        assert_eq!((table.check(), table.bytes()), ((0, 0), unused));
        for chunks in [1, 2, 5, 8] {
            let ids: Vec<u32> = (1..chunks * 8).map(|_| add(&table)).collect();
            assert_eq!(table.check(), (ids.len(), chunks));
            for id in ids {
                table.release(ExtentId(id)).unwrap();
            }
            assert_eq!(table.check(), (0, chunks), "a release returns none");
            assert_eq!(table.take_may_shrink(), chunks > 1);
            assert!(!table.take_may_shrink(), "it is told once");
            table.shrink();
            assert_eq!(table.check(), (0, 1));
            let one = unused + Small::PART_BYTES + Small::CHUNK_BYTES;
            assert_eq!(table.bytes(), one, "and it is counted");
        }
        let refuse = |_| panic!("asked to grow");
        let mut again: Vec<u32> = (0..7)
            .map(|_| table.take(refuse).unwrap().place(place(0)).0)
            .collect();
        again.sort_unstable();
        assert_eq!(again, [1, 2, 3, 4, 5, 6, 7]);
    }

    fn mark(table: &Small, id: u32) -> bool {
        let mut marked = None;
        let released = table.release_or_mark(ExtentId(id), |place| marked = Some(place));
        assert_eq!(released, marked.map(|_| Released::Marked));
        assert_eq!(marked.unwrap_or(place(id)), place(id));
        marked.is_some()
    }

    #[test]
    fn an_id_released_during_a_capture_is_kept_until_the_sweep() {
        let table = Small::new();
        (1..32).for_each(|id| assert_eq!(add(&table), id));
        table.start_marking();
        for id in [3, 8, 9, 10, 11, 12, 13, 14, 15, 31] {
            assert!(mark(&table, id));
            assert!(!mark(&table, id), "released twice");
            assert_eq!(at(&table, id), None, "no entry names it");
            let captured = table.locate_captured(ExtentId(id), |place| place);
            assert_eq!(captured, Some(place(id)));
        }
        assert_eq!(table.locate_captured(ExtentId(32), |place| place), None);
        drop(table.take(|_| true).unwrap());
        assert_eq!(add(&table), 32, "none of them is given out");
        assert!(!mark(&table, 50), "it is no one's");
        let mut freed = Vec::new();
        table.sweep(|place| freed.push(place.offset()));
        assert_eq!(freed, [3, 8, 9, 10, 11, 12, 13, 14, 15, 31]);
        assert_eq!(table.check(), (22, 5));
        assert_eq!(table.locate_captured(ExtentId(3), |place| place), None);
        assert_eq!(table.release(ExtentId(4)), Some(place(4)), "free at once");
        assert_eq!([add(&table), add(&table)], [4, 3]);
        table.sweep(|_| panic!("nothing was marked"));
    }

    #[test]
    fn a_sweep_tells_of_the_chunks_it_leaves_free() {
        let table = Small::new();
        (1..32).for_each(|id| assert_eq!(add(&table), id));
        table.start_marking();
        (8..32).for_each(|id| assert!(mark(&table, id)));
        assert!(!table.take_may_shrink());
        table.shrink();
        assert_eq!(table.check(), (31, 4), "a marked id keeps its chunk");
        table.sweep(|_| {});
        assert!(table.take_may_shrink());
        table.shrink();
        assert_eq!(table.check(), (7, 2));
    }

    #[test]
    fn ids_are_bound_before_any_is_free() {
        let table = Small::new();
        for id in [42, 5, 43, 20] {
            table.bind(ExtentId(id), place(id), |_| true).unwrap();
            // As the thread that returns chunks does meanwhile.
            table.shrink();
            assert!(!table.take_may_shrink());
        }
        for (id, kind) in [
            (0, io::ErrorKind::InvalidData),
            (5, io::ErrorKind::InvalidData),
            (64, io::ErrorKind::OutOfMemory),
            (u32::MAX, io::ErrorKind::OutOfMemory),
        ] {
            let refused = table.bind(ExtentId(id), place(1), |_| true).unwrap_err();
            assert_eq!(refused.kind(), kind, "{id}");
        }
        let refused = table.bind(ExtentId(50), place(1), |_| false).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::OutOfMemory);
        table.bound();
        assert_eq!(table.check(), (4, 6));
        assert!(!table.take_may_shrink(), "the top one is in use");
        assert_eq!(
            [42, 5, 43, 20].map(|id| at(&table, id)),
            [42, 5, 43, 20].map(|id| Some(place(id)))
        );
        let first: Vec<u32> = (0..8).map(|_| add(&table)).collect();
        assert_eq!(first, [1, 2, 3, 4, 6, 7, 8, 9]);
        table.release(ExtentId(42)).unwrap();
        table.release(ExtentId(43)).unwrap();
        assert!(table.take_may_shrink());
        table.shrink();
        assert_eq!(table.check().1, 4, "and one that is free");

        let empty = Small::new();
        empty.bound();
        assert_eq!(empty.check(), (0, 0));
    }

    #[test]
    fn a_chunks_edge_crossed_many_times_allocates_once() {
        use crate::memory_use::peak_during;
        for full in [0, 1, 7] {
            let table = Small::new();
            for _ in 1..full * 8 {
                add(&table);
            }
            let asked = Cell::new(0);
            let cross = || {
                let allow = |_| {
                    asked.set(asked.get() + 1);
                    true
                };
                let id = table.take(allow).unwrap().place(place(1));
                table.release(id).unwrap();
            };
            cross();
            let bytes = table.bytes();
            let (_, peak) = peak_during(|| (1..3000).for_each(|_| cross()));
            // `None` on a thread with no counter of its own.
            assert_eq!(peak.unwrap_or(0), 0);
            assert_eq!((asked.get(), table.bytes()), (1, bytes));
            assert_eq!(table.check().1, full + 1);
            assert!(!table.take_may_shrink(), "nobody is woken for it");
        }
    }

    #[test]
    fn free_chunks_below_one_in_use_are_not_told_of() {
        let table = Small::new();
        (1..=24).for_each(|id| assert_eq!(add(&table), id));
        (1..24).for_each(|id| assert!(table.release(ExtentId(id)).is_some()));
        for _ in 0..3 {
            let id = add(&table);
            assert!(id < 8);
            table.release(ExtentId(id)).unwrap();
            assert!(!table.take_may_shrink());
        }
        assert_eq!(table.check(), (1, 4));
        table.release(ExtentId(24)).unwrap();
        assert!(table.take_may_shrink());
        table.shrink();
        assert_eq!(table.check(), (0, 1));
    }

    #[test]
    fn a_release_waits_for_nobody_who_has_the_tables_lock() {
        let table = std::sync::Arc::new(Small::new());
        (1..64).for_each(|id| assert_eq!(add(&table), id));
        let other = table.clone();
        let (done, released) = std::sync::mpsc::channel();
        let chunks = table.chunks.lock();
        std::thread::spawn(move || {
            (1..64).for_each(|id| assert!(other.release(ExtentId(id)).is_some()));
            done.send(()).unwrap();
        });
        let released = released.recv_timeout(std::time::Duration::from_secs(20));
        drop(chunks);
        released.expect("a release took the table's lock");
        assert_eq!(table.check(), (0, 8));
    }

    #[test]
    fn an_id_given_back_unused_is_told_too() {
        let table = Small::new();
        (1..24).for_each(|id| assert_eq!(add(&table), id));
        (17..24).for_each(|id| assert!(table.release(ExtentId(id)).is_some()));
        (8..16).for_each(|id| assert!(table.release(ExtentId(id)).is_some()));
        let reserved = table.take(|_| true).unwrap();
        assert_eq!(reserved.id().0, 15);
        table.release(ExtentId(16)).unwrap();
        assert!(!table.take_may_shrink(), "one is in use in the chunk below");
        drop(reserved);
        assert!(table.take_may_shrink());
        table.shrink();
        assert_eq!(table.check(), (7, 2));
    }

    #[test]
    fn a_refused_growth_changes_nothing() {
        let table = Small::new();
        for ids in [0, 7, 15] {
            while table.check().0 < ids {
                add(&table);
            }
            let (before, bytes, asked) = (table.check(), table.bytes(), Cell::new(0));
            for _ in 0..3 {
                full(table.take(|_| {
                    asked.set(asked.get() + 1);
                    false
                }));
            }
            assert_eq!(asked.get(), 3);
            assert_eq!((table.check(), table.bytes()), (before, bytes));
        }
        let released = table.release(ExtentId(3));
        assert!(released.is_some());
        assert_eq!(table.take(|_| false).unwrap().id().0, 3);
    }

    #[test]
    fn growth_is_asked_for_with_no_lock_held() {
        let table = Small::new();
        for _ in 0..7 {
            add(&table);
        }
        // What an engine that frees memory might do meanwhile.
        let release = |_: usize| {
            assert_eq!(table.bytes(), table.bytes());
            table.release(ExtentId(5)).is_some()
        };
        assert_eq!(table.take(release).unwrap().id().0, 5);
        assert_eq!(
            table.check(),
            (6, 1),
            "a freed id is taken, and nothing added"
        );
        add(&table);

        // Others use up what was allowed: each chunk is asked for.
        let asked = Cell::new(0);
        let fill = |_: usize| {
            asked.set(asked.get() + 1);
            if asked.get() < 3 {
                (0..8).for_each(|_| assert!(add(&table) > 0));
            }
            true
        };
        assert_eq!(table.take(fill).unwrap().id().0, 24);
        assert_eq!(asked.get(), 3);
    }

    #[test]
    fn every_id_can_be_in_use() {
        let table = Small::new();
        assert_eq!((0..63).map(|_| add(&table)).max(), Some(63));
        for _ in 0..2 {
            full(table.take(|_| panic!("there is no room to ask for")));
        }
        assert_eq!(table.check(), (63, 8));
        table.release(ExtentId(63)).unwrap();
        assert_eq!(add(&table), 63);
    }

    /// The last two chunks of a table of the real size, without those below them.
    #[test]
    fn the_last_id_does_not_wrap() {
        let table = <ExtentTable>::new();
        *table.chunks.lock() = 65_534;
        for id in 0xfffe_0000..=u32::MAX {
            assert_eq!(add(&table), id);
        }
        full(table.take(|_| true));
        for id in [0xfffe_0000, 0xffff_0000, u32::MAX] {
            assert_eq!(at(&table, id), Some(place(id)));
        }
        assert_eq!(table.release(ExtentId(u32::MAX)), Some(place(u32::MAX)));
        assert_eq!(add(&table), u32::MAX);
        for id in 0xfffe_0000..=u32::MAX {
            table.release(ExtentId(id)).unwrap();
        }
        assert!(table.take_may_shrink());
        table.shrink();
        assert_eq!(*table.chunks.lock(), 65_535);
        let last = table.chunk(65_535).unwrap();
        assert!(last.groups.iter().all(|group| group.lock().is_none()));
        assert_eq!(last.free.lock().count, 0);
        assert_eq!(add(&table), 0xfffe_ffff);
    }

    /// What it says it allocates is what the allocator counts, and growing
    /// needs no more than what stays.
    #[test]
    fn its_memory_is_counted_exactly() {
        use crate::memory_use::{allocated_by_this_thread, peak_during};
        // No counter of its own (many threads): nothing to measure.
        let Some(before) = allocated_by_this_thread() else {
            return;
        };
        let used = || (allocated_by_this_thread().unwrap() - before) as usize;
        let table = <ExtentTable>::new();
        let empty = table.bytes();
        assert_eq!(used(), empty);
        let asked = Cell::new(0);
        let allow = |bytes| {
            asked.set(bytes);
            true
        };
        let (id, peak) = peak_during(|| table.take(allow).unwrap().place(place(1)));
        assert_eq!(used(), table.bytes());
        assert_eq!(used(), empty + asked.get());
        assert_eq!(peak, Some(asked.get() as isize));
        let first = asked.replace(0);

        let ids: Vec<ExtentId> = Vec::with_capacity(65_536);
        let list = ids.capacity() * size_of::<ExtentId>();
        let ids = (0..65_535).fold(ids, |mut ids, _| {
            ids.push(table.take(allow).unwrap().place(place(1)));
            ids
        });
        assert!(asked.get() < first, "the part of the directory is there");
        assert_eq!(asked.get(), <ExtentTable>::CHUNK_BYTES);
        assert_eq!(used(), empty + first + asked.get() + list);
        assert_eq!(used(), table.bytes() + list);

        let (_, peak) = peak_during(|| {
            for &id in ids.iter().chain([&id]) {
                table.release(id).unwrap();
            }
        });
        assert_eq!(peak, Some(0), "a release allocates nothing");
        drop(ids);
        assert_eq!(used(), empty + first + asked.get());
        assert_eq!(used(), table.bytes(), "what is not returned yet counts");
        let (_, peak) = peak_during(|| table.shrink());
        assert_eq!(peak, Some(0), "nor does what returns the chunks");
        assert_eq!(used(), table.bytes());
        assert_eq!(used(), empty + first, "one chunk stays");
        drop(table);
        assert_eq!(used(), 0);
    }

    #[test]
    fn its_memory_is_counted_before_a_growth_or_after_it() {
        let table = Small::new();
        let grown = table.bytes() + Small::PART_BYTES + Small::CHUNK_BYTES;
        std::thread::scope(|scope| {
            let mut chunks = table.chunks.lock();
            let bytes = scope.spawn(|| table.bytes());
            // Until it waits for the lock.
            std::thread::sleep(std::time::Duration::from_millis(50));
            table.grow(&mut chunks).unwrap();
            drop(chunks);
            assert_eq!(bytes.join().unwrap(), grown);
        });
    }

    #[test]
    fn it_takes_little_more_than_its_slots() {
        assert_eq!(size_of::<Chunk<256>>(), 32 + 256 * 16);
        assert_eq!(<ExtentTable>::CHUNK_BYTES, 65_536 * 8 + 32);
        assert_eq!(<ExtentTable>::new().bytes(), 2048 * 24 + 8192);
    }

    /// The table's rules, done the plain way.
    #[derive(Default)]
    struct Model {
        in_use: BTreeMap<u32, Option<Place>>,
        /// Each chunk's free ids, the next one last.
        free: Vec<Vec<u32>>,
    }

    impl Model {
        fn take(&mut self, may_grow: bool) -> Option<u32> {
            if self.free.iter().all(Vec::is_empty) {
                let n = self.free.len() as u32;
                if n == 8 || !may_grow {
                    return None;
                }
                self.free
                    .push((n * 8..n * 8 + 8).rev().filter(|&id| id > 0).collect());
            }
            let id = self.free.iter_mut().find_map(Vec::pop)?;
            self.in_use.insert(id, None);
            Some(id)
        }

        fn release(&mut self, id: u32) {
            self.in_use.remove(&id).unwrap();
            self.free[id as usize / 8].push(id);
        }

        fn shrink(&mut self) {
            let used = self.in_use.keys().last().map_or(0, |id| id / 8 + 1);
            self.free.truncate(used as usize + 1);
        }
    }

    #[test]
    fn it_does_what_the_model_does() {
        for seed in 0..200 {
            let mut rng = StdRng::seed_from_u64(seed);
            let (table, mut model) = (Small::new(), Model::default());
            let mut reserved = Vec::new();
            for step in 0..600 {
                // Fills up and empties in turns.
                let taking = if step / 100 % 2 == 0 { 0.7 } else { 0.3 };
                let id = rng.gen_range(0..70);
                if rng.gen_bool(taking) {
                    let may_grow = rng.gen_bool(0.8);
                    let taken = table.take(|_| may_grow).ok();
                    let id = taken.as_ref().map(|taken| taken.id().0);
                    assert_eq!(id, model.take(may_grow), "seed {seed}, step {step}");
                    reserved.extend(taken);
                } else if model.in_use.get(&id).is_some_and(Option::is_some) {
                    assert_eq!(table.release(ExtentId(id)), model.in_use[&id]);
                    model.release(id);
                } else {
                    assert_eq!(table.release(ExtentId(id)), None);
                }
                if rng.gen_bool(0.1) {
                    if table.take_may_shrink() {
                        table.shrink();
                    }
                    model.shrink();
                }
                if !reserved.is_empty() && rng.gen_bool(0.6) {
                    let taken = reserved.swap_remove(rng.gen_range(0..reserved.len()));
                    if rng.gen_bool(0.2) {
                        model.release(taken.id().0);
                    } else {
                        let at = place(rng.r#gen());
                        *model.in_use.get_mut(&taken.id().0).unwrap() = Some(at);
                        taken.place(at);
                    }
                }
                for id in 0..70 {
                    let expected = model.in_use.get(&id).copied().flatten();
                    assert_eq!(at(&table, id), expected, "seed {seed}, step {step}");
                }
                assert_eq!(table.check(), (model.in_use.len(), model.free.len()));
            }
        }
    }

    /// Threads that take, place, find and release at random, about `keep` ids
    /// each and then none, every `phase` steps, and return the chunks that this
    /// leaves. Gives the highest id they had.
    fn threads<const A: usize, const B: usize, const C: usize>(
        steps: usize,
        phase: usize,
        keep: usize,
    ) -> u32 {
        let table = ExtentTable::<A, B, C>::new();
        let empty = table.bytes();
        // The thread each id belongs to.
        let owners: Vec<AtomicU32> = (0..(A * B * C).min(1 << 20)).map(|_| 0.into()).collect();
        let (refused, highest) = (AtomicUsize::new(0), AtomicU32::new(0));
        let shrink = || {
            if table.take_may_shrink() {
                table.shrink();
            }
        };
        std::thread::scope(|scope| {
            for thread in 1..=8 {
                let (table, owners, refused, highest) = (&table, &owners, &refused, &highest);
                scope.spawn(move || {
                    let mut rng = StdRng::seed_from_u64(thread.into());
                    let mut mine: Vec<(u32, Place)> = Vec::new();
                    for step in 0..steps {
                        shrink();
                        let keep = if (step / phase).is_multiple_of(2) {
                            keep
                        } else {
                            0
                        };
                        if mine.len() <= rng.gen_range(0..=keep) {
                            let Ok(taken) = table.take(|_| true) else {
                                refused.fetch_add(1, SeqCst);
                                continue;
                            };
                            let id = taken.id().0;
                            highest.fetch_max(id, SeqCst);
                            let before = owners[id as usize].swap(thread, SeqCst);
                            assert_eq!(before, 0, "{id} was given out twice");
                            if rng.gen_bool(0.1) {
                                owners[id as usize].store(0, SeqCst);
                                drop(taken);
                            } else {
                                let at = Place::new(thread, rng.r#gen()).unwrap();
                                mine.push((taken.place(at).0, at));
                            }
                        } else if !mine.is_empty() {
                            let i = rng.gen_range(0..mine.len());
                            let (id, place) = mine[i];
                            assert_eq!(at(table, id), Some(place));
                            if rng.gen_bool(0.7) {
                                mine.swap_remove(i);
                                owners[id as usize].store(0, SeqCst);
                                assert_eq!(table.release(ExtentId(id)), Some(place));
                            }
                        }
                    }
                    for (id, place) in mine {
                        owners[id as usize].store(0, SeqCst);
                        assert_eq!(table.release(ExtentId(id)), Some(place));
                    }
                    shrink();
                });
            }
        });
        assert_eq!(table.check(), (0, 1));
        let one = ExtentTable::<A, B, C>::PART_BYTES + ExtentTable::<A, B, C>::CHUNK_BYTES;
        assert_eq!(table.bytes(), empty + one);
        assert_eq!(refused.into_inner() > 0, A * B * C < 8 * keep);
        highest.into_inner()
    }

    #[test]
    fn threads_share_a_small_table() {
        assert!(threads::<2, 2, 16>(40_000, 500, 6) > 16);
        assert_eq!(threads::<2, 2, 6>(40_000, 500, 12), 23, "all of them");
    }

    #[test]
    fn threads_share_a_table_of_the_real_size() {
        let highest = threads::<256, 256, 65_536>(60_000, 20_000, 60_000);
        assert!(highest > 65_536, "{highest} is of the first chunk");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn locks_out_of_order_panic() {
        let table = Small::new();
        let id = ExtentId(add(&table));
        let panics =
            |f: &dyn Fn()| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err();
        assert!(panics(&|| assert!(
            table.locate(id, |_| table.bytes()).is_some()
        )));
        assert!(panics(&|| assert!(
            table.locate(id, |_| table.release(id)).is_some()
        )));
        assert!(panics(&|| assert!(
            table.locate(id, |_| at(&table, 2)).is_some()
        )));
        assert!(
            !panics(&|| assert_eq!(table.check(), (1, 1))),
            "none stays held"
        );
    }
}

/// The table itself, a few ids large, in every order its threads can run in:
///
/// `RUSTFLAGS="--cfg kividb_loom" cargo test --release --lib tier::extent`
///
/// `OnceLock` is the standard one, which Loom does not see into: that a chunk
/// of the directory is found while another is added is not explored.
#[cfg(all(test, kividb_loom))]
mod loom_tests {
    use super::*;
    use loom::sync::Arc;
    use loom::sync::atomic::AtomicUsize;
    use loom::thread;

    fn explore(run: impl Fn() + Send + Sync + 'static) {
        explore_up_to(None, run);
    }

    /// With at most this many preemptions, where all of them take too long.
    fn explore_up_to(preemptions: Option<usize>, run: impl Fn() + Send + Sync + 'static) {
        let mut model = loom::model::Builder::new();
        model.preemption_bound = preemptions;
        model.check(run);
    }

    fn place(n: u32) -> Place {
        Place::new(n, n).unwrap()
    }

    type Table<const GROUP: usize, const GROUPS: usize, const CHUNKS: usize> =
        Arc<ExtentTable<GROUP, GROUPS, CHUNKS>>;

    /// A table with this many ids in use, 1 and up.
    fn table<const A: usize, const B: usize, const C: usize>(ids: u32) -> Table<A, B, C> {
        let table = Arc::new(ExtentTable::new());
        for id in 1..=ids {
            assert_eq!(add(&table, id).0, id);
        }
        table
    }

    fn add<const A: usize, const B: usize, const C: usize>(
        table: &ExtentTable<A, B, C>,
        n: u32,
    ) -> ExtentId {
        table.take(|_| true).unwrap().place(place(n))
    }

    /// Takes an id, finds in it what it put there, and releases it.
    fn use_one<const A: usize, const B: usize, const C: usize>(
        table: &ExtentTable<A, B, C>,
        n: u32,
    ) {
        let id = add(table, n);
        assert_eq!(table.locate(id, |place| place), Some(place(n)));
        assert_eq!(table.release(id), Some(place(n)));
    }

    /// Three chunks of two ids. In use are id 1 and those of `kept`.
    fn three_chunks(kept: &[u32]) -> Table<2, 1, 3> {
        let table = table(5);
        for id in (2..=5).filter(|id| !kept.contains(id)) {
            table.release(ExtentId(id)).unwrap();
        }
        table
    }

    #[test]
    fn a_take_against_a_release() {
        explore(|| {
            let table = table::<2, 2, 1>(2);
            let other = table.clone();
            let release = thread::spawn(move || other.release(ExtentId(1)).unwrap());
            use_one(&table, 7);
            assert_eq!(release.join().unwrap(), place(1));
            assert_eq!(table.check(), (1, 1));
        });
    }

    /// The chunk's bit is cleared for its empty list while a release puts an id
    /// there.
    #[test]
    fn an_id_released_as_the_list_runs_out_is_not_lost() {
        explore(|| {
            let table = table::<3, 1, 1>(2);
            let other = table.clone();
            let release = thread::spawn(move || other.release(ExtentId(1)).unwrap());
            let taken = table.take(|_| true).ok().map(|taken| taken.place(place(7)));
            release.join().unwrap();
            assert_eq!(table.check().0, 1 + usize::from(taken.is_some()));
            if taken.is_none() {
                use_one(&table, 7);
            }
        });
    }

    /// The sweep comes to the chunk before the release or after it. No mark is
    /// left behind it, and the id is free once.
    #[test]
    fn a_release_against_the_sweep() {
        explore(|| {
            let table = table::<2, 1, 2>(3);
            table.start_marking();
            let other = table.clone();
            let release = thread::spawn(move || {
                let marked = other.release_or_mark(ExtentId(3), |_| {}).unwrap();
                marked == Released::Marked
            });
            assert!(table.release_or_mark(ExtentId(1), |_| {}).is_some());
            let mut swept = Vec::new();
            table.sweep(|place| swept.push(place.offset()));
            let marked = release.join().unwrap();
            assert_eq!(swept, if marked { vec![1, 3] } else { vec![1] });
            assert_eq!(table.check(), (1, 2));
        });
    }

    /// The id that the capture froze is where it was until the sweep, whoever
    /// releases it and takes ids meanwhile.
    #[test]
    fn a_capture_finds_an_id_that_is_released() {
        explore_up_to(Some(3), || {
            let table = table::<2, 1, 2>(2);
            table.start_marking();
            let (releases, takes) = (table.clone(), table.clone());
            let release = thread::spawn(move || {
                releases.release_or_mark(ExtentId(1), |_| {}).unwrap();
            });
            let take = thread::spawn(move || add(&takes, 7));
            assert_eq!(table.locate_captured(ExtentId(1), |at| at), Some(place(1)));
            table.sweep(|at| assert_eq!(at, place(1)));
            release.join().unwrap();
            let taken = take.join().unwrap();
            assert_eq!(table.locate(taken, |at| at), Some(place(7)));
            assert_eq!(table.check().0, 2);
        });
    }

    #[test]
    fn two_takes_of_the_last_free_id() {
        explore(|| {
            let table = table::<2, 1, 1>(0);
            let other = table.clone();
            let take = |table: &ExtentTable<2, 1, 1>| {
                let taken = table.take(|_| true).ok();
                taken.map(|taken| taken.place(place(1)).0)
            };
            let thread = thread::spawn(move || take(&other));
            let both = (take(&table), thread.join().unwrap());
            assert!(
                matches!(both, (Some(1), None) | (None, Some(1))),
                "{both:?}"
            );
            assert_eq!(table.check(), (1, 1));
        });
    }

    #[test]
    fn three_takes_grow_the_table_as_far_as_needed() {
        explore(|| {
            let table = table::<2, 1, 3>(1);
            let asked = Arc::new(AtomicUsize::new(0));
            let take = |table: Table<2, 1, 3>, asked: Arc<AtomicUsize>| {
                move || {
                    let allow = |_| {
                        asked.fetch_add(1, Relaxed);
                        true
                    };
                    table.take(allow).unwrap().place(place(1)).0
                }
            };
            let first = thread::spawn(take(table.clone(), asked.clone()));
            let second = thread::spawn(take(table.clone(), asked.clone()));
            let mut ids = [first.join().unwrap(), second.join().unwrap()];
            ids.sort_unstable();
            assert_eq!(ids, [2, 3]);
            assert_eq!(table.check(), (3, 2));
            assert!(asked.load(Relaxed) >= 1);
        });
    }

    /// The takes go as far as the chunk that is returned: they have it back, or
    /// have the table grow again.
    #[test]
    fn a_chunk_is_returned_against_takes() {
        explore(|| {
            let table = three_chunks(&[]);
            assert!(table.take_may_shrink());
            let other = table.clone();
            let shrink = thread::spawn(move || other.shrink());
            let ids = [7, 8, 9].map(|n| (add(&table, n), n));
            shrink.join().unwrap();
            for (id, n) in ids {
                assert_eq!(table.locate(id, |at| at), Some(place(n)));
            }
            assert_eq!(table.check(), (4, 3));
        });
    }

    /// An id is used and released next to the last one that keeps the top
    /// chunk. `check` finds that one of the releases has told of what is left.
    #[test]
    fn a_chunk_is_left_free_against_a_use_of_the_next_one() {
        explore(|| {
            let table = three_chunks(&[4]);
            let other = table.clone();
            let release = thread::spawn(move || other.release(ExtentId(4)).unwrap());
            use_one(&table, 7);
            release.join().unwrap();
            assert_eq!(table.check(), (1, 3));
            assert!(table.take_may_shrink());
            table.shrink();
            assert_eq!(table.check(), (1, 2));
        });
    }

    /// The release finds two free chunks with one above them, or without it.
    #[test]
    fn a_chunk_is_left_free_as_one_above_is_returned() {
        explore(|| {
            let table = table::<2, 1, 4>(7);
            for id in 3..=7 {
                table.release(ExtentId(id)).unwrap();
            }
            assert!(table.take_may_shrink());
            let other = table.clone();
            let shrink = thread::spawn(move || other.shrink());
            table.release(ExtentId(2)).unwrap();
            shrink.join().unwrap();
            table.check();
            if table.take_may_shrink() {
                table.shrink();
            }
            assert_eq!(table.check(), (1, 2));
        });
    }

    /// By the last ids of one chunk, and by one of each.
    #[test]
    fn chunks_left_free_by_two_releases_are_returned_once() {
        for kept in [[2, 3], [2, 4]] {
            explore(move || {
                let table = three_chunks(&kept);
                assert!(!table.take_may_shrink());
                let releases = kept.map(|id| {
                    let table = table.clone();
                    thread::spawn(move || {
                        table.release(ExtentId(id)).unwrap();
                        if table.take_may_shrink() {
                            table.shrink();
                        }
                    })
                });
                for release in releases {
                    release.join().unwrap();
                }
                assert_eq!(table.check(), (1, 2));
                use_one(&table, 7);
                assert_eq!(table.check(), (1, 2));
            });
        }
    }

    /// Were a release not told of, the thread would stay parked for good.
    #[test]
    fn whoever_returns_chunks_is_woken_for_each() {
        for (kept, preemptions) in [(&[2][..], None), (&[2, 4], Some(3))] {
            explore_up_to(preemptions, move || {
                let table = three_chunks(kept);
                let other = table.clone();
                let shrinks = thread::spawn(move || {
                    loop {
                        other.shrink();
                        if *other.chunks.lock() == 2 {
                            return;
                        }
                        thread::park();
                    }
                });
                let releases = kept.iter().map(|&id| {
                    let (table, shrinks) = (table.clone(), shrinks.thread().clone());
                    thread::spawn(move || {
                        table.release(ExtentId(id)).unwrap();
                        if table.take_may_shrink() {
                            shrinks.unpark();
                        }
                    })
                });
                for release in releases.collect::<Vec<_>>() {
                    release.join().unwrap();
                }
                shrinks.join().unwrap();
                assert_eq!(table.check(), (1, 2));
            });
        }
    }

    /// The owner of an id finds it while others come and go around it. An id
    /// that is being released is found where it was or not at all, and so is
    /// one whose chunk is returned.
    #[test]
    fn a_chunk_is_returned_against_a_look() {
        explore(|| {
            let table = three_chunks(&[4]);
            let (release, look) = (table.clone(), table.clone());
            let release = thread::spawn(move || {
                release.release(ExtentId(4)).unwrap();
                assert!(release.take_may_shrink());
                release.shrink();
            });
            let look = thread::spawn(move || look.locate(ExtentId(4), |place| place));
            assert_eq!(table.locate(ExtentId(1), |place| place), Some(place(1)));
            release.join().unwrap();
            assert!(matches!(
                look.join().unwrap(),
                None | Some(Place {
                    segment: 4,
                    offset: 4
                })
            ));
            assert_eq!(table.check(), (1, 2));
        });
    }

    #[test]
    fn its_memory_is_counted_as_it_was_at_one_time() {
        explore(|| {
            let table = table::<2, 1, 1>(0);
            let empty = table.bytes();
            let grown =
                empty + ExtentTable::<2, 1, 1>::PART_BYTES + ExtentTable::<2, 1, 1>::CHUNK_BYTES;
            let other = table.clone();
            let user = thread::spawn(move || use_one(&other, 7));
            let bytes = table.bytes();
            assert!([empty, grown].contains(&bytes), "{bytes}");
            user.join().unwrap();
            assert_eq!(table.bytes(), grown);
        });
        explore(|| {
            let table = three_chunks(&[]);
            let three = table.bytes();
            let two = three - ExtentTable::<2, 1, 3>::CHUNK_BYTES;
            let other = table.clone();
            let shrink = thread::spawn(move || other.shrink());
            let bytes = table.bytes();
            assert!([three, two].contains(&bytes), "{bytes}");
            shrink.join().unwrap();
            assert_eq!(table.bytes(), two);
        });
    }

    /// What `locate` runs is over before a release of the id is, or never
    /// runs: a pin taken in it is seen by whoever released the record.
    #[test]
    fn a_pin_is_taken_before_the_release_or_not_at_all() {
        explore(|| {
            let table = table::<2, 2, 1>(2);
            let pins = Arc::new(AtomicUsize::new(0));
            let (other, pin) = (table.clone(), pins.clone());
            let look = thread::spawn(move || {
                other
                    .locate(ExtentId(1), |_| pin.fetch_add(1, Relaxed))
                    .is_some()
            });
            table.release(ExtentId(1)).unwrap();
            let seen = pins.load(Relaxed);
            assert_eq!(look.join().unwrap(), seen == 1);
        });
    }

    #[test]
    fn an_id_is_placed_or_abandoned_against_its_neighbours() {
        explore_up_to(Some(3), || {
            let table = table::<4, 1, 1>(1);
            let (placed, dropped) = (table.clone(), table.clone());
            let placed = thread::spawn(move || add(&placed, 7));
            let dropped = thread::spawn(move || drop(dropped.take(|_| true).unwrap()));
            assert_eq!(table.release(ExtentId(1)), Some(place(1)));
            let id = placed.join().unwrap();
            dropped.join().unwrap();
            assert_eq!(table.locate(id, |place| place), Some(place(7)));
            assert_eq!(table.check(), (1, 1));
        });
    }
}
