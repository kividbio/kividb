//! Segments: how much of each one's file is written and synced, how many
//! records it holds, and when it can go.
//!
//! The rules are in `docs/design/tiered-storage-disk-architecture.md` (2, 7.2
//! and 7.3). A segment is written in batches, each to its own range, and a
//! record is put in a batch that has its range already: it is synced with
//! that batch, or never. Until the batch is written, reads find its records
//! in memory.

use super::extent::Place;
use super::format::{RECORD_OVERHEAD, SegmentHeader, encode_record, invalid, record_len};
use super::identity::step;
use super::room::Charge;
use super::sync::{
    Arc, Level, Mutex, Order, RwLock, assert_unlocked, before_file_access, sync_data,
};
use super::{ExtentId, Record};
use std::fs::File;
use std::io;
use std::ops::Range;
use std::os::unix::fs::{FileExt, MetadataExt};

/// Whether a record would be there after a power cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Synced {
    Yes,
    /// Not yet: it is not written, or no sync that began after that is done.
    Pending,
    /// It never will be. This answer does not change.
    Never,
}

/// A segment's file, open. A capture that links it has it too.
pub struct SegmentFile {
    header: SegmentHeader,
    /// Everything is written and synced through this one: a failed writeback
    /// is reported to a file that was open then, and once.
    file: File,
    /// Declared after `file`, so that its room comes back once that is closed.
    /// Each directory that links the file has it too.
    charge: Arc<Charge>,
    /// It was made since the start, for a segment of the length they have now, and
    /// is open to be written.
    made_here: bool,
}

impl SegmentFile {
    /// Of a segment that a start found: only to be read.
    pub fn found(header: SegmentHeader, file: File, charge: Arc<Charge>) -> Self {
        SegmentFile {
            header,
            file,
            charge,
            made_here: false,
        }
    }
}

/// The file of a segment that is gone, for the next one. Nobody else has it open or
/// links it, and its bytes are all written: a sync of what is put over them changes
/// nothing of the file but those.
pub struct Spare {
    /// Of the segment it was, whose name it still has.
    pub number: u64,
    pub file: File,
    /// Declared after `file`, as in [`SegmentFile`].
    pub charge: Charge,
}

impl std::ops::Deref for SegmentFile {
    type Target = File;

    fn deref(&self) -> &File {
        &self.file
    }
}

pub struct Segment {
    index: u32,
    /// Where its last batch may end.
    len: u32,
    file: Arc<SegmentFile>,
    /// Held during a sync, so that one that failed is known before another
    /// begins.
    syncing: Mutex<()>,
    state: Mutex<State>,
}

/// The records of a batch so far. Only the batch adds to them, and while they
/// are being written nothing does: that holds the lock as a read does, and no
/// read waits for the disk.
type Bytes = RwLock<Vec<u8>>;

struct State {
    /// The end of the batches given out.
    end: u32,
    /// Every byte before this is written.
    written: u32,
    /// Batches written out of turn: an earlier one is not done.
    ahead: Vec<Range<u32>>,
    /// The batches that are not written, with what they hold.
    unwritten: Vec<(Range<u32>, Arc<Bytes>)>,
    /// How long the file is, or more when the system did not say how far a
    /// write that failed came.
    file_len: u32,
    /// Every byte before this is synced. It is the end of a batch, or of the
    /// header.
    synced: u32,
    /// The records that slots point to, and the bytes of their payloads.
    records: u32,
    live_bytes: u32,
    /// Records released while a capture had the turn, whose slots still point
    /// here: it may be yet to link the file.
    marked: u32,
    /// It gives out no more batches.
    sealed: bool,
    /// Why a write or a sync failed, the first that did: `synced` stays as it
    /// is.
    failed: Option<io::Error>,
}

impl State {
    fn fail(&mut self, e: io::Error) {
        self.sealed = true;
        self.failed.get_or_insert(e);
    }

    /// Nothing will be put in it any more, and no slot points to it.
    fn is_empty(&self) -> bool {
        self.sealed && self.records == 0 && self.marked == 0
    }

    fn count_out(&mut self, payload_len: u32) {
        debug_assert!(
            self.records > 0 && self.live_bytes >= payload_len,
            "a record was released twice, or with another length"
        );
        self.records = self.records.saturating_sub(1);
        self.live_bytes = self.live_bytes.saturating_sub(payload_len);
    }

    fn check(&self) -> io::Result<()> {
        self.failed.as_ref().map_or(Ok(()), |e| Err(again(e)))
    }
}

/// The same error, for another caller.
fn again(e: &io::Error) -> io::Error {
    match e.raw_os_error() {
        Some(code) => io::Error::from_raw_os_error(code),
        None => io::Error::new(e.kind(), e.to_string()),
    }
}

impl Segment {
    fn new(index: u32, file: Arc<SegmentFile>) -> Self {
        let (header, room) = (file.header, file.charge.bytes());
        // That of a file used before is longer than its header.
        let file_len = file.charge.length();
        Segment {
            index,
            len: room - room % header.align,
            file,
            syncing: Mutex::new(()),
            state: Mutex::new(State {
                end: header.region,
                written: header.region,
                ahead: Vec::new(),
                unwritten: Vec::new(),
                file_len,
                synced: header.region,
                records: 0,
                live_bytes: 0,
                marked: 0,
                sealed: false,
                failed: None,
            }),
        }
    }

    /// One whose records end at `end`, all of them synced. It takes no more.
    fn ended(index: u32, file: Arc<SegmentFile>, end: u32) -> Self {
        let segment = Segment::new(index, file);
        segment.state(|state| {
            (state.end, state.written, state.synced) = (end, end, end);
            state.sealed = true;
        });
        segment
    }

    /// The same file for a capture, as far as it is synced now: no entry names a
    /// record after that. The segment can go meanwhile.
    pub fn captured(&self) -> Self {
        Segment::ended(self.index, self.file.clone(), self.synced_end())
    }

    /// The file of an empty segment that nobody holds, if it may be another's. Not
    /// while somebody reads it, or a snapshot or a capture has a link to it; nor after
    /// an error, when what the system has of it in memory may not be what is on disk.
    fn into_spare(mut self) -> Result<Spare, Self> {
        // Nobody can come to have either: the segment cannot be found any more.
        let alone = Arc::get_mut(&mut self.file)
            .is_some_and(|file| file.made_here && Arc::get_mut(&mut file.charge).is_some());
        if !alone || self.check().is_err() {
            return Err(self);
        }
        // A link that none of these knows of counts too.
        let links = step("segment links", || Ok(self.file.metadata()?.nlink()));
        if links.map_or(true, |links| links > 1) {
            return Err(self);
        }
        let file = Arc::try_unwrap(self.file).map_err(|_| ());
        let SegmentFile {
            header,
            file,
            charge,
            ..
        } = file.expect("nobody else has it");
        let charge = Arc::try_unwrap(charge).map_err(|_| ());
        Ok(Spare {
            number: header.number,
            file,
            charge: charge.expect("nobody else has it"),
        })
    }

    pub fn header(&self) -> &SegmentHeader {
        &self.file.header
    }

    /// The room of its file.
    pub fn charge(&self) -> &Arc<Charge> {
        &self.file.charge
    }

    fn set_file_len(&self, state: &mut State, len: u32) {
        state.file_len = len;
        self.file.charge.set_len(len);
    }

    /// The location of the record at `offset`.
    pub fn place(&self, offset: u32) -> Place {
        Place::new(self.index, offset).expect("the table gives out no other index")
    }

