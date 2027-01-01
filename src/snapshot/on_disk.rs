//! The keys of an image whose values are on disk.
//!
//! An image is captured in three steps. [`Turn::take`] comes before writes are
//! held: from then on a record that is released stays where it is. With writes
//! held, the capture only holds the entries. With writes going on again,
//! [`resolve`] asks where each record is, writes the keys with those places to
//! a spill file, and lets go of the entries and of the turn: what stays in
//! memory does not grow with the keys. The records are then read by where they
//! are ([`Resolved::write`]).
//!
//! A checkpoint writes no value of theirs: its dump names the places
//! ([`Resolved::write_places`]), in records the tier keeps for it
//! ([`Resolved::publish`]), and a start takes them from there
//! ([`restore_places`]).

use super::*;
use crate::store::promote::{self, Captured};
use crate::store::{Kind, OnDisk};
use crate::tier::capture::{CaptureKind, Captures, Location, Restart as _, SnapshotId};
use crate::tier::store as tier_store;
use crate::tier::{Buf, Completion, Expect, ExtentId, SegmentStore as _};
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
        if let Some(turn) = tier.try_capture(kind)? {
            return Ok(Turn(Some(turn)));
        }
        if crate::write_gate::held_by_this_thread() {
            return Err(io::Error::other("another snapshot is being captured"));
        }
        crate::aof::failpoint("capture-waits");
        tier.capture(kind).map(|turn| Turn(Some(turn)))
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
    /// The database's identity at the capture.
    identity: u16,
    pinned: Vec<Vec<Captured>>,
}

