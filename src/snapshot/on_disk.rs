//! The keys of an image whose values are on disk.
//!
//! An image is captured in three steps. [`Turn::take`] comes before writes are
//! held: from then on a record that is released stays where it is. With writes
//! held, the capture only holds the entries. With writes going on again,
//! [`resolve`] asks where each record is, writes the keys with those places to
//! a spill file, and lets go of the entries and of the turn: what stays in
//! memory does not grow with the keys. The records are then read by where they
//! are ([`Resolved::write`]).

use super::*;
use crate::store::promote::{self, Captured};
use crate::tier::capture::{CaptureKind, Captures, Location};
use crate::tier::store as tier_store;
use crate::tier::{Buf, Completion, Expect, SegmentStore as _};
use std::time::Instant;

/// A capture's turn at the storage tier, if it is on.
#[derive(Default)]
pub struct Turn(Option<tier_store::Resolving>);

impl Turn {
    /// Waits for the capture before to have resolved its records: no lock is
    /// held, nor are writes. A caller inside a write does not wait, as the one
    /// before may be waiting for that write to end: an error then.
    pub fn take(kind: CaptureKind) -> io::Result<Turn> {
        let Some(tier) = crate::tier::store().filter(|tier| tier.takes_captures()) else {
            return Ok(Turn(None));
        };
        if !crate::write_gate::held_by_this_thread() {
            return tier.capture(kind).map(|turn| Turn(Some(turn)));
        }
        match tier.try_capture(kind)? {
            Some(turn) => Ok(Turn(Some(turn))),
            None => Err(io::Error::other("another snapshot is being captured")),
        }
    }

    pub(super) fn is_taken(&self) -> bool {
        self.0.is_some()
    }
}

/// What a run of shards has on disk, as captured.
pub(super) enum Kept {
    /// Under a [`Turn`]: the entries are enough.
    Held(Vec<store::EntryRef>),
    /// Without one, each with its record held.
    Pinned(Vec<Captured>),
}

impl Kept {
    pub(super) fn new(turn: bool) -> Kept {
        match turn {
            true => Kept::Held(Vec::new()),
            false => Kept::Pinned(Vec::new()),
        }
    }

    /// `entry`, of the database at place `db`, whose shard is locked.
    pub(super) fn push(&mut self, entry: &store::EntryView<'_>, db: usize) {
        match self {
            Kept::Held(kept) => kept.push(entry.hold()),
            Kept::Pinned(kept) => kept.push(Captured::new(entry, db)),
        }
    }

    /// What the vector takes.
    pub(super) fn bytes(&self) -> usize {
        match self {
            Kept::Held(kept) => kept.capacity() * size_of::<store::EntryRef>(),
            Kept::Pinned(kept) => kept.capacity() * size_of::<Captured>(),
        }
    }

    /// About what its keys and values take in an image.
    fn image_bytes(&self) -> usize {
        let of = |entry: &store::EntryRef| {
            entry.key().len() + entry.disk().map_or(0, |at| at.len as usize) + 9
        };
        match self {
            Kept::Held(kept) => kept.iter().map(of).sum(),
            Kept::Pinned(kept) => kept.iter().map(|one| of(one.entry())).sum(),
        }
    }
}

/// The keys on disk of one database.
#[derive(Default)]
pub(super) struct OfDb {
    parts: Vec<Kept>,
    /// The database's identity at the capture ([`promote::identity_of`]).
    identity: u16,
}

impl OfDb {
    /// Of the database at place `db`, with writes held.
    pub(super) fn of(db: usize) -> OfDb {
        OfDb {
            parts: Vec::new(),
            identity: promote::identity_of(db),
        }
    }

    pub(super) fn push(&mut self, part: Kept) {
        self.parts.push(part);
    }

    pub(super) fn image_bytes(&self) -> usize {
        self.parts.iter().map(Kept::image_bytes).sum()
    }
}

/// How many keys are resolved before it is asked again whether the image is
/// wanted.
const RESOLVED_AT_ONCE: usize = 4096;

/// The keys on disk of an image, each with where its record is.
pub(super) struct Resolved {
    capture: Option<tier_store::Resolved>,
    dbs: Vec<Places>,
    spill: SpillStream,
}

/// Those of one database.
#[derive(Default)]
struct Places {
    /// Those with a place, laid out by [`write_located`].
    located: EncodedPart,
    count: usize,
    pinned: Vec<Vec<Captured>>,
}