    fn state<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let _order = Order::enter(Level::Segment);
        f(&mut self.state.lock())
    }

    /// Counts out a record that no slot points to any more, and the length of
    /// its payload. `true` when that leaves a sealed segment with none:
    /// [`Segments::remove_empty`] has work then.
    pub fn remove_record(&self, payload_len: u32) -> bool {
        self.state(|state| {
            state.count_out(payload_len);
            state.is_empty()
        })
    }

    /// The same for a record whose slot is marked: the segment stays until
    /// [`Segment::remove_marked`].
    pub fn mark_record(&self, payload_len: u32) {
        self.state(|state| {
            state.count_out(payload_len);
            state.marked += 1;
        });
    }

    /// A marked slot no longer points here. Answers as
    /// [`Segment::remove_record`] does.
    pub fn remove_marked(&self) -> bool {
        self.state(|state| {
            debug_assert!(state.marked > 0, "no slot was marked");
            state.marked = state.marked.saturating_sub(1);
            state.is_empty()
        })
    }

    /// Counts in a record that a start binds. `InvalidData` when the segment has
    /// none as long there, or all together are longer than it is.
    pub fn bind_record(&self, offset: u32, payload_len: u32) -> io::Result<()> {
        self.state(|state| {
            let header = self.header();
            header.record_range(offset, payload_len, state.end)?;
            let records = u64::from(state.records) + 1;
            let live = u64::from(state.live_bytes) + u64::from(payload_len);
            if records * u64::from(RECORD_OVERHEAD) + live > u64::from(state.end - header.region) {
                return Err(invalid("a segment has less than what is named in it"));
            }
            state.records += 1;
            state.live_bytes += payload_len;
            Ok(())
        })
    }

    /// Whether a slot points to it.
    pub fn has_records(&self) -> bool {
        self.state(|state| state.records > 0 || state.marked > 0)
    }

    /// The bytes of the record at `offset`, whole and not checked: from
    /// memory, or from the file once its batch is written. `InvalidData` when
    /// the segment does not have as many there.
    pub fn read(&self, offset: u32, payload_len: u32) -> io::Result<Vec<u8>> {
        assert_unlocked();
        let (range, unwritten) = self.state(|state| {
            let range = self.header().record_range(offset, payload_len, state.end)?;
            let mut batches = state.unwritten.iter();
            let unwritten = batches.find(|(range, _)| range.contains(&offset)).cloned();
            io::Result::Ok((range, unwritten))
        })?;
        let mut record = Vec::new();
        record.try_reserve_exact(range.len())?;
        if let Some((batch, bytes)) = unwritten {
            let at = (offset - batch.start) as usize;
            let bytes = bytes.read();
            let found = bytes.get(at..at + range.len());
            record.extend_from_slice(found.ok_or_else(|| invalid("a record is cut short"))?);
        } else {
            record.resize(range.len(), 0);
            before_file_access();
            let read = self.file.read_exact_at(&mut record, offset.into());
            read.map_err(|e| match e.kind() {
                io::ErrorKind::UnexpectedEof => invalid("a record is cut short"),
                _ => e,
            })?;
        }
        Ok(record)
    }

    pub fn seal(&self) {
        self.state(|state| state.sealed = true);
    }

    /// Syncs what is written when this begins. A batch whose write ends
    /// meanwhile waits for the next sync, whatever this one did for it.
    ///
    /// An error is final: the segment is sealed, and nothing in it that was
    /// not synced before ever counts as synced. A later sync could succeed
    /// without having written what this one could not.
    ///
    /// `failed` is called when the system reports an error, before the segment
    /// shows it. Not for a segment that had failed already, or by a write.
    pub fn sync(&self, failed: impl FnOnce()) -> io::Result<()> {
        self.sync_with(|file| {
            step("segment data sync", || sync_data(file)).inspect_err(|_| failed())
        })
    }

    fn sync_with(&self, sync: impl FnOnce(&File) -> io::Result<()>) -> io::Result<()> {
        assert_unlocked();
        let _one = self.syncing.lock();
        let (written, synced) = self.state(|state| {
            state.check()?;
            io::Result::Ok((state.written, state.synced))
        })?;
        if written == synced {
            return Ok(());
        }
        let done = sync(&self.file);
        self.state(|state| {
            if let Err(e) = done {
                let answer = again(&e);
                state.fail(e);
                return Err(answer);
            }
            state.check()?;
            state.synced = written;
            Ok(())
        })
    }

    /// Whether the record at `offset` is synced, all of it: it lies in one
    /// batch, and `synced` never stands inside a batch.
    pub fn synced(&self, offset: u32) -> Synced {
        self.state(|state| match offset < state.synced {
            true => Synced::Yes,
            false if state.failed.is_some() => Synced::Never,
            false => Synced::Pending,
        })
    }

    /// Whether the record at `offset` is written and not synced: the next sync
    /// covers it.
    pub fn awaits_sync(&self, offset: u32) -> bool {
        self.state(|state| {
            state.failed.is_none() && (state.synced..state.written).contains(&offset)
        })
    }

    /// Why nothing more in it is synced, once that is so.
    pub fn check(&self) -> io::Result<()> {
        self.state(|state| state.check())
    }

    /// The end of what is synced: no entry names a record past it.
    pub fn synced_end(&self) -> u32 {
        self.state(|state| state.synced)
    }

    fn is_empty(&self) -> bool {
        self.state(|state| state.is_empty())
    }

    fn file_len(&self) -> io::Result<u32> {
        let file = step("segment length", || self.file.metadata())?;
        u32::try_from(file.len()).map_err(io::Error::other)
    }
}

/// A range of a segment that is one writer's, for records and the zeros after
/// them. Dropped before it is written, it fails the segment: nothing after it
/// could ever count as synced.
pub struct Batch {
    segment: Arc<Segment>,
    range: Range<u32>,
    bytes: Arc<Bytes>,
    /// How its write ended, if there was one.
    written: Option<io::Result<()>>,
}

impl Batch {
    /// The segment's next bytes: `most`, or what is left if that is `least`
    /// or more. Both are rounded up to the segment's alignment. `None` when
    /// there is no room or the segment is sealed. `InvalidInput` when no
    /// segment as long as this one has room.
    pub fn new(segment: &Arc<Segment>, least: u32, most: u32) -> io::Result<Option<Self>> {
        let room = segment.len.saturating_sub(segment.header().region);
        let round = |len: u32| len.checked_next_multiple_of(segment.header().align);
        let least = round(least)
            .filter(|len| (1..=room).contains(len))
            .ok_or(io::ErrorKind::InvalidInput)?;
        let most = round(most).unwrap_or(room).max(least);
        let bytes = Arc::new(RwLock::new(Vec::new()));
        let range = segment.state(|state| {
            let left = segment.len - state.end;
            if state.sealed || left < least {
                return None;
            }
            let range = state.end..state.end + most.min(left);
            state.end = range.end;
            state.unwritten.push((range.clone(), bytes.clone()));
            Some(range)
        });
        let Some(range) = range else {
            return Ok(None);
        };
        let mut batch = Batch {
            segment: segment.clone(),
            range,
            bytes,
            written: None,
        };
        let reserved = batch.bytes.write().try_reserve_exact(batch.range.len());
        if let Err(e) = reserved {
            batch.cut(0);
            return Err(e.into());
        }
        Ok(Some(batch))
    }

    pub fn segment(&self) -> &Arc<Segment> {
        &self.segment
    }

    /// The bytes it covers.
    pub fn range(&self) -> Range<u32> {
        self.range.clone()
    }

    /// Whether [`Batch::put`] would take a record of `len` bytes.
    pub fn has_room(&self, len: u32) -> bool {
        let left = self.range.len() - self.bytes.read().len();
        len as usize <= left && self.segment.state(|state| state.failed.is_none())
    }