/// Where the places go. Writes go on meanwhile: whoever lays them out waits for the file,
/// and does not gather in memory what that is behind with.
fn places_spill() -> Spill {
    Spill {
        waits: true,
        ..disk_spill()
    }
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
    let spill = places_spill();
    let mut stream = SpillStream::default();
    let mut places = Vec::with_capacity(dbs.len());
    for db in dbs {
        let mut of_db = Places {
            identity: db.identity,
            ..Places::default()
        };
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
                write_located(&mut out, &entry, at, disk)?;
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

/// A key on disk, as the spill file and the dump of a checkpoint have it.
struct Located {
    key: Vec<u8>,
    blessed: bool,
    expires: Option<u64>,
    at: Location,
    disk: OnDisk,
}

const BLESSED: u8 = 1;
const EXPIRES: u8 = 2;
/// The record was written for another key or database ([`OnDisk::record_of`]).
const RECORD_OF: u8 = 4;
const DUE: u8 = 8;

/// | bytes | what |
/// |---|---|
/// | 4 and the key | the key, as in an image ([`write_key`]) |
/// | 1 | which of the optional ones follow, and [`BLESSED`] |
/// | 1 | the kind of value ([`Kind`]) |
/// | 4 | the record's length |
/// | 4 | its id |
/// | 8, 4 | its segment and offset |
/// | 8 | [`EXPIRES`]: when its time to live ends (Unix milliseconds) |
/// | 8, 2 | [`RECORD_OF`]: the key hash and database it was written for |
/// | 8 | [`DUE`]: when the first of its fields or members is due |
/// | 4 | of a JSON document: about what it takes in memory |
fn write_located(
    out: &mut impl Write,
    entry: &store::EntryRef,
    at: Location,
    disk: OnDisk,
) -> io::Result<()> {
    write_key(out, entry.key())?;
    let expires = entry.expires();
    let has = |there: bool, flag: u8| if there { flag } else { 0 };
    let flags = has(entry.blessed(), BLESSED)
        | has(expires.is_some(), EXPIRES)
        | has(disk.record_of.is_some(), RECORD_OF)
        | has(disk.due.is_some(), DUE);
    out.write_all(&[flags, disk.kind as u8])?;
    out.write_all(&disk.len.to_le_bytes())?;
    out.write_all(&disk.extent.0.to_le_bytes())?;
    out.write_all(&at.segment.to_le_bytes())?;
    out.write_all(&at.offset.to_le_bytes())?;
    if let Some(expires) = expires {
        out.write_all(&expires.to_le_bytes())?;
    }
    if let Some((key_hash, db)) = disk.record_of {
        out.write_all(&key_hash.to_le_bytes())?;
        out.write_all(&db.to_le_bytes())?;
    }
    if let Some(due) = disk.due {
        out.write_all(&due.to_le_bytes())?;
    }
    if disk.kind == Kind::Json {
        out.write_all(&disk.in_memory.to_le_bytes())?;
    }
    Ok(())
}

fn read_u16_le(from: &mut impl Read) -> io::Result<u16> {
    let mut bytes = [0; 2];
    from.read_exact(&mut bytes)?;
    Ok(u16::from_le_bytes(bytes))
}

impl Located {
    fn read(from: &mut impl Read) -> io::Result<Located> {
        let key = match read_u32_le(from)? {
            EMPTY_KEY_LEN => Vec::new(),
            len => read_exactly(from, len as usize)?,
        };
        let mut head = [0; 2];
        from.read_exact(&mut head)?;
        let [flags, kind] = head;
        let kind = *Kind::ALL
            .get(kind as usize)
            .filter(|_| flags < DUE << 1)
            .ok_or_else(|| damaged("a key with a value of no known kind"))?;
        let len = read_u32_le(from)?;
        let extent = ExtentId(read_u32_le(from)?);
        let at = Location {
            segment: read_u64_le(from)?,
            offset: read_u32_le(from)?,
        };
        let has = |flag: u8| flags & flag != 0;
        let expires = has(EXPIRES).then(|| read_u64_le(from)).transpose()?;
        let record_of = has(RECORD_OF)
            .then(|| Ok::<_, io::Error>((read_u64_le(from)?, read_u16_le(from)?)))
            .transpose()?;
        let due = has(DUE).then(|| read_u64_le(from)).transpose()?;
        let in_memory = match kind {
            Kind::Json => read_u32_le(from)?,
            _ => 0,
        };
        Ok(Located {
            key,
            blessed: has(BLESSED),
            expires,
            at,
            disk: OnDisk {
                extent,
                kind,
                len,
                record_of,
                due,
                in_memory,
            },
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

/// A key of a capture, the capture, and the identity of the key's database.
struct OfCapture<'a>(Located, &'a tier_store::Resolved, u16);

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
        self.0.disk.len as usize
    }

    fn begin(&self) -> Completion<Buf> {
        let tier = crate::tier::store().expect("a value on disk, and no store");
        let until = Instant::now() + promote::CAPTURE_TIMEOUT;
        let named = self.0.disk.record_of;
        let (key_hash, db) = named.unwrap_or_else(|| (tier.record_hash(&self.0.key), self.2));
        let expect = Expect {
            key_hash,
            db,
            len: self.0.disk.len,
        };
        tier.read_captured(self.1, self.0.at, expect, until)
    }
}

impl Resolved {
    /// Have the tier keep the records of a checkpoint, if it can for longer than
    /// the process lives: the snapshot they are in. Waits for the disk.
    ///
    /// Without a key on disk too: the snapshots before it go once the dump of this
    /// one is in place.
    pub(super) fn publish(&mut self) -> io::Result<Option<SnapshotId>> {
        let Some(tier) = crate::tier::store().filter(|tier| tier.keeps_snapshots()) else {
            return Ok(None);
        };
        let publish = |capture| {
            tier.publish(capture).map_err(|e| {
                let why = format!("the storage tier could not keep the snapshot: {e}");
                io::Error::new(e.kind(), why)
            })
        };
        self.capture.take().map(publish).transpose()
    }

    /// Write the places of the keys on disk, whose records are in `snapshot`: what
    /// goes before the image in the dump of a checkpoint. Nothing if there are
    /// none, and any server reads the dump then. [`Self::write`] has none of them
    /// to write after this.
    pub(super) fn write_places(
        &mut self,
        snapshot: SnapshotId,
        out: &mut impl Write,
        not_counted: &mut crate::memory_use::NotCounted,
    ) -> io::Result<()> {
        if self.dbs.iter().all(|db| db.count == 0) {
            return Ok(());
        }
        out.write_all(PLACES_MAGIC)?;
        let mut out = PartWriter::new(out);
        out.write_all(&snapshot.tier)?;
        out.write_all(&snapshot.number.to_le_bytes())?;
        out.write_all(&(self.dbs.len() as u32).to_le_bytes())?;
        for db in &self.dbs {
            out.write_all(&db.identity.to_le_bytes())?;
            out.write_all(&(db.count as u64).to_le_bytes())?;
        }
        for db in &mut self.dbs {
            let located = std::mem::take(&mut db.located);
            db.count = 0;
            let spills = std::slice::from_mut(&mut self.spill);
            io::copy(&mut located.read_back(spills, not_counted), &mut out)?;
        }
        out.finish()
    }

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
            identity,
            pinned,
        } = std::mem::take(&mut self.dbs[db]);
        if count > 0 {
            let capture = self.capture.as_ref().expect("places without a capture");
            let spills = std::slice::from_mut(&mut self.spill);
            let mut from = located.read_back(spills, not_counted);
            let keys =
                (0..count).map(|_| Ok(OfCapture(Located::read(&mut from)?, capture, identity)));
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

/// What a dump that names places begins with. The image follows, as in any other
/// dump, after the parts that hold them ([`PartWriter`]). Releases before 1.4
/// refuse the dump for it.
pub(super) const PLACES_MAGIC: &[u8; 8] = b"KIVIDBT1";

/// The most bytes of one part.
const PART: usize = 1 << 20;

fn damaged(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the places of its values on disk are damaged: {what}"),
    )
}

/// Writes the places in parts, each with its length (4 bytes) and the XXH3-64 of
/// its bytes (8), seeded with its number: a part that is left out or changes places
/// with another does not pass either. One of no bytes is the last.
struct PartWriter<W> {
    out: W,
    part: Vec<u8>,
    number: u64,
}

impl<W: Write> PartWriter<W> {
    fn new(out: W) -> Self {
        PartWriter {
            out,
            part: Vec::with_capacity(PART),
            number: 0,
        }
    }

    fn end_part(&mut self) -> io::Result<()> {
        let hash = xxhash_rust::xxh3::xxh3_64_with_seed(&self.part, self.number);
        self.out
            .write_all(&(self.part.len() as u32).to_le_bytes())?;
        self.out.write_all(&hash.to_le_bytes())?;
        self.out.write_all(&self.part)?;
        self.part.clear();
        self.number += 1;
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        if !self.part.is_empty() {
            self.end_part()?;
        }
        self.end_part()
    }
}

impl<W: Write> Write for PartWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = data.len().min(PART - self.part.len());
        self.part.extend_from_slice(&data[..n]);
        if self.part.len() == PART {
            self.end_part()?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Reads what [`PartWriter`] wrote, up to its last part. No byte is given before
/// its part has passed.
struct PartReader<R> {
    from: R,
    part: Vec<u8>,
    at: usize,
    number: u64,
    ended: bool,
}

impl<R: Read> PartReader<R> {
    fn new(from: R) -> Self {
        PartReader {
            from,
            part: Vec::new(),
            at: 0,
            number: 0,
            ended: false,
        }
    }

    /// Go on to the next part: whether there is one.
    fn next_part(&mut self) -> io::Result<bool> {
        if self.ended {
            return Ok(false);
        }
        let cut_short = |e: io::Error| match e.kind() {
            io::ErrorKind::UnexpectedEof => damaged("the file is cut short"),
            _ => e,
        };
        let len = read_u32_le(&mut self.from).map_err(cut_short)? as usize;
        let hash = read_u64_le(&mut self.from).map_err(cut_short)?;
        if len > PART {
            return Err(damaged("a part of no possible length"));
        }
        self.part.resize(len, 0);
        self.at = 0;
        self.from.read_exact(&mut self.part).map_err(cut_short)?;
        if xxhash_rust::xxh3::xxh3_64_with_seed(&self.part, self.number) != hash {
            return Err(damaged(&format!("part {} fails its checksum", self.number)));
        }
        self.number += 1;
        self.ended = len == 0;
        Ok(!self.ended)
    }

    /// Everything has been read.
    fn finish(mut self) -> io::Result<()> {
        if self.at < self.part.len() || self.next_part()? {
            return Err(damaged("there are more than it says"));
        }
        Ok(())
    }
}

impl<R: Read> Read for PartReader<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.at == self.part.len() && !self.next_part()? {
            return Ok(0);
        }
        let n = into.len().min(self.part.len() - self.at);
        into[..n].copy_from_slice(&self.part[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Go past the places a dump begins with, if it does.
pub fn skip_places(from: &mut impl io::BufRead) -> io::Result<()> {
    if !from.fill_buf()?.starts_with(PLACES_MAGIC) {
        return Ok(());
    }
    from.consume(PLACES_MAGIC.len());
    let mut parts = PartReader::new(from);
    while parts.next_part()? {}
    Ok(())
}

/// Why an image that begins with [`PLACES_MAGIC`] is not read where every value has
/// to be in it. No other reading of it is tried for this.
pub(super) fn needs_its_tier() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "the snapshot names values that are on disk in the storage tier of the server that wrote \
         it, and loads only as that server's dump.kdb, beside that tier: BACKUP writes one with \
         every value",
    )
}

/// Begin a start: the storage tier is opened, if there is to be one, and the keys on
/// disk of the dump at `path` are put in `store`, by where their records are. How
/// many there are. The image after them is not read: the rest of the start is, and
/// then [`started`]. `None` for `path`: there is no dump, or one of another kind.
///
/// Without a dump, an error if the tier holds a snapshot with values, unless it can be
/// one whose dump was never in its place (`first`): the dump that names it is not where
/// it was, and the next save would remove its values.
///
/// Before any value of the dump, so that none of them can go to disk and be given
/// an id that is still to be bound. What it put in `store` stays there if it fails:
/// the start fails then.
pub fn restore_places(path: Option<&str>, store: &store::Store, first: bool) -> io::Result<usize> {
    let mut from = match path {
        Some(path) => Some(BufReader::with_capacity(PART, File::open(path)?)),
        None => None,
    };
    let named = match &mut from {
        Some(from) => io::BufRead::fill_buf(from)?.starts_with(PLACES_MAGIC),
        None => false,
    };
    let Some(mut from) = from.filter(|_| named) else {
        let dir = crate::tier::place();
        if let Some(tier) = crate::tier::start(None)? {
            let there = tier.stats();
            let values = there.disk_bytes > there.live_bytes;
            if path.is_none() && !first && there.snapshots > 0 && values {
                let dir = dir.unwrap_or_default();
                let dir = dir.display();
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "there is no dump.kdb in the data directory, and '{dir}' holds {} \
                         snapshot(s) with the values of one ({} bytes). Started without it, the \
                         server would remove them at its next save. Is the data directory the \
                         right one, and mounted? Put dump.kdb and the append-only files back and \
                         start again; or, to start without that dataset, move '{dir}' away first",
                        there.snapshots, there.disk_bytes
                    ),
                ));
            }
            promote::tier_opened();
            tier.bound();
        }
        return Ok(0);
    };
    io::BufRead::consume(&mut from, PLACES_MAGIC.len());
    let mut from = PartReader::new(from);
    let mut tier = [0; 16];
    from.read_exact(&mut tier)?;
    let number = read_u64_le(&mut from)?;
    let dbs = read_u32_le(&mut from)? as usize;
    let mut counts = Vec::with_capacity(hint(dbs));
    let mut identities = Vec::with_capacity(hint(dbs));
    for _ in 0..dbs {
        identities.push(read_u16_le(&mut from)?);
        counts.push(read_u64_le(&mut from)?);
    }
    let databases = server_databases().min(store.len());
    if let Some(past) = (databases..dbs).find(|db| counts[*db] > 0) {
        let refused = database_of_snapshot(past as u64, databases, "values on disk");
        let why = refused.err().unwrap_or_default();
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            PastDatabases(why),
        ));
    }
    let tier = crate::tier::start(Some(SnapshotId { tier, number }))
        .map_err(|e| {
            let why = format!("the storage tier does not open from snapshot {number}: {e}");
            io::Error::new(e.kind(), why)
        })?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "it names values that are on disk in a storage tier, and this server has none",
            )
        })?;
    promote::tier_opened();
    NAMED.store(true, std::sync::atomic::Ordering::Relaxed);
    if !promote::restore_identities(identities) {
        return Err(damaged("the databases' identities"));
    }
    let mut total = 0;
    for (db, count) in counts.into_iter().enumerate() {
        for _ in 0..count {
            let one = Located::read(&mut from)?;
            tier.bind(one.disk.extent, one.at, one.disk.len)
                .map_err(|e| {
                    let key = String::from_utf8_lossy(&one.key);
                    let why = format!("the value of key '{key}' is not where it names it: {e}");
                    io::Error::new(e.kind(), why)
                })?;
            let mut map = crate::write_lock!(crate::store::get_shard(&store[db], &one.key));
            if map
                .insert_on_disk(&one.key, one.disk, one.expires)
                .is_some()
            {
                return Err(damaged("a key twice"));
            }
            if one.blessed {
                map.set_blessed(&one.key, true);
            }
            total += 1;
        }
    }
    from.finish()?;
    tier.bound();
    Ok(total)
}