/// Find out where the records of `dbs` are. The entries go, and the turn with
/// them. `not_counted` has what the vectors took, and from then on what is held
/// in their stead.
pub(super) fn resolve(
    turn: Turn,
    dbs: Vec<OfDb>,
    not_counted: &mut crate::memory_use::NotCounted,
    wanted: Option<&Wanted>,
) -> io::Result<Resolved> {
    let spill = disk_spill();
    let mut stream = SpillStream::default();
    let mut places = Vec::with_capacity(dbs.len());
    for db in dbs {
        let mut of_db = Places::default();
        let mut out = SpillingBuf::new(Some((&spill, 0, &mut stream)));
        for part in db.parts {
            let bytes = part.bytes();
            let entries = match part {
                Kept::Held(entries) => entries,
                Kept::Pinned(pinned) => {
                    of_db.pinned.push(pinned);
                    continue;
                }
            };
            let (tier, turn) = crate::tier::store()
                .zip(turn.0.as_ref())
                .expect("entries held without a turn");
            for (n, entry) in entries.into_iter().enumerate() {
                if n % RESOLVED_AT_ONCE == 0 {
                    still_wanted(wanted)?;
                }
                let disk = entry.disk().expect("a value on disk");
                let at = tier.resolve(turn, disk.extent)?;
                let (key_hash, db) = disk
                    .record_of
                    .unwrap_or_else(|| (tier.record_hash(entry.key()), db.identity));
                let expect = Expect {
                    key_hash,
                    db,
                    len: disk.len,
                };
                write_located(&mut out, &entry, at, expect)?;
                of_db.count += 1;
            }
            not_counted.release(bytes);
        }
        let (located, counted) = out.finish()?;
        of_db.located = located;
        not_counted.absorb(counted);
        places.push(of_db);
    }
    stream.captured(&spill);
    let capture = turn
        .0
        .zip(crate::tier::store())
        .map(|(turn, tier)| tier.resolved(turn));
    Ok(Resolved {
        capture,
        dbs: places,
        spill: stream,
    })
}

/// A key on disk, as the spill file has it.
struct Located {
    key: Vec<u8>,
    blessed: bool,
    expires: Option<u64>,
    at: Location,
    expect: Expect,
}

const BLESSED: u8 = 1;
const EXPIRES: u8 = 2;

fn write_located(
    out: &mut impl Write,
    entry: &store::EntryRef,
    at: Location,
    expect: Expect,
) -> io::Result<()> {
    write_key(out, entry.key())?;
    let expires = entry.expires();
    let mut flags = if entry.blessed() { BLESSED } else { 0 };
    if expires.is_some() {
        flags |= EXPIRES;
    }
    out.write_all(&[flags])?;
    if let Some(expires) = expires {
        out.write_all(&expires.to_le_bytes())?;
    }
    out.write_all(&at.segment.to_le_bytes())?;
    out.write_all(&at.offset.to_le_bytes())?;
    out.write_all(&expect.key_hash.to_le_bytes())?;
    out.write_all(&expect.db.to_le_bytes())?;
    out.write_all(&expect.len.to_le_bytes())
}

impl Located {
    fn read(from: &mut impl Read) -> io::Result<Located> {
        let key = match read_u32_le(from)? {
            EMPTY_KEY_LEN => Vec::new(),
            len => read_exactly(from, len as usize)?,
        };
        let mut flags = [0];
        from.read_exact(&mut flags)?;
        let [flags] = flags;
        let expires = match flags & EXPIRES {
            0 => None,
            _ => Some(read_u64_le(from)?),
        };
        let at = Location {
            segment: read_u64_le(from)?,
            offset: read_u32_le(from)?,
        };
        let key_hash = read_u64_le(from)?;
        let mut db = [0; 2];
        from.read_exact(&mut db)?;
        let expect = Expect {
            key_hash,
            db: u16::from_le_bytes(db),
            len: read_u32_le(from)?,
        };
        Ok(Located {
            key,
            blessed: flags & BLESSED != 0,
            expires,
            at,
            expect,
        })
    }
}

/// A key whose record is to be read, wherever that is known from.
trait ToRead {
    fn key(&self) -> &[u8];
    fn blessed(&self) -> bool;
    fn expires(&self) -> Option<u64>;
    /// Its record's length.
    fn bytes(&self) -> usize;
    /// Begin to read the record.
    fn begin(&self) -> Completion<Buf>;
}