    /// Adds a record, counts it, and gives its offset: reads find it from here
    /// on, and a slot may point to it. `None` when there is no room, or when
    /// the segment failed: the record would never be synced.
    pub fn put(&mut self, extent: ExtentId, record: &Record<'_>) -> io::Result<Option<u32>> {
        let payload_len =
            u32::try_from(record.payload.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let len = record_len(payload_len).ok_or(io::ErrorKind::InvalidInput)? as usize;
        let at = {
            let mut bytes = self.bytes.write();
            let at = bytes.len();
            if len > self.range.len() - at {
                return Ok(None);
            }
            bytes.resize(at + len, 0);
            encode_record(
                &mut bytes[at..],
                self.segment.header().number,
                extent,
                record,
            )?;
            at as u32
        };
        let counted = self.add_record(payload_len);
        Ok(counted.then_some(self.range.start + at))
    }

    fn add_record(&self, payload_len: u32) -> bool {
        self.segment.state(|state| {
            if state.failed.is_some() {
                return false;
            }
            state.records += 1;
            state.live_bytes += payload_len;
            true
        })
    }

    /// Gives back what its records do not need. It takes no more of them.
    pub fn close(&mut self) {
        let len = self.bytes.read().len() as u32;
        self.cut(len);
    }

    /// Gives back what is past the first `len` bytes, rounded up to the
    /// segment's alignment. Nothing, when a batch was given out after this.
    fn cut(&mut self, len: u32) {
        let end = len
            .checked_next_multiple_of(self.segment.header().align)
            .and_then(|len| self.range.start.checked_add(len));
        let Some(end) = end.filter(|&end| end < self.range.end) else {
            return;
        };
        self.segment.state(|state| {
            if state.end != self.range.end {
                return;
            }
            state.end = end;
            self.range.end = end;
            // A read must not look here for what the next batch gets.
            for (range, bytes) in &mut state.unwritten {
                if Arc::ptr_eq(bytes, &self.bytes) {
                    range.end = end;
                }
            }
        });
    }

    /// Writes its records, and zeros after them up to its end. An error fails
    /// the segment, and once that failed nothing more is written.
    pub fn write(self) -> io::Result<()> {
        self.write_with(|file, bytes, at| {
            before_file_access();
            file.write_all_at(bytes, at)
        })
    }

    pub(super) fn write_with(
        mut self,
        write: impl FnOnce(&File, &[u8], u64) -> io::Result<()>,
    ) -> io::Result<()> {
        assert_unlocked();
        if self.range.is_empty() {
            return Ok(());
        }
        self.segment.state(|state| state.check())?;
        self.bytes.write().resize(self.range.len(), 0);
        let done = write(
            &self.segment.file,
            &self.bytes.read(),
            self.range.start.into(),
        );
        let answer = done.as_ref().map_err(again).copied();
        self.written = Some(done);
        answer
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        let written = self.written.take();
        let file_len = match &written {
            Some(Ok(())) => self.range.end,
            // It may have written a part.
            Some(Err(_)) => self.segment.file_len().unwrap_or(self.range.end),
            None => 0,
        };
        self.segment.state(|state| {
            // Under one lock with the rest: a read that does not find it in
            // memory finds it in the file.
            state
                .unwritten
                .retain(|(_, bytes)| !Arc::ptr_eq(bytes, &self.bytes));
            if self.range.is_empty() {
                return;
            }
            // Other writes may have made it longer since it was asked for.
            self.segment
                .set_file_len(state, state.file_len.max(file_len));
            let written =
                written.unwrap_or_else(|| Err(io::Error::other("a batch was not written")));
            if let Err(e) = written {
                return state.fail(e);
            }
            state.ahead.push(self.range.clone());
            while let Some(next) = state.ahead.iter().position(|b| b.start == state.written) {
                state.written = state.ahead.swap_remove(next).end;
            }
        });
    }
}

/// What segments hold together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub records: u64,
    /// The bytes of their payloads.
    pub live_bytes: u64,
}

/// The segments in use, by the index that slots hold.
#[derive(Default)]
pub struct Segments {
    /// Each index has a lock of its own, so that finding a segment waits for
    /// nobody who looks for another.
    table: boxcar::Vec<Mutex<Option<Arc<Segment>>>>,
    /// The indexes of segments that went.
    free: Mutex<Vec<u32>>,
    /// The numbers of what there is a file for and no segment.
    leftovers: Mutex<Vec<(u64, Arc<Charge>)>>,
    spares: Mutex<Vec<Spare>>,
    most_spares: usize,
}

impl Segments {
    /// Keeps so many files of segments that go, for others.
    pub fn with_spares(most_spares: usize) -> Self {
        Segments {
            most_spares,
            ..Segments::default()
        }
    }

    /// The last one kept: the system may still have what was in it in memory.
    pub fn take_spare(&self) -> Option<Spare> {
        self.spares.lock().pop()
    }

    /// Puts in a segment made by [`TierDir::create_segment`], which may grow
    /// to what `charge` holds.
    ///
    /// [`TierDir::create_segment`]: super::identity::TierDir::create_segment
    pub fn add(
        &self,
        header: SegmentHeader,
        file: File,
        charge: Charge,
    ) -> io::Result<Arc<Segment>> {
        charge.set_len(header.region);
        self.add_made(header, file, charge)
    }

    /// The same for one in the file of another, which has its length already.
    pub fn add_reused(&self, header: SegmentHeader, spare: Spare) -> io::Result<Arc<Segment>> {
        self.add_made(header, spare.file, spare.charge)
    }

    fn add_made(
        &self,
        header: SegmentHeader,
        file: File,
        charge: Charge,
    ) -> io::Result<Arc<Segment>> {
        let file = SegmentFile {
            header,
            file,
            charge: Arc::new(charge),
            made_here: true,
        };
        self.add_with(|index| Segment::new(index, Arc::new(file)))
    }

    /// Puts in one that a snapshot names, whose records end at `end`. It is
    /// removed as any other once no slot points to it: who binds them keeps it
    /// until that is done.
    pub fn add_recovered(&self, file: SegmentFile, end: u32) -> io::Result<Arc<Segment>> {
        self.add_with(|index| Segment::ended(index, Arc::new(file), end))
    }

    fn add_with(&self, make: impl FnOnce(u32) -> Segment) -> io::Result<Arc<Segment>> {
        let free = self.free.lock().pop();
        let index = match free {
            Some(index) => index,
            None => u32::try_from(self.table.push(Mutex::new(None)))
                .ok()
                .filter(|&index| index <= Place::MAX_SEGMENT)
                .ok_or_else(|| io::Error::other("the tier has too many segments"))?,
        };
        let segment = Arc::new(make(index));
        let _order = Order::enter(Level::Index);
        *self.table[index as usize].lock() = Some(segment.clone());
        Ok(segment)
    }

    #[cfg(test)]
    pub fn drop_spares(&self, gone: impl Fn(u64)) {
        for spare in self.spares.lock().drain(..) {
            gone(spare.number);
        }
    }

    /// The segment that a slot's location names. Called with the slot's lock
    /// held, so that the record still counts and its segment is there. While
    /// the caller keeps it, its file stays, and its index is no other's.
    pub fn get(&self, place: Place) -> Option<Arc<Segment>> {
        let _order = Order::enter(Level::Index);
        self.table.get(place.segment() as usize)?.lock().clone()
    }

    /// Keeps the file of a segment that was not made, and its room, until it is
    /// removed.
    pub fn add_leftover(&self, header: SegmentHeader, charge: Charge) {
        charge.set_len(header.region);
        self.leave(header.number, Arc::new(charge));
    }

    /// The same for a file that a start found and nothing names.
    pub fn leave(&self, number: u64, charge: Arc<Charge>) {
        self.leftovers.lock().push((number, charge));
    }

    pub fn has_leftovers(&self) -> bool {
        !self.leftovers.lock().is_empty()
    }

    /// How many files there are: each until it is unlinked. A spare being made a
    /// segment of is in neither for a moment.
    #[cfg(test)]
    pub fn files(&self) -> usize {
        let others = self.leftovers.lock().len() + self.spares.lock().len();
        let free = self.free.lock();
        self.table.count() - free.len() + others
    }

    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for (_, entry) in &self.table {
            let _order = Order::enter(Level::Index);
            if let Some(segment) = &*entry.lock() {
                segment.state(|state| {
                    totals.records += u64::from(state.records);
                    totals.live_bytes += u64::from(state.live_bytes);
                });
            }
        }
        totals
    }

    /// Takes out every sealed segment that has no record and that nobody
    /// keeps, and has `unlink` remove the file of each, but for those that are kept
    /// for others ([`Segments::with_spares`]). `false` when somebody
    /// keeps one, for another call to remove. One whose file cannot be removed
    /// stays too, as a leftover does: gives the last error.
    ///
    /// Waits for the disk, also to close the files.
    pub fn remove_empty(&self, unlink: impl Fn(u64) -> io::Result<()>) -> io::Result<bool> {
        assert_unlocked();
        let mut result = Ok(true);
        for (index, entry) in &self.table {
            let segment = match Self::take_empty(entry) {
                None => continue,
                Some(Err(Kept)) => {
                    result = result.map(|_| false);
                    continue;
                }
                Some(Ok(segment)) => segment,
            };
            // Only who is here adds one, one at a time.
            let wanted = self.spares.lock().len() < self.most_spares;
            let spare = match wanted {
                true => segment.into_spare(),
                false => Err(segment),
            };
            let segment = match spare {
                Ok(spare) => {
                    // Before its file can be taken, as below.
                    self.free.lock().push(index as u32);
                    self.spares.lock().push(spare);
                    continue;
                }
                Err(segment) => segment,
            };
            if let Err(e) = unlink(segment.header().number) {
                let _order = Order::enter(Level::Index);
                *entry.lock() = Some(Arc::new(segment));
                result = Err(e);
                continue;
            }
            // Before its room comes back: whoever takes that finds an index.
            self.free.lock().push(index as u32);
            drop(segment);
        }
        let leftovers = self.leftovers.lock();
        let numbers: Vec<_> = leftovers.iter().map(|(number, _)| *number).collect();
        drop(leftovers);
        for number in numbers {
            match unlink(number) {
                Ok(()) => self.leftovers.lock().retain(|(kept, _)| *kept != number),
                Err(e) => result = Err(e),
            }
        }
        result
    }

    /// Nobody can find an empty segment any more, except by its index here:
    /// whoever still keeps it had it before.
    fn take_empty(entry: &Mutex<Option<Arc<Segment>>>) -> Option<Result<Segment, Kept>> {
        let _order = Order::enter(Level::Index);
        let mut entry = entry.lock();
        let segment = entry.take_if(|segment| segment.is_empty())?;
        Some(Arc::try_unwrap(segment).map_err(|kept| {
            *entry = Some(kept);
            Kept
        }))
    }
}

