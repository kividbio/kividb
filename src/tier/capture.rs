//! What the engine asks of a store for its snapshots, full syncs and backups,
//! and for a start from a snapshot (`docs/design/TIERED_STORAGE.md`,
//! "Captures" and "Persistence, restart, replication").

use super::{Buf, Completion, Expect, ExtentId, SegmentStore};
use std::io;
use std::time::Instant;

/// Where a record is. A location is never given to another record, also not
/// after a restart, so that a snapshot can name records by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub segment: u64,
    pub offset: u32,
}

/// What a capture is taken for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureKind {
    /// Its records are named by a dump, and it may be published.
    Checkpoint,
    FullSync,
    Backup,
}

/// A published snapshot. The dump that goes with it names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotId {
    /// The id of the tier that published it: another may have one of the same
    /// number, and a dump can be copied there.
    pub tier: [u8; 16],
    /// Higher than that of any published before, also after a start from an
    /// earlier one.
    pub number: u64,
}

/// A snapshot that is there, as [`Captures::published`] lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Published {
    /// [`SnapshotId::number`].
    pub number: u64,
    /// Whether it holds records. So does one of which that cannot be told, as its
    /// files are damaged.
    pub values: bool,
}

/// Captures of the records that entries name at one moment.
///
/// The calls come in this order: [`capture`](Captures::capture), then the
/// engine takes its cut and freezes the dataset; [`resolve`](Captures::resolve)
/// for each frozen id, from as many threads as it likes;
/// [`resolved`](Captures::resolved); reads with
/// [`read_captured`](Captures::read_captured), or for a checkpoint
/// [`publish`](Captures::publish), and [`installed`](Captures::installed) once
/// the dump that names it is durable.
///
/// A capture that is dropped, resolved or not, has ended: it lets go of the
/// turn and of the files it holds. There is no other call for one that failed
/// or was cancelled.
///
/// All of these but [`try_capture`](Captures::try_capture) and
/// [`read_captured`](Captures::read_captured) may work on the filesystem or go
/// over every id released, the drop of a capture too. The engine calls them,
/// and drops a capture, with no lock held and writes going on, and never on a
/// thread that serves clients, but for a command that is itself the save and
/// has its client wait.
pub trait Captures: SegmentStore {
    /// A capture that has the turn.
    type Resolving: Send + Sync;
    /// One that knows where its records are, and holds them there.
    type Resolved: Send + Sync;

    /// Takes the turn, once the capture before has been
    /// [`resolved`](Captures::resolved) and what was released meanwhile is free. Waits
    /// for that: called with no lock held and before the engine's cut. From
    /// here on, an id that is released keeps its record's location until this
    /// capture is resolved, and is not given to another.
    fn capture(&self, kind: CaptureKind) -> io::Result<Self::Resolving>;

    /// The same without waiting, for a caller inside a write: `None` while
    /// another has the turn.
    fn try_capture(&self, kind: CaptureKind) -> io::Result<Option<Self::Resolving>>;

    /// Where the record of `extent` is, which an entry named at the cut and may
    /// name no more. The capture holds the record there from now on. Called
    /// once writes go on again: it may have to link a file.
    fn resolve(&self, capture: &Self::Resolving, extent: ExtentId) -> io::Result<Location>;

    /// Every id is resolved: the turn is let go of, and the ids released
    /// meanwhile go. It may take a while, with other calls served.
    fn resolved(&self, capture: Self::Resolving) -> Self::Resolved;

    /// Reads a record of the capture, as [`SegmentStore::read`] does. `at` is an
    /// answer of [`resolve`](Captures::resolve) for this capture.
    fn read_captured(
        &self,
        capture: &Self::Resolved,
        at: Location,
        expect: Expect,
        deadline: Instant,
    ) -> Completion<Buf>;

    /// Has a checkpoint's records outlast the process: once this has returned
    /// without an error, a start finds them by the snapshot's number, after a
    /// loss of power too. Waits for the disk. Only then may a dump that names
    /// the snapshot be put in place.
    ///
    /// No earlier snapshot goes by this. After an error a start may or may not
    /// find it; it is not to be named, and goes with those before the next
    /// [`installed`](Captures::installed). `InvalidInput` for a capture that is
    /// no [`CaptureKind::Checkpoint`].
    fn publish(&self, capture: Self::Resolved) -> io::Result<SnapshotId>;

    /// The dump that names `snapshot` is in place, durably: every snapshot
    /// before it goes. Not called when that is not certain.
    fn installed(&self, snapshot: SnapshotId);

    /// The tier's id, the same after a restart.
    fn tier_id(&self) -> [u8; 16];

    /// The snapshots that are there, by their numbers from the lowest: those a start
    /// might find. One whose [`publish`](Captures::publish) gave an error is among
    /// them, and one that is to go, until its files have gone. May wait for that.
    /// Also between [`recover`](Restart::recover) and [`bound`](Restart::bound), when
    /// the engine asks whether it is to go on: until then nothing is removed.
    fn published(&self) -> Vec<Published>;
}

/// A start from a snapshot: [`recover`](Restart::recover), then
/// [`bind`](Restart::bind) for each id the dump names, then
/// [`bound`](Restart::bound), and [`started`](Restart::started) at the end.
/// Before `bound` nothing but `bind` is called.
pub trait Restart: SegmentStore + Sized {
    /// Where the store was.
    type Place;

    /// Opens what is at a place, from the snapshot the dump to be loaded names.
    /// `NotFound` when it is not there, or is another tier's: never another one
    /// in its stead.
    ///
    /// `None` when there is no dump, or it names none: nothing is to be bound
    /// then, and no record there is anyone's. The snapshots there are stay, as
    /// at any start, until a later one is [`installed`](Captures::installed):
    /// [`TierStats::snapshots`](super::TierStats::snapshots) says how many.
    /// `InvalidData` when a file it needs is not there or not the one it was.
    /// [`SegmentStore::record_hash`] is what it was.
    fn recover(place: Self::Place, snapshot: Option<SnapshotId>) -> io::Result<Self>;

    /// `extent` is the id of the record at `at` from now on, with a payload of
    /// `len` bytes: the id it had when the snapshot was taken, which the record
    /// has too. The record is not read. `InvalidData` when the snapshot has
    /// nothing there, `OutOfMemory` when there is no room for the id. Each id
    /// once; several may not name one record.
    fn bind(&self, extent: ExtentId, at: Location, len: u32) -> io::Result<()>;

    /// Every id is bound. The others are free, and what no snapshot holds goes.
    /// [`SegmentStore::append`] is allowed from here on.
    fn bound(&self);

    /// A full sync is about to be loaded in place of the dataset: until
    /// [`started`](Restart::started) the disk may be used past its bound, as
    /// during a start.
    fn loading(&self);

    /// The start, or the load of a full sync, is over, however it ended.
    fn started(&self);
}