/// Whether the dump of this start named a snapshot.
static NAMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The start that [`restore_places`] began is over, with the log replayed. Whether the
/// tier has a snapshot that only the next checkpoint settles: one that is not the
/// dump's.
///
/// One alone that the dump does not name may be that of a dump with every value in it:
/// it has no records, and is left. With any, it holds files that are not the store's.
pub fn started() -> bool {
    let Some(tier) = crate::tier::store() else {
        return false;
    };
    tier.started();
    let now = tier.stats();
    match NAMED.load(std::sync::atomic::Ordering::Relaxed) {
        true => now.snapshots > 1,
        false => now.snapshots > 1 || (now.snapshots == 1 && now.disk_bytes > now.live_bytes),
    }
}

/// The dump that names `snapshot` is in place, and on disk.
pub fn installed(snapshot: SnapshotId) {
    if let Some(tier) = crate::tier::store() {
        tier.installed(snapshot);
    }
}

/// Tell `each` of the key and the series of every time series on disk in `store`. They
/// are read for it and stay where they are. An error if one cannot be.
pub fn series_on_disk(
    store: &store::Store,
    mut each: impl FnMut(&[u8], &TsInner),
) -> io::Result<()> {
    if crate::tier::store().is_none() {
        return Ok(());
    }
    let mut series = Vec::new();
    for (at, db) in store.iter().enumerate() {
        for shard in db.iter() {
            for entry in crate::read_lock!(shard).entries() {
                if let ValueRef::OnDisk(disk) = entry.value()
                    && disk.at().kind == Kind::TimeSeries
                {
                    series.push(Captured::new(&entry, at));
                }
            }
        }
    }
    promote::read_each(&series, |one, value| {
        if let KiviDBValue::TimeSeries(series) = value {
            each(one.entry().key(), &series.read());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that does not keep up holds up who lays the places out: no more than its
    /// queue is in memory.
    #[test]
    fn places_wait_for_their_file() {
        let stalled = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let spill = Spill {
            stalled: Some(stalled.clone()),
            ..places_spill()
        };
        let goes_on = crate::cpus::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            stalled.store(false, std::sync::atomic::Ordering::Release);
        });
        let mut stream = SpillStream::default();
        let mut out = SpillingBuf::new(Some((&spill, 0, &mut stream)));
        let some = vec![7; spill.part / 2];
        for _ in 0..6 * spill.queue {
            out.write_all(&some).unwrap();
        }
        let (part, _) = out.finish().unwrap();
        let held = part
            .pieces
            .iter()
            .filter(|piece| matches!(piece, Piece::Held(_)));
        assert_eq!(
            (held.count(), part.len()),
            (0, 6 * spill.queue * some.len())
        );
        goes_on.join().unwrap();
    }
}