/// An empty segment that somebody keeps.
struct Kept;

#[cfg(all(test, not(kividb_loom)))]
mod tests {
    use super::*;
    use crate::tier::ExtentId;
    use crate::tier::extent::ExtentTable;
    use crate::tier::identity::TierDir;
    use crate::tier::identity::tests::{with_failing, with_panic};
    use crate::tier::room::Room;
    use rand::rngs::StdRng;
    use rand::seq::SliceRandom;
    use rand::{Rng, SeedableRng};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

    const BLOCK: u32 = 64;

    struct Tier {
        path: tempfile::TempDir,
        dir: TierDir,
        segments: Segments,
        room: Arc<Room>,
    }

    impl Tier {
        fn new() -> Self {
            let path = tempfile::tempdir().unwrap();
            let dir = TierDir::create(path.path()).unwrap();
            let segments = Segments::default();
            Tier {
                path,
                dir,
                segments,
                room: Arc::new(Room::new(u64::MAX)),
            }
        }

        fn charge(&self, len: u32) -> Charge {
            Charge::take(&self.room, len).unwrap()
        }

        /// A segment with room for this many blocks.
        fn add(&self, blocks: u32) -> Arc<Segment> {
            let (header, file) = self.dir.create_segment(BLOCK, BLOCK).unwrap();
            let len = BLOCK * (blocks + 1);
            self.segments.add(header, file, self.charge(len)).unwrap()
        }

        fn remove_empty(&self) -> io::Result<bool> {
            self.segments
                .remove_empty(|number| self.dir.unlink_segment(number))
        }

        fn files(&self) -> Vec<String> {
            segment_files(self.path.path())
        }
    }