impl ToRead for Captured {
    fn key(&self) -> &[u8] {
        self.entry().key()
    }

    fn blessed(&self) -> bool {
        self.entry().blessed()
    }

    fn expires(&self) -> Option<u64> {
        self.entry().expires()
    }

    fn bytes(&self) -> usize {
        self.on_disk_len()
    }

    fn begin(&self) -> Completion<Buf> {
        self.read()
    }
}

/// A key of a capture, and the capture.
struct OfCapture<'a>(Located, &'a tier_store::Resolved);

impl ToRead for OfCapture<'_> {
    fn key(&self) -> &[u8] {
        &self.0.key
    }

    fn blessed(&self) -> bool {
        self.0.blessed
    }

    fn expires(&self) -> Option<u64> {
        self.0.expires
    }

    fn bytes(&self) -> usize {
        self.0.expect.len as usize
    }

    fn begin(&self) -> Completion<Buf> {
        let tier = crate::tier::store().expect("a value on disk, and no store");
        let until = Instant::now() + promote::CAPTURE_TIMEOUT;
        tier.read_captured(self.1, self.0.at, self.0.expect, until)
    }
}

impl Resolved {
    /// Write the keys of the database at place `db` as entries of the image, as if
    /// their values were in memory. `timed` is told of each that has a time to
    /// live.
    pub(super) fn write(
        &mut self,
        db: usize,
        out: &mut impl Write,
        not_counted: &mut crate::memory_use::NotCounted,
        wanted: Option<&Wanted>,
        mut timed: impl FnMut(&[u8], u64),
    ) -> io::Result<()> {
        let Places {
            located,
            count,
            pinned,
        } = std::mem::take(&mut self.dbs[db]);
        if count > 0 {
            let capture = self.capture.as_ref().expect("places without a capture");
            let spills = std::slice::from_mut(&mut self.spill);
            let mut from = located.read_back(spills, not_counted);
            let keys = (0..count).map(|_| Ok(OfCapture(Located::read(&mut from)?, capture)));
            write_records(out, keys, wanted, &mut timed)?;
        }
        for part in pinned {
            let bytes = part.capacity() * size_of::<Captured>();
            write_records(out, part.into_iter().map(Ok), wanted, &mut timed)?;
            not_counted.release(bytes);
        }
        Ok(())
    }
}

/// How many records a snapshot reads from disk at once, and about how many bytes.
const RECORDS_AT_ONCE: usize = 32;
const RECORD_BYTES_AT_ONCE: usize = 8 << 20;

/// A record is read once, and what it cannot give fails the snapshot: one without
/// the key would say that it is not there.
fn write_records<K: ToRead>(
    out: &mut impl Write,
    mut left: impl Iterator<Item = io::Result<K>>,
    wanted: Option<&Wanted>,
    timed: &mut impl FnMut(&[u8], u64),
) -> io::Result<()> {
    let mut reading = VecDeque::new();
    let mut bytes = 0;
    // The records in memory meanwhile are the snapshot's, as the rest of it is:
    // not counted against `maxmemory`.
    let mut not_counted = crate::memory_use::NotCounted::default();
    loop {
        while reading.len() < RECORDS_AT_ONCE && bytes < RECORD_BYTES_AT_ONCE {
            let Some(next) = left.next().transpose()? else {
                break;
            };
            bytes += next.bytes();
            let record = next.begin();
            reading.push_back((next, record));
        }
        not_counted.set(bytes);
        let Some((one, record)) = reading.pop_front() else {
            return Ok(());
        };
        let unread = |e: io::Error| {
            io::Error::new(e.kind(), format!("a value on disk could not be read: {e}"))
        };
        still_wanted(wanted)?;
        let record = promote::wait_for_capture(record, || one.begin(), || still_wanted(wanted))
            .map_err(unread)?;
        if let Some(value) = as_saved(&record) {
            write_key(out, one.key())?;
            write_blessed(out, one.blessed())?;
            out.write_all(value)?;
        } else {
            let value = value_of_record(&record)
                .ok_or_else(|| unread(io::Error::new(io::ErrorKind::InvalidData, "no value")))?;
            // Linked to no other series: those stay in memory.
            let mut links = SeriesLinks::default();
            write_kdb_entry_noting(out, one.key(), value.view(), one.blessed(), &mut links)?;
        }
        if let Some(at) = one.expires() {
            timed(one.key(), at);
        }
        bytes -= one.bytes();
    }
}