    fn segment_files(path: &Path) -> Vec<String> {
        let names = std::fs::read_dir(path).unwrap();
        let mut names: Vec<String> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "identity")
            .collect();
        names.sort();
        names
    }

    fn batch(segment: &Arc<Segment>, blocks: u32) -> Batch {
        let len = blocks * BLOCK;
        Batch::new(segment, len, len)
            .unwrap()
            .expect("there is room")
    }

    fn write(batch: Batch) {
        batch.write().unwrap();
    }

    fn fill(batch: &Batch, byte: u8) {
        batch.bytes.write().resize(batch.range.len(), byte);
    }

    fn lost() -> io::Result<()> {
        Err(io::Error::other("lost"))
    }

    fn never_run(_: &File) -> io::Result<()> {
        panic!("there is nothing to sync")
    }

    /// What is said of the record at the start of each of the first blocks.
    fn synced(segment: &Segment, blocks: u32) -> String {
        (1..=blocks)
            .map(|block| match segment.synced(block * BLOCK) {
                Synced::Yes => 'y',
                Synced::Pending => '.',
                Synced::Never => 'n',
            })
            .collect()
    }

    #[test]
    fn a_batch_is_written_where_its_range_is() {
        let tier = Tier::new();
        let segment = tier.add(4);
        let (first, second) = (batch(&segment, 1), batch(&segment, 2));
        assert_eq!((first.range(), second.range()), (64..128, 128..256));
        fill(&first, 1);
        fill(&second, 2);
        write(second);
        write(first);
        segment.sync(|| {}).unwrap();
        let name = tier.path.path().join(&tier.files()[0]);
        let bytes = std::fs::read(name).unwrap();
        assert_eq!(SegmentHeader::decode(&bytes).unwrap(), *segment.header());
        assert_eq!(bytes[64..], [[1; 64], [2; 64], [2; 64]].concat());
        assert_eq!(segment.synced_end(), 256);
    }

    #[test]
    fn a_batch_takes_what_is_left() {
        let tier = Tier::new();
        let segment = tier.add(4);
        let range = |least, most| {
            let made = Batch::new(&segment, least, most).unwrap()?;
            let range = made.range();
            write(made);
            Some(range)
        };
        assert_eq!(range(1, 65), Some(64..192), "rounded up");
        assert_eq!(range(64, u32::MAX), Some(192..320), "what is left");
        assert_eq!(range(1, 1), None);

        let segment = tier.add(4);
        write(batch(&segment, 3));
        assert!(Batch::new(&segment, 65, 65).unwrap().is_none());
        write(Batch::new(&segment, 1, 1).unwrap().expect("this one fits"));
        segment.seal();
        segment.sync(|| {}).unwrap();
        assert_eq!(synced(&segment, 4), "yyyy", "a sealed one is synced as any");
    }

    #[test]
    fn a_batch_no_segment_has_room_for_is_refused() {
        let tier = Tier::new();
        let (header, file) = tier.dir.create_segment(BLOCK, BLOCK).unwrap();
        let charge = tier.charge(5 * BLOCK + 63);
        let segment = tier.segments.add(header, file, charge).unwrap();
        for least in [0, 4 * BLOCK + 1, u32::MAX - 1, u32::MAX] {
            let error = Batch::new(&segment, least, u32::MAX).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{least}");
        }
        let all = Batch::new(&segment, 1, u32::MAX).unwrap();
        assert_eq!(all.expect("there is room").range(), 64..320);
        assert!(Batch::new(&segment, 1, 1).unwrap().is_none());
    }

    #[test]
    fn a_batch_gives_back_what_it_does_not_use() {
        let tier = Tier::new();
        let segment = tier.add(8);
        let mut first = batch(&segment, 8);
        first.cut(65);
        assert_eq!(first.range(), 64..192);
        first.cut(u32::MAX);
        first.cut(129);
        assert_eq!(first.range(), 64..192, "it does not grow");
        let second = batch(&segment, 2);
        first.cut(1);
        assert_eq!(first.range(), 64..192, "another one follows");
        write(first);
        write(second);
        let mut unused = batch(&segment, 4);
        unused.cut(0);
        assert_eq!(unused.range(), 320..320);
        drop(unused);
        segment.sync(|| {}).unwrap();
        assert_eq!(batch(&segment, 1).range(), 320..384);
        assert_eq!(
            synced(&segment, 5),
            "yyyyn",
            "that one was dropped unwritten"
        );
    }

    #[test]
    fn a_sync_covers_only_what_is_written_without_a_gap() {
        let tier = Tier::new();
        let segment = tier.add(6);
        let mut batches: Vec<_> = (0..4).map(|_| Some(batch(&segment, 1))).collect();
        let mut write = |i: usize| write(batches[i].take().unwrap());
        segment.sync_with(never_run).unwrap();
        write(1);
        write(3);
        segment.sync_with(never_run).unwrap();
        assert_eq!(synced(&segment, 4), "....");
        write(0);
        segment.sync(|| {}).unwrap();
        assert_eq!(synced(&segment, 4), "yy..", "the third is not written");
        write(2);
        assert_eq!(synced(&segment, 4), "yy..", "no sync since");
        segment.sync(|| {}).unwrap();
        assert_eq!(synced(&segment, 5), "yyyy.");
        segment.sync_with(never_run).unwrap();
    }

    #[test]
    fn a_write_that_ends_during_a_sync_waits_for_the_next() {
        let tier = Tier::new();
        let segment = tier.add(6);
        let (first, second) = (batch(&segment, 1), batch(&segment, 1));
        write(first);
        let during = |file: &File| {
            write(second);
            write(batch(&segment, 1));
            file.sync_data()
        };
        segment.sync_with(during).unwrap();
        assert_eq!(synced(&segment, 3), "y..");
        segment.sync(|| {}).unwrap();
        assert_eq!(synced(&segment, 3), "yyy");
    }

    /// A record that starts where the synced part ends is the first that is
    /// not synced.
    #[test]
    fn a_record_is_synced_with_its_whole_batch() {
        let tier = Tier::new();
        let segment = tier.add(6);
        write(batch(&segment, 2));
        let pending = batch(&segment, 1);
        segment.sync(|| {}).unwrap();
        let end = segment.synced_end();
        assert_eq!(end, 3 * BLOCK);
        assert_eq!(segment.synced(end - 1), Synced::Yes);
        assert_eq!(segment.synced(end), Synced::Pending);
        drop(pending);
        assert_eq!(segment.synced(end - 1), Synced::Yes);
        assert_eq!(segment.synced(end), Synced::Never);
    }

    #[test]
    fn a_failed_sync_is_final() {
        let tier = Tier::new();
        let segment = tier.add(6);
        write(batch(&segment, 1));
        segment.sync(|| {}).unwrap();
        write(batch(&segment, 1));
        let open = batch(&segment, 1);
        let error = segment.sync_with(|_| lost()).unwrap_err();
        assert_eq!(error.to_string(), "lost");
        assert_eq!(synced(&segment, 3), "ynn");
        assert!(!open.add_record(1));
        // The system reports it once: a sync after it would succeed.
        let unasked = |_: &File, _: &[u8], _| panic!("nothing more is written");
        assert_eq!(open.write_with(unasked).unwrap_err().to_string(), "lost");
        let error = segment.sync_with(never_run).unwrap_err();
        assert_eq!(error.to_string(), "lost");
        assert_eq!(synced(&segment, 4), "ynnn");
        assert!(Batch::new(&segment, 1, 1).unwrap().is_none());
    }

    #[test]
    fn a_failed_write_is_final() {
        let tier = Tier::new();
        let failures: [fn(Batch); 2] = [
            |batch| assert!(batch.write_with(|_, _, _| lost()).is_err()),
            drop,
        ];
        for fail in failures {
            let segment = tier.add(6);
            write(batch(&segment, 1));
            segment.sync(|| {}).unwrap();
            write(batch(&segment, 1));
            let failing = batch(&segment, 1);
            write(batch(&segment, 1));
            // Also when it fails during a sync that succeeds.
            let during = |file: &File| {
                fail(failing);
                file.sync_data()
            };
            assert!(segment.sync_with(during).is_err());
            assert_eq!(synced(&segment, 4), "ynnn");
            assert!(segment.sync_with(never_run).is_err());
            assert!(Batch::new(&segment, 1, 1).unwrap().is_none());
        }
    }

    /// Writes the first `len` bytes of a batch, and then fails.
    fn write_part(batch: Batch, len: u32) {
        let part = |file: &File, bytes: &[u8], at| {
            file.write_all_at(&bytes[..len as usize], at)?;
            lost()
        };
        assert_eq!(batch.write_with(part).unwrap_err().to_string(), "lost");
    }

    fn file_len(segment: &Segment) -> u64 {
        segment.file.metadata().unwrap().len()
    }

    #[test]
    fn a_failed_write_counts_as_far_as_it_came() {
        for len in [0, 1, 100, 2 * BLOCK] {
            let tier = Tier::new();
            let segment = tier.add(6);
            write_part(batch(&segment, 2), len);
            assert_eq!(file_len(&segment), u64::from(BLOCK + len));
            assert_eq!(tier.room.lengths(), file_len(&segment));
        }
    }

    /// Whichever of them ends first, and wherever in the file it is.
    #[test]
    fn a_failed_write_counts_with_those_that_run_meanwhile() {
        for (failing, other) in [(0, 1), (1, 0)] {
            for other_ends_first in [false, true] {
                let tier = Tier::new();
                let segment = tier.add(6);
                let mut batches = [(); 2].map(|()| Some(batch(&segment, 2)));
                let failing = batches[failing].take().unwrap();
                let other = batches[other].take().unwrap();
                if other_ends_first {
                    write(other);
                    write_part(failing, 1);
                } else {
                    let during = |file: &File, bytes: &[u8], at| {
                        write_part(failing, 1);
                        file.write_all_at(bytes, at)
                    };
                    other.write_with(during).unwrap();
                }
                assert_eq!(tier.room.lengths(), file_len(&segment));
            }
        }
    }

    /// Then the whole batch counts, and the error is still that of the write.
    #[test]
    fn a_failed_write_whose_length_is_not_known() {
        let tier = Tier::new();
        let segment = tier.add(6);
        let failing = batch(&segment, 2);
        with_failing(["segment length"; 2], || write_part(failing, 1));
        assert_eq!(segment.check().unwrap_err().to_string(), "lost");
        assert_eq!(tier.room.lengths(), u64::from(3 * BLOCK));
    }

    /// Each record is as durable as its own segment made it, whatever became
    /// of the others that were asked for with it.
    #[test]
    fn a_failure_is_of_one_segment() {
        let tier = Tier::new();
        let segments = [tier.add(3), tier.add(3), tier.add(3)];
        for segment in &segments {
            write(batch(segment, 1));
        }
        segments[0].sync(|| {}).unwrap();
        segments[1].sync_with(|_| lost()).unwrap_err();
        let all = || segments.each_ref().map(|segment| synced(segment, 1));
        assert_eq!(all(), ["y", "n", "."]);
        segments[2].sync(|| {}).unwrap();
        assert_eq!(all(), ["y", "n", "y"]);
    }

    #[test]
    fn a_segment_goes_once_sealed_empty_and_let_go() {
        let tier = Tier::new();
        let kept = tier.add(6);
        let segment = tier.add(6);
        let place = segment.place(BLOCK);
        let open = batch(&segment, 1);
        assert!(open.add_record(1) && open.add_record(1));
        let both = ["seg-0.dat", "seg-1.dat"];
        let stays = |why: &str| {
            tier.remove_empty().unwrap();
            assert_eq!(tier.files(), both, "{why}");
            assert!(tier.segments.get(place).is_some());
        };
        assert!(!segment.remove_record(1));
        assert!(!segment.remove_record(1));
        stays("not sealed");
        assert!(open.add_record(1));
        segment.seal();
        stays("a record");
        assert!(segment.remove_record(1));
        stays("a batch, and two that keep it");
        write(open);
        stays("two that keep it");
        let pin = tier.segments.get(place).unwrap();
        drop(segment);
        stays("a pin");
        drop(pin);
        tier.remove_empty().unwrap();
        assert_eq!(tier.files(), both[..1]);
        assert!(tier.segments.get(place).is_none());

        let next = tier.add(6);
        assert_eq!(next.place(BLOCK), place, "the index is used again");
        assert_eq!(next.header().number, 2, "the number is not");
        assert_eq!(kept.header().number, 0);
    }

    /// A segment whose file is for another, unless somebody has it, something links it,
    /// or it is not known to be as it was written.
    #[test]
    fn a_file_is_kept_for_another_segment_or_removed() {
        for case in [
            "alone",
            "captured",
            "linked",
            "room shared",
            "failed",
            "looked at",
            "enough",
        ] {
            let mut tier = Tier::new();
            tier.segments = Segments::with_spares(usize::from(case != "enough"));
            let segment = tier.add(3);
            write(batch(&segment, 2));
            segment.sync(|| {}).unwrap();
            let number = segment.header().number;
            let name = tier.path.path().join(&tier.files()[0]);
            let link = tier.path.path().join("link");
            let inode = segment.file.metadata().unwrap().ino();
            let (mut captured, mut room) = (None, None);
            match case {
                "captured" => captured = Some(segment.captured()),
                "linked" => std::fs::hard_link(&name, &link).unwrap(),
                "room shared" => room = Some(segment.charge().clone()),
                "failed" => {
                    write(batch(&segment, 1));
                    let lost = with_failing(["segment data sync"; 2], || segment.sync(|| {}));
                    lost.unwrap_err();
                }
                _ => {}
            }
            segment.seal();
            drop(segment);
            let looked_at = if case == "looked at" {
                "segment links"
            } else {
                ""
            };
            let removed = with_failing([looked_at; 2], || tier.remove_empty().unwrap());
            assert!(removed, "{case}");
            let spare = tier.segments.take_spare();
            assert_eq!(spare.is_some(), case == "alone", "{case}");
            assert_eq!(name.exists(), case == "alone", "{case}");
            drop((captured, room));
            let Some(spare) = spare else {
                continue;
            };
            assert_eq!((spare.number, tier.room.taken()), (number, 4 * 64));
            assert_eq!(tier.room.lengths(), 3 * 64, "as long as it was written");
            let header = tier.dir.reuse_segment(number, &spare.file, BLOCK, BLOCK);
            let next = tier.segments.add_reused(header.unwrap(), spare).unwrap();
            assert_eq!(next.header().number, number + 1);
            assert_eq!(next.file.metadata().unwrap().ino(), inode);
            assert_eq!((tier.room.lengths(), next.synced_end()), (3 * 64, 64));
            assert_eq!(next.place(0).segment(), 0, "the index is free");
            // What was there is not read, and the file grows only past its end.
            assert!(next.read(64, 0).is_err());
            write(batch(&next, 1));
            assert_eq!(tier.room.lengths(), 3 * 64);
            write(batch(&next, 2));
            assert_eq!(tier.room.lengths(), 4 * 64);
            assert_eq!(tier.files(), [format!("seg-{}.dat", number + 1)]);
        }
    }

    #[test]
    fn a_file_that_cannot_be_removed_keeps_its_segment() {
        let tier = Tier::new();
        for _ in 0..3 {
            tier.add(1).seal();
        }
        let refused = |number| match number {
            1 => lost(),
            _ => tier.dir.unlink_segment(number),
        };
        for _ in 0..2 {
            assert!(tier.segments.remove_empty(refused).is_err());
            assert_eq!(tier.files(), ["seg-1.dat"]);
        }
        let first = tier.add(1).place(0).segment();
        let second = tier.add(1).place(0).segment();
        assert!(first != 1 && second != 1, "its index is still its own");
        // One that is gone already is removed.
        std::fs::remove_file(tier.path.path().join("seg-1.dat")).unwrap();
        tier.remove_empty().unwrap();
        assert_eq!(tier.add(1).place(0).segment(), 1);
    }

    /// Whatever its length, and whether it has a segment or was left when one was
    /// not made.
    #[test]
    fn a_file_keeps_its_room_until_it_is_gone() {
        let tier = Tier::new();
        let lens = [3, 5, 9].map(|blocks| u64::from(BLOCK * (blocks + 1)));
        let [first, second, third] = [3, 5, 9].map(|blocks| tier.add(blocks));
        assert_eq!(tier.room.taken(), lens.iter().sum::<u64>());
        assert!(Batch::new(&first, 4 * BLOCK, 4 * BLOCK).is_err());
        write(batch(&first, 3));
        assert_eq!(file_len(&first), lens[0], "it grows to its room");
        let made = with_failing(["segment sync dir", "segment unlink"], || {
            tier.dir.create_segment(BLOCK, BLOCK)
        });
        let leftover = made.unwrap_err().leftover.unwrap();
        tier.segments.add_leftover(leftover, tier.charge(1000));
        let all = lens.iter().sum::<u64>() + 1000;

        for segment in [&first, &second, &third] {
            segment.seal();
        }
        drop((first, second));
        for _ in 0..2 {
            let removed = with_failing(["segment unlink"; 2], || tier.remove_empty());
            assert!(removed.is_err());
            assert_eq!((tier.room.taken(), tier.files().len()), (all, 4));
        }
        // The first unlink panics, and the others fail.
        let removed = with_panic(["segment unlink"; 2], || tier.remove_empty());
        assert!(removed.is_err());
        assert_eq!((tier.room.taken(), tier.files().len()), (all, 4));

        assert!(!tier.remove_empty().unwrap(), "the third is held");
        assert_eq!((tier.room.taken(), tier.files().len()), (lens[2], 1));
        drop(third);
        assert!(tier.remove_empty().unwrap());
        assert_eq!((tier.room.taken(), tier.files().len()), (0, 0));
    }

    /// A segment that failed goes as any other, once its records did.
    #[test]
    fn a_failed_segment_goes_too() {
        let tier = Tier::new();
        let segment = tier.add(3);
        let open = batch(&segment, 1);
        assert!(open.add_record(1));
        drop(open);
        assert_eq!(synced(&segment, 1), "n");
        tier.remove_empty().unwrap();
        assert!(segment.remove_record(1));
        drop(segment);
        assert_eq!(tier.files().len(), 1);
        tier.remove_empty().unwrap();
        assert!(tier.files().is_empty());
    }

    /// Whoever waits for a sync looks the ids up once. Then a release, against
    /// the rules, and another record under the same id change nothing.
    #[test]
    fn a_record_looked_up_stays_the_one_that_is_asked_about() {
        let tier = Tier::new();
        let table = ExtentTable::<4, 2, 8>::new();
        let append = |segment: &Arc<Segment>| {
            let open = batch(segment, 1);
            assert!(open.add_record(1));
            let id = table.take(|_| true).unwrap();
            (id.place(segment.place(open.range().start)), open)
        };
        let find = |id: ExtentId| {
            let found = table.locate(id, |place| (tier.segments.get(place), place.offset()));
            let (segment, offset) = found.unwrap();
            (segment.unwrap(), offset)
        };
        let (old, new) = (tier.add(1), tier.add(1));
        let (id, open) = append(&old);
        let (asked, offset) = find(id);
        table.release(id).unwrap();
        old.remove_record(1);
        old.seal();
        drop(old);
        let (again, other) = append(&new);
        assert_eq!(again, id);
        write(other);
        new.sync(|| {}).unwrap();
        let (found, at) = find(id);
        assert_eq!(found.synced(at), Synced::Yes);
        assert_eq!(asked.synced(offset), Synced::Pending);
        drop(open);
        assert_eq!(asked.synced(offset), Synced::Never);
        tier.remove_empty().unwrap();
        assert_eq!(tier.files().len(), 2, "it is kept meanwhile");
        drop(asked);
        tier.remove_empty().unwrap();
        assert_eq!(tier.files(), ["seg-1.dat"]);
    }

    /// Against a plain list of blocks: which are written, and which a sync
    /// that succeeded began after.
    #[test]
    fn it_does_what_the_model_does() {
        let tier = Tier::new();
        let (header, file) = tier.dir.create_segment(BLOCK, BLOCK).unwrap();
        for seed in 0..300 {
            let mut rng = StdRng::seed_from_u64(seed);
            let file = file.try_clone().unwrap();
            let charge = tier.charge(41 * BLOCK);
            let segment = tier.segments.add(header, file, charge).unwrap();
            let mut written = [false; 40];
            let (mut durable, mut failed, mut given) = (0, false, 0);
            let mut open: Vec<Batch> = Vec::new();
            for step in 0..60 {
                // A step may run while a sync does.
                let mut change = |rng: &mut StdRng, failed: &mut bool| {
                    if rng.gen_bool(0.5) {
                        let blocks = rng.gen_range(1..4);
                        let made = Batch::new(&segment, blocks * BLOCK, blocks * BLOCK).unwrap();
                        assert_eq!(made.is_some(), !*failed && given + blocks <= 40);
                        given += if made.is_some() { blocks } else { 0 };
                        open.extend(made);
                    } else if let Some(at) = (0..open.len()).collect::<Vec<_>>().choose(rng) {
                        let done = open.swap_remove(*at);
                        let range = done.range();
                        if rng.gen_bool(0.02) {
                            drop(done);
                            *failed = true;
                        } else {
                            assert_eq!(done.write().is_err(), *failed);
                            let blocks = range.start / BLOCK - 1..range.end / BLOCK - 1;
                            blocks.for_each(|block| written[block as usize] = true);
                        }
                    }
                    written.iter().take_while(|&&written| written).count()
                };
                let before = change(&mut rng, &mut failed);
                if rng.gen_bool(0.4) {
                    let failed_before = failed;
                    let fails = rng.gen_bool(0.03);
                    let done = segment.sync_with(|_| {
                        change(&mut rng, &mut failed);
                        change(&mut rng, &mut failed);
                        if fails { lost() } else { Ok(()) }
                    });
                    let ran = !failed_before && before > durable;
                    failed |= ran && fails;
                    assert_eq!(done.is_err(), failed, "seed {seed}, step {step}");
                    if !failed {
                        durable = before;
                    }
                }
                let expected: String = (0..40)
                    .map(|block| match block < durable {
                        true => 'y',
                        false if failed => 'n',
                        false => '.',
                    })
                    .collect();
                assert_eq!(synced(&segment, 40), expected, "seed {seed}, step {step}");
            }
            drop(open);
        }
    }

    /// Threads append, sync, look up and release, each its own records, while
    /// one removes what is empty.
    #[test]
    fn threads_share_the_segments() {
        const LEN: u32 = 129 * BLOCK;
        let tier = Tier::new();
        let table = <ExtentTable>::new();
        let make = || {
            let (header, file) = tier.dir.create_segment(BLOCK, BLOCK).unwrap();
            tier.segments.add(header, file, tier.charge(LEN)).unwrap()
        };
        let active = Mutex::new(make());
        let (stop, most) = (AtomicBool::new(false), AtomicU32::new(0));
        let append = |rng: &mut StdRng| loop {
            let segment = active.lock().clone();
            if let Some(open) = Batch::new(&segment, BLOCK, BLOCK).unwrap() {
                let offset = open.range().start;
                let byte = rng.r#gen();
                fill(&open, byte);
                assert!(open.add_record(1));
                let id = table.take(|_| true).unwrap().place(segment.place(offset));
                write(open);
                return (id, [byte; BLOCK as usize]);
            }
            let next = make();
            most.fetch_max(next.place(0).segment(), SeqCst);
            let mut active = active.lock();
            if Arc::ptr_eq(&active, &segment) {
                segment.seal();
                *active = next;
            } else {
                next.seal();
            }
        };
        let find = |id| {
            let found = table.locate(id, |place| (tier.segments.get(place), place.offset()));
            let (segment, offset) = found.expect("it is not released");
            (segment.expect("it has a record"), offset)
        };
        std::thread::scope(|scope| {
            let remover = scope.spawn(|| {
                while !stop.load(SeqCst) {
                    tier.remove_empty().unwrap();
                }
            });
            let workers: Vec<_> = (0..6)
                .map(|seed| {
                    let (append, find, table) = (&append, &find, &table);
                    scope.spawn(move || {
                        let mut rng = StdRng::seed_from_u64(seed);
                        let mut mine = Vec::new();
                        for _ in 0..1500 {
                            mine.push(append(&mut rng));
                            let at = rng.gen_range(0..mine.len());
                            let (id, bytes) = mine[at];
                            let (segment, offset) = find(id);
                            let mut read = [0; BLOCK as usize];
                            segment
                                .file
                                .read_exact_at(&mut read, offset.into())
                                .unwrap();
                            assert_eq!(read, bytes);
                            if rng.gen_bool(0.05) {
                                segment.sync_with(|_| Ok(())).unwrap();
                            }
                            if mine.len() > rng.gen_range(0..100) {
                                mine.swap_remove(at);
                                let place = table.release(id).unwrap();
                                assert_eq!(place, segment.place(offset));
                                segment.remove_record(1);
                            }
                        }
                        for (id, _) in mine {
                            let (segment, _) = find(id);
                            table.release(id).unwrap();
                            segment.remove_record(1);
                        }
                    })
                })
                .collect();
            let done: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
            stop.store(true, SeqCst);
            remover.join().unwrap();
            assert!(done.iter().all(Result::is_ok));
        });
        tier.remove_empty().unwrap();
        let last = active.into_inner();
        assert_eq!(tier.files(), [format!("seg-{}.dat", last.header().number)]);
        assert!(last.header().number > 50, "many segments came and went");
        assert!(most.into_inner() < 60, "their indexes were used again");
        assert_eq!(*last.state.lock().ahead, []);
    }

    #[test]
    #[cfg(debug_assertions)]
    fn a_wait_for_the_disk_with_a_lock_held_panics() {
        let tier = Tier::new();
        let table = ExtentTable::<4, 2, 8>::new();
        let segment = tier.add(6);
        let id = table.take(|_| true).unwrap().place(segment.place(BLOCK));
        let panics = |f: &dyn Fn()| {
            let run = || table.locate(id, |_| f());
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err()
        };
        assert!(panics(&|| drop(segment.sync(|| {}))));
        assert!(panics(&|| write(batch(&segment, 1))));
        assert!(panics(&|| drop(tier.remove_empty())));
        assert!(panics(&|| drop(tier.dir.create_segment(BLOCK, BLOCK))));
        assert!(panics(&|| drop(tier.dir.unlink_segment(9))));
        assert!(!panics(&|| assert!(
            tier.segments.get(segment.place(0)).is_some()
        )));
    }
}

/// Segments, a few batches long, in every order their threads can run in:
///
/// `RUSTFLAGS="--cfg kividb_loom" cargo test --release --lib tier::segment`
///
/// What the disk has is a flag for each block here: nothing is written.
#[cfg(all(test, kividb_loom))]
mod loom_tests {
    use super::*;
    use crate::tier::extent::ExtentTable;
    use crate::tier::room::Room;
    use loom::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use loom::thread;
    use std::sync::OnceLock;

    const BLOCK: u32 = 64;

    fn explore(run: impl Fn() + Send + Sync + 'static) {
        loom::model::Builder::new().check(run);
    }

    fn add(segments: &Segments, blocks: u32) -> Arc<Segment> {
        static FILE: OnceLock<File> = OnceLock::new();
        let file = FILE.get_or_init(|| tempfile::tempfile().unwrap());
        add_file(segments, file.try_clone().unwrap(), blocks)
    }

    fn add_file(segments: &Segments, file: File, blocks: u32) -> Arc<Segment> {
        let room = Arc::new(Room::new(u64::MAX));
        let charge = Charge::take(&room, BLOCK * (blocks + 1)).unwrap();
        add_charged(segments, file, charge)
    }

    fn add_charged(segments: &Segments, file: File, charge: Charge) -> Arc<Segment> {
        let header = SegmentHeader {
            region: BLOCK,
            align: BLOCK,
            number: 1,
            tier_id: [0; 16],
        };
        segments.add(header, file, charge).unwrap()
    }

    fn batch(segment: &Arc<Segment>) -> Batch {
        Batch::new(segment, BLOCK, BLOCK).unwrap().unwrap()
    }

    /// Whether each block is written, and whether it is on the disk.
    struct Disk {
        written: [AtomicBool; 2],
        durable: [AtomicBool; 2],
    }

    impl Disk {
        fn new() -> Arc<Self> {
            let flags = || std::array::from_fn(|_| AtomicBool::new(false));
            Arc::new(Disk {
                written: flags(),
                durable: flags(),
            })
        }

        fn write(&self, batch: Batch) {
            let block = (batch.range().start / BLOCK - 1) as usize;
            // Refused once a sync failed.
            let _ = batch.write_with(|_, _, _| {
                self.written[block].store(true, Relaxed);
                Ok(())
            });
        }

        /// Covers what was written when it began.
        fn sync(&self) -> io::Result<()> {
            let began = self.written.each_ref().map(|block| block.load(Relaxed));
            thread::yield_now();
            for (durable, written) in self.durable.iter().zip(began) {
                durable.fetch_or(written, Relaxed);
            }
            Ok(())
        }

        fn check(&self, segment: &Segment) {
            for (block, durable) in (1..).zip(&self.durable) {
                if segment.synced(block * BLOCK) == Synced::Yes {
                    assert!(durable.load(Relaxed), "block {block} is not on the disk");
                }
            }
        }
    }

    #[test]
    fn a_sync_covers_no_write_that_ends_after_it_began() {
        explore(|| {
            let (segment, disk) = (add(&Segments::default(), 2), Disk::new());
            let (first, second) = (batch(&segment), batch(&segment));
            let writer = {
                let disk = disk.clone();
                thread::spawn(move || disk.write(second))
            };
            let syncer = {
                let (segment, disk) = (segment.clone(), disk.clone());
                thread::spawn(move || {
                    segment.sync_with(|_| disk.sync()).unwrap();
                    disk.check(&segment);
                })
            };
            disk.write(first);
            writer.join().unwrap();
            syncer.join().unwrap();
            disk.check(&segment);
            segment.sync_with(|_| disk.sync()).unwrap();
            assert_eq!(segment.synced_end(), 3 * BLOCK);
        });
    }

    /// The first block never reaches the disk, and the system says so to one
    /// of the syncs.
    #[test]
    fn a_failure_told_to_one_sync_is_known_to_all() {
        explore(|| {
            let (segment, disk) = (add(&Segments::default(), 2), Disk::new());
            let second = {
                disk.write(batch(&segment));
                batch(&segment)
            };
            let told = Arc::new(AtomicBool::new(false));
            let sync = |segment: &Segment, told: &AtomicBool| {
                segment.sync_with(|_| match told.swap(true, Relaxed) {
                    true => Ok(()),
                    false => Err(io::ErrorKind::Other.into()),
                })
            };
            let syncer = {
                let (segment, told) = (segment.clone(), told.clone());
                thread::spawn(move || sync(&segment, &told).is_err())
            };
            let writer = thread::spawn(move || disk.write(second));
            assert!(sync(&segment, &told).is_err());
            assert_eq!(segment.synced(BLOCK), Synced::Never);
            assert!(syncer.join().unwrap());
            writer.join().unwrap();
            assert_eq!(segment.synced(2 * BLOCK), Synced::Never);
        });
    }

    /// A batch that fails during a sync: what is said of it and of the one
    /// before it does not change afterwards.
    #[test]
    fn an_answer_that_is_final_stays() {
        explore(|| {
            let (segment, disk) = (add(&Segments::default(), 2), Disk::new());
            disk.write(batch(&segment));
            let failing = batch(&segment);
            let syncer = {
                let (segment, disk) = (segment.clone(), disk.clone());
                thread::spawn(move || segment.sync_with(|_| disk.sync()).is_ok())
            };
            let failure = thread::spawn(move || drop(failing));
            let seen = segment.synced(BLOCK);
            let synced = syncer.join().unwrap();
            failure.join().unwrap();
            let last = segment.synced(BLOCK);
            assert!(
                seen == Synced::Pending || seen == last,
                "{seen:?}, {last:?}"
            );
            assert_eq!(last == Synced::Yes, synced);
            assert_eq!(segment.synced(2 * BLOCK), Synced::Never);
        });
    }

    /// The length found after a write that failed is an old one when the other
    /// write ends before it is counted.
    #[test]
    fn a_failed_write_does_not_undo_what_another_counts() {
        explore(|| {
            let segments = Segments::default();
            let file = tempfile::tempfile().unwrap();
            file.set_len(BLOCK.into()).unwrap();
            let segment = add_file(&segments, file, 2);
            let (failing, other) = (batch(&segment), batch(&segment));
            let writer = thread::spawn(move || {
                // Refused once the first failed.
                let _ = other.write_with(|file, bytes, at| file.write_all_at(bytes, at));
            });
            let part = |file: &File, bytes: &[u8], at| {
                file.write_all_at(&bytes[..1], at)?;
                Err(io::ErrorKind::StorageFull.into())
            };
            assert!(failing.write_with(part).is_err());
            writer.join().unwrap();
            let len = segment.file.metadata().unwrap().len();
            assert_eq!(segment.file.charge.room().lengths(), len);
        });
    }

    /// A read finds its record's file there for as long as it keeps the
    /// segment, or does not find the record.
    #[test]
    fn a_pin_is_taken_against_the_last_release_and_the_unlink() {
        explore(|| {
            let segments = Arc::new(Segments::default());
            let table = Arc::new(ExtentTable::<2, 1, 1>::new());
            let unlinked = Arc::new(AtomicUsize::new(0));
            let id = {
                let segment = add(&segments, 1);
                let open = batch(&segment);
                assert!(open.add_record(1));
                segment.seal();
                table
                    .take(|_| true)
                    .unwrap()
                    .place(segment.place(open.range().start))
            };
            let reader = {
                let (segments, table) = (segments.clone(), table.clone());
                let unlinked = unlinked.clone();
                thread::spawn(move || {
                    let found = table.locate(id, |place| segments.get(place));
                    if let Some(segment) = found {
                        let segment = segment.expect("it has a record");
                        assert_eq!(unlinked.load(Relaxed), 0);
                        drop(segment);
                    }
                })
            };
            let remove = |segments: &Segments, unlinked: &AtomicUsize| {
                let unlink = |_| {
                    unlinked.fetch_add(1, Relaxed);
                    Ok(())
                };
                segments.remove_empty(unlink).unwrap();
            };
            let remover = {
                let (segments, unlinked) = (segments.clone(), unlinked.clone());
                thread::spawn(move || remove(&segments, &unlinked))
            };
            let place = table.release(id).unwrap();
            let segment = segments.get(place).expect("its record still counts");
            assert!(segment.remove_record(1));
            drop(segment);
            reader.join().unwrap();
            remover.join().unwrap();
            remove(&segments, &unlinked);
            assert_eq!(unlinked.load(Relaxed), 1);
            assert_eq!(*segments.free.lock(), [0]);
        });
    }

    #[test]
    fn who_takes_the_room_of_a_file_that_went_finds_its_index() {
        explore(|| {
            let room = Arc::new(Room::new(BLOCK.into()));
            let segments = Arc::new(Segments::default());
            let add = |charge| add_charged(&segments, tempfile::tempfile().unwrap(), charge);
            add(Charge::take(&room, BLOCK).unwrap()).seal();
            let remover = {
                let segments = segments.clone();
                thread::spawn(move || segments.remove_empty(|_| Ok(())).unwrap())
            };
            let charge = Charge::take(&room, BLOCK);
            let early = charge.is_some();
            if let Some(charge) = charge {
                assert_eq!(add(charge).index, 0);
            }
            remover.join().unwrap();
            assert_eq!(room.taken(), if early { BLOCK.into() } else { 0 });
            assert_eq!(segments.files(), usize::from(early));
        });
    }

    #[test]
    fn who_takes_a_file_that_is_kept_finds_its_index() {
        explore(|| {
            let room = Arc::new(Room::new(BLOCK.into()));
            let segments = Arc::new(Segments::with_spares(1));
            let charge = Charge::take(&room, BLOCK).unwrap();
            add_charged(&segments, tempfile::tempfile().unwrap(), charge).seal();
            let remover = {
                let segments = segments.clone();
                thread::spawn(move || segments.remove_empty(|_| panic!("it is kept")).unwrap())
            };
            if let Some(spare) = segments.take_spare() {
                let header = SegmentHeader {
                    region: BLOCK,
                    align: BLOCK,
                    number: 2,
                    tier_id: [0; 16],
                };
                assert_eq!(segments.add_reused(header, spare).unwrap().index, 0);
            }
            remover.join().unwrap();
            assert_eq!(room.taken(), u64::from(BLOCK));
            assert_eq!(segments.files(), 1);
        });
    }

    #[test]
    fn a_batch_has_its_range_before_the_seal_or_not_at_all() {
        explore(|| {
            let segment = add(&Segments::default(), 2);
            let append = |segment: Arc<Segment>| {
                move || {
                    let made = Batch::new(&segment, BLOCK, BLOCK).unwrap()?;
                    assert!(made.add_record(1));
                    let start = made.range().start;
                    made.write_with(|_, _, _| Ok(())).unwrap();
                    Some(start)
                }
            };
            let first = thread::spawn(append(segment.clone()));
            let second = thread::spawn(append(segment.clone()));
            segment.seal();
            let (first, second) = (first.join().unwrap(), second.join().unwrap());
            assert!(first.is_none() || first != second);
            let batches = u32::from(first.is_some()) + u32::from(second.is_some());
            let state = segment.state.lock();
            assert_eq!(state.records, batches);
            assert_eq!(
                (state.end, state.written),
                ((batches + 1) * BLOCK, state.end)
            );
        });
    }
}
