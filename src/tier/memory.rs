//! A [`SegmentStore`] that keeps its records in memory: what the engine's
//! tests run on. It is as strict as the interface allows, so that a caller
//! that breaks a rule of it panics here: a record released twice, or with
//! another length, or pinned or awaited after its release. Ids are used
//! again at once, the last one released first, so that an id kept too long
//! names another record.
//!
//! With a directory ([`MemoryStore::at`]) it writes what it publishes there, a
//! file for each snapshot, and a start of another process finds it.

use super::capture::{CaptureKind, Captures, Location, Published, Restart, SnapshotId};
use super::{Buf, Completion, Expect, ExtentId, Record, SegmentStore, TierStats};
use parking_lot::{Condvar, Mutex};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

struct Kept {
    id: ExtentId,
    key_hash: u64,
    db: u16,
    payload: Vec<u8>,
    at: Location,
}

#[derive(Default)]
struct Table {
    slots: Vec<Option<Arc<Kept>>>,
    free: Vec<u32>,
    live_bytes: u64,
    /// Records appended since the first start: where the next one is.
    appended: u64,
    /// While a capture has the turn, the ids released meanwhile, whose records
    /// stay.
    released: Option<HashSet<u32>>,
    published: BTreeMap<u64, Held>,
    /// The bytes of the payloads in those, and in `to_go`.
    published_bytes: u64,
    last_published: u64,
    /// Those of `published` whose file cannot be read.
    damaged: BTreeSet<u64>,
    /// Those that are to go, and whose files could not be removed, with their bytes.
    to_go: Vec<(Published, u64)>,
    /// Of a start: ids are being bound.
    binding: Option<Held>,
    /// A start or the load of a full sync, which may go past the bound.
    loading: bool,
}

impl Table {
    /// Those published.
    fn all(&self) -> Vec<Published> {
        let of = |(&number, held): (&u64, &Held)| Published {
            number,
            values: !held.is_empty() || self.damaged.contains(&number),
        };
        self.published.iter().map(of).collect()
    }

    /// Released while a capture has the turn: its record is there still.
    fn is_released(&self, extent: ExtentId) -> bool {
        let released = self.released.as_ref();
        released.is_some_and(|ids| ids.contains(&extent.0))
    }
}

/// The records a capture or a snapshot holds.
type Held = HashMap<Location, Arc<Kept>>;

fn bytes_of(held: &Held) -> u64 {
    held.values()
        .map(|record| record.payload.len() as u64)
        .sum()
}

#[derive(Default)]
struct Shared {
    table: Mutex<Table>,
    /// The turn has been let go of.
    turn: Condvar,
}

pub struct MemoryStore {
    tier: [u8; 16],
    seed: u64,
    /// The bytes of payloads it takes: past them, an append finds it full.
    most_bytes: u64,
    dir: Option<PathBuf>,
    shared: Arc<Shared>,
}

/// A record held: it can be read after its release.
#[derive(Clone)]
pub struct Pinned {
    record: Arc<Kept>,
    expect: Expect,
}

impl MemoryStore {
    pub fn new(seed: u64, most_bytes: u64) -> Self {
        MemoryStore {
            tier: rand::random(),
            seed,
            most_bytes,
            dir: None,
            shared: Arc::default(),
        }
    }

    /// What a process left in `dir`, a new one if there is nothing: for
    /// [`Restart::recover`].
    pub fn at(dir: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let mut numbers = BTreeSet::new();
        for file in std::fs::read_dir(dir)? {
            let name = file?.file_name();
            let number = name
                .to_str()
                .and_then(|name| name.strip_prefix("snapshot-"));
            numbers.extend(number.and_then(|number| number.parse::<u64>().ok()));
        }
        let mut store = MemoryStore::new(rand::random(), u64::MAX);
        match std::fs::read(dir.join("tier")) {
            Ok(id) if id.len() == 24 => {
                store.tier.copy_from_slice(&id[..16]);
                store.seed = u64::from_le_bytes(id[16..].try_into().expect("8 bytes"));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound && numbers.is_empty() => {
                let mut id = store.tier.to_vec();
                id.extend_from_slice(&store.seed.to_le_bytes());
                write_whole(dir, "tier", &id)?;
            }
            Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
            Err(e) => return Err(e),
        }
        let mut table = Table::default();
        for number in numbers {
            let (held, appended) = read_snapshot(dir, store.tier, number).unwrap_or_else(|_| {
                table.damaged.insert(number);
                Default::default()
            });
            table.published_bytes += bytes_of(&held);
            table.published.insert(number, held);
            table.last_published = number;
            table.appended = table.appended.max(appended);
        }
        store.shared = Arc::new(Shared {
            table: Mutex::new(table),
            turn: Condvar::new(),
        });
        store.dir = Some(dir.to_path_buf());
        Ok(store)
    }

    /// Whether a start of another process finds what it publishes.
    pub fn keeps_snapshots(&self) -> bool {
        self.dir.is_some()
    }
}

/// Write a file that is there whole or not at all, and on disk once this returns.
fn write_whole(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&tmp, dir.join(name))?;
    if crate::aof::injected_failure_for_now("tier-does-not-sync") {
        return Err(io::Error::other(
            "the tier's directory was not to be synced",
        ));
    }
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

/// A snapshot's file: the tier's id, its number, how many records were appended by
/// then, its records, and the XXH3-64 of all that.
fn write_snapshot(
    dir: &Path,
    tier: [u8; 16],
    number: u64,
    held: &Held,
    appended: u64,
) -> io::Result<()> {
    let mut out = tier.to_vec();
    for n in [number, appended, held.len() as u64] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    for (at, record) in held {
        out.extend_from_slice(&record.id.0.to_le_bytes());
        out.extend_from_slice(&at.segment.to_le_bytes());
        out.extend_from_slice(&at.offset.to_le_bytes());
        out.extend_from_slice(&record.key_hash.to_le_bytes());
        out.extend_from_slice(&record.db.to_le_bytes());
        out.extend_from_slice(&(record.payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&record.payload);
    }
    let hash = xxhash_rust::xxh3::xxh3_64(&out);
    out.extend_from_slice(&hash.to_le_bytes());
    write_whole(dir, &format!("snapshot-{number}"), &out)
}

fn read_snapshot(dir: &Path, tier: [u8; 16], number: u64) -> io::Result<(Held, u64)> {
    fn take<const N: usize>(from: &mut &[u8]) -> io::Result<[u8; N]> {
        let mut bytes = [0; N];
        from.read_exact(&mut bytes)?;
        Ok(bytes)
    }
    let all = std::fs::read(dir.join(format!("snapshot-{number}")))?;
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let (mut from, hash) = all.split_last_chunk::<8>().ok_or_else(invalid)?;
    let from = &mut from;
    if xxhash_rust::xxh3::xxh3_64(from) != u64::from_le_bytes(*hash)
        || take::<16>(from)? != tier
        || u64::from_le_bytes(take(from)?) != number
    {
        return Err(invalid());
    }
    let appended = u64::from_le_bytes(take(from)?);
    let mut held = Held::new();
    for _ in 0..u64::from_le_bytes(take(from)?) {
        let id = ExtentId(u32::from_le_bytes(take(from)?));
        let at = Location {
            segment: u64::from_le_bytes(take(from)?),
            offset: u32::from_le_bytes(take(from)?),
        };
        let key_hash = u64::from_le_bytes(take(from)?);
        let db = u16::from_le_bytes(take(from)?);
        let len = u32::from_le_bytes(take(from)?) as usize;
        let payload = from.split_off(..len).ok_or_else(invalid)?.to_vec();
        let kept = Kept {
            id,
            key_hash,
            db,
            payload,
            at,
        };
        held.insert(at, Arc::new(kept));
    }
    Ok((held, appended))
}

impl SegmentStore for MemoryStore {
    type Pinned = Pinned;

    fn append(&self, record: Record<'_>) -> io::Result<ExtentId> {
        if u32::try_from(record.payload.len()).is_err() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut table = self.shared.table.lock();
        assert!(table.binding.is_none(), "an append before bound()");
        let bytes = table.live_bytes + record.payload.len() as u64;
        if bytes > self.most_bytes && !table.loading {
            return Err(io::ErrorKind::StorageFull.into());
        }
        // A few to a segment.
        let at = Location {
            segment: table.appended / 4,
            offset: (table.appended % 4) as u32,
        };
        table.appended += 1;
        let id = match table.free.pop() {
            Some(id) => id,
            None => {
                let id =
                    u32::try_from(table.slots.len()).map_err(|_| io::ErrorKind::OutOfMemory)?;
                table.slots.push(None);
                id
            }
        };
        table.slots[id as usize] = Some(Arc::new(Kept {
            id: ExtentId(id),
            at,
            key_hash: record.key_hash,
            db: record.db,
            payload: record.payload.to_vec(),
        }));
        table.live_bytes = bytes;
        // On disk, as far as `maxmemory` goes.
        crate::memory_use::not_counted_add(record.payload.len());
        Ok(ExtentId(id))
    }

    fn durable(&self, extents: &[ExtentId]) -> Completion<()> {
        let table = self.shared.table.lock();
        for extent in extents {
            let record = table.slots.get(extent.0 as usize).and_then(Option::as_ref);
            let there = record.is_some() && !table.is_released(*extent);
            assert!(there, "a sync awaited for a record released");
        }
        Completion::ready(Ok(()))
    }

    fn record_hash(&self, key: &[u8]) -> u64 {
        xxhash_rust::xxh3::xxh3_64_with_seed(key, self.seed)
    }

    fn pin(&self, extent: ExtentId, expect: Expect) -> Pinned {
        let table = self.shared.table.lock();
        assert!(
            !table.is_released(extent),
            "an entry names a record that was released"
        );
        let record = table.slots.get(extent.0 as usize).cloned().flatten();
        Pinned {
            record: record.expect("an entry names a record that was released"),
            expect,
        }
    }

    fn read(&self, pinned: Pinned, _deadline: Instant) -> Completion<Buf> {
        Completion::ready(as_expected(&pinned.record, pinned.expect))
    }

    fn release(&self, extent: ExtentId, len: u32) {
        let mut table = self.shared.table.lock();
        let table = &mut *table;
        let slot = table.slots.get_mut(extent.0 as usize);
        let record = match &mut table.released {
            // The capture may be yet to resolve it.
            Some(released) => match released.insert(extent.0) {
                true => slot.and_then(|slot| slot.clone()),
                false => None,
            },
            None => slot.and_then(Option::take),
        };
        let record = record.expect("a record was released twice");
        assert_eq!(
            record.payload.len(),
            len as usize,
            "a record was released with another length"
        );
        table.live_bytes -= record.payload.len() as u64;
        crate::memory_use::counted_again(record.payload.len());
        if table.released.is_none() {
            table.free.push(extent.0);
        }
    }

    fn stats(&self) -> TierStats {
        let table = self.shared.table.lock();
        TierStats {
            records: (table.slots.len()
                - table.free.len()
                - table.released.as_ref().map_or(0, HashSet::len)) as u64,
            live_bytes: table.live_bytes,
            // A snapshot's are counted beside the store's own, as if each had its files.
            disk_bytes: table.live_bytes + table.published_bytes,
            table_bytes: (table.slots.capacity() * size_of::<Option<Arc<Kept>>>()) as u64,
            snapshots: (table.published.len() + table.to_go.len()) as u64,
            snapshot_bytes: {
                let held = table.published.values().flatten();
                let each: HashMap<_, _> = held
                    .map(|(at, record)| (at, record.payload.len() as u64))
                    .collect();
                each.values().sum()
            },
            ..TierStats::default()
        }
    }
}

fn as_expected(record: &Kept, expect: Expect) -> io::Result<Buf> {
    let found = (record.key_hash, record.db, record.payload.len());
    if found == (expect.key_hash, expect.db, expect.len as usize) {
        Ok(Buf::new(record.payload.clone()))
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the record is not the one its entry names",
        ))
    }
}

/// The turn of a capture. Dropped, it is another's, and what was released
/// meanwhile is free.
struct Turn(Arc<Shared>);

impl Drop for Turn {
    fn drop(&mut self) {
        let mut table = self.0.table.lock();
        for id in table.released.take().into_iter().flatten() {
            table.slots[id as usize] = None;
            table.free.push(id);
        }
        drop(table);
        self.0.turn.notify_one();
    }
}

pub struct Resolving {
    kind: CaptureKind,
    turn: Turn,
    held: Mutex<Held>,
}

pub struct Resolved {
    kind: CaptureKind,
    held: Held,
}

impl MemoryStore {
    fn take_turn(&self, table: &mut Table, kind: CaptureKind) -> Resolving {
        table.released = Some(HashSet::new());
        Resolving {
            kind,
            turn: Turn(Arc::clone(&self.shared)),
            held: Mutex::default(),
        }
    }
}

impl Captures for MemoryStore {
    type Resolving = Resolving;
    type Resolved = Resolved;

    fn capture(&self, kind: CaptureKind) -> io::Result<Resolving> {
        let mut table = self.shared.table.lock();
        while table.released.is_some() {
            self.shared.turn.wait(&mut table);
        }
        Ok(self.take_turn(&mut table, kind))
    }

    fn try_capture(&self, kind: CaptureKind) -> io::Result<Option<Resolving>> {
        let mut table = self.shared.table.lock();
        Ok(match table.released {
            Some(_) => None,
            None => Some(self.take_turn(&mut table, kind)),
        })
    }

    fn resolve(&self, capture: &Resolving, extent: ExtentId) -> io::Result<Location> {
        let table = self.shared.table.lock();
        let record = table.slots.get(extent.0 as usize).cloned().flatten();
        let record = record.expect("a capture resolves an id that names no record");
        drop(table);
        let at = record.at;
        capture.held.lock().insert(at, record);
        Ok(at)
    }

    fn resolved(&self, capture: Resolving) -> Resolved {
        let Resolving { kind, turn, held } = capture;
        drop(turn);
        Resolved {
            kind,
            held: held.into_inner(),
        }
    }

    fn read_captured(
        &self,
        capture: &Resolved,
        at: Location,
        expect: Expect,
        _deadline: Instant,
    ) -> Completion<Buf> {
        let record = capture
            .held
            .get(&at)
            .expect("a location of another capture");
        Completion::ready(as_expected(record, expect))
    }

    fn publish(&self, capture: Resolved) -> io::Result<SnapshotId> {
        if capture.kind != CaptureKind::Checkpoint {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (number, appended) = {
            let mut table = self.shared.table.lock();
            table.last_published += 1;
            (table.last_published, table.appended)
        };
        let written = match &self.dir {
            Some(dir) => {
                let written = write_snapshot(dir, self.tier, number, &capture.held, appended);
                // With an error it may be there all the same.
                if !dir.join(format!("snapshot-{number}")).exists() {
                    written?;
                    return Err(io::ErrorKind::NotFound.into());
                }
                written
            }
            None => Ok(()),
        };
        let bytes = bytes_of(&capture.held);
        let mut table = self.shared.table.lock();
        table.published_bytes += bytes;
        table.published.insert(number, capture.held);
        drop(table);
        written?;
        Ok(SnapshotId {
            tier: self.tier,
            number,
        })
    }

    fn installed(&self, snapshot: SnapshotId) {
        let mut table = self.shared.table.lock();
        let SnapshotId { tier, number } = snapshot;
        let there = tier == self.tier && table.published.contains_key(&number);
        assert!(there, "no such snapshot");
        let mut to_go = std::mem::take(&mut table.to_go);
        let all = table.all().into_iter();
        let all = all.map(|one| (one, table.published.get(&one.number).map_or(0, bytes_of)));
        to_go.extend(all.filter(|(one, _)| one.number < number));
        // Let go of with the table free.
        let kept = table.published.split_off(&number);
        let gone = std::mem::replace(&mut table.published, kept);
        table.published_bytes -= to_go.iter().map(|(_, bytes)| bytes).sum::<u64>();
        table.damaged = table.damaged.split_off(&number);
        drop(table);
        drop(gone);
        if let Some(dir) = &self.dir {
            // Tried again with the next one, or by the next start's.
            to_go.retain(|(one, _)| {
                let file = dir.join(format!("snapshot-{}", one.number));
                crate::aof::injected_failure_for_now("tier-keeps-snapshots")
                    || std::fs::remove_file(file)
                        .is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
            });
            let mut table = self.shared.table.lock();
            table.published_bytes += to_go.iter().map(|(_, bytes)| bytes).sum::<u64>();
            table.to_go = to_go;
        }
    }

    fn tier_id(&self) -> [u8; 16] {
        self.tier
    }

    fn published(&self) -> Vec<Published> {
        let table = self.shared.table.lock();
        // Those have lower numbers.
        let mut all: Vec<Published> = table.to_go.iter().map(|(one, _)| *one).collect();
        all.extend(table.all());
        all
    }
}

impl Restart for MemoryStore {
    /// The store as the process left it: what it did not publish is lost.
    type Place = MemoryStore;

    fn recover(place: MemoryStore, snapshot: Option<SnapshotId>) -> io::Result<Self> {
        let (published, damaged, last_published, appended) = {
            let mut table = place.shared.table.lock();
            crate::memory_use::counted_again(table.live_bytes as usize);
            table.live_bytes = 0;
            let published = std::mem::take(&mut table.published);
            let damaged = std::mem::take(&mut table.damaged);
            (published, damaged, table.last_published, table.appended)
        };
        let binding = match snapshot {
            Some(SnapshotId { tier, number }) => {
                if tier == place.tier && damaged.contains(&number) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let held = published.get(&number).filter(|_| tier == place.tier);
                held.ok_or(io::ErrorKind::NotFound)?.clone()
            }
            None => Held::new(),
        };
        let table = Table {
            published_bytes: published.values().map(bytes_of).sum(),
            binding: Some(binding),
            loading: true,
            published,
            damaged,
            last_published,
            appended,
            ..Table::default()
        };
        Ok(MemoryStore {
            shared: Arc::new(Shared {
                table: Mutex::new(table),
                turn: Condvar::new(),
            }),
            ..place
        })
    }

    fn bind(&self, extent: ExtentId, at: Location, len: u32) -> io::Result<()> {
        let mut table = self.shared.table.lock();
        let table = &mut *table;
        let binding = table.binding.as_mut().expect("bind() after bound()");
        let of_len = |record: &Arc<Kept>| record.payload.len() == len as usize;
        let found = binding.get(&at).filter(|record| of_len(record));
        // The id is the record's own, before anything is made as large as it says; and
        // each record is taken once.
        if found.is_none_or(|record| record.id != extent) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let id = extent.0 as usize;
        if table.slots.len() <= id {
            table.slots.resize(id + 1, None);
        }
        if table.slots[id].is_some() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        table.slots[id] = binding.remove(&at);
        table.live_bytes += len as u64;
        crate::memory_use::not_counted_add(len as usize);
        Ok(())
    }

    fn bound(&self) {
        let mut table = self.shared.table.lock();
        assert!(table.binding.take().is_some(), "bound() twice");
        let free = (0..table.slots.len() as u32).filter(|id| table.slots[*id as usize].is_none());
        table.free = free.collect();
    }

    fn loading(&self) {
        self.shared.table.lock().loading = true;
    }

    fn started(&self) {
        self.shared.table.lock().loading = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn append(store: &MemoryStore, key: &[u8], payload: &[u8]) -> (ExtentId, Expect) {
        let key_hash = store.record_hash(key);
        let id = store
            .append(Record {
                key_hash,
                db: 0,
                kind: 1,
                payload,
            })
            .unwrap();
        (
            id,
            Expect {
                key_hash,
                db: 0,
                len: payload.len() as u32,
            },
        )
    }

    fn read(store: &MemoryStore, id: ExtentId, expect: Expect) -> io::Result<Vec<u8>> {
        store
            .read_now(store.pin(id, expect), Instant::now())
            .map(|buf| buf.to_vec())
    }

    #[test]
    fn a_record_reads_back_until_it_is_released() {
        let store = MemoryStore::new(1, 1 << 20);
        let (a, a_is) = append(&store, b"a", b"first");
        let (b, b_is) = append(&store, b"b", b"");
        assert_ne!(a, b);
        assert_eq!(read(&store, a, a_is).unwrap(), b"first");
        assert_eq!(read(&store, b, b_is).unwrap(), b"");
        assert_eq!((store.stats().records, store.stats().live_bytes), (2, 5));
        store.release(a, a_is.len);
        assert_eq!((store.stats().records, store.stats().live_bytes), (1, 0));
        assert_eq!(read(&store, b, b_is).unwrap(), b"");
    }

    #[test]
    fn a_pinned_record_outlives_its_release_and_its_id() {
        let store = MemoryStore::new(1, 1 << 20);
        let (id, is) = append(&store, b"a", b"first");
        let pinned = store.pin(id, is);
        store.release(id, is.len);
        let (again, _) = append(&store, b"b", b"second");
        assert_eq!(again, id, "the id is used again at once");
        assert_eq!(&*store.read_now(pinned, Instant::now()).unwrap(), b"first");
    }

    #[test]
    fn a_record_of_another_key_database_or_length_is_an_error() {
        let store = MemoryStore::new(1, 1 << 20);
        let (id, is) = append(&store, b"a", b"value");
        for other in [
            Expect {
                key_hash: store.record_hash(b"b"),
                ..is
            },
            Expect { db: 1, ..is },
            Expect { len: 4, ..is },
        ] {
            assert_eq!(
                read(&store, id, other).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        assert_eq!(read(&store, id, is).unwrap(), b"value");
    }

    #[test]
    fn a_full_store_keeps_nothing_of_what_it_refuses() {
        let store = MemoryStore::new(1, 8);
        let (id, is) = append(&store, b"a", b"12345");
        let refused = store.append(Record {
            key_hash: 0,
            db: 0,
            kind: 1,
            payload: b"6789",
        });
        assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!((store.stats().records, store.stats().live_bytes), (1, 5));
        assert_eq!(read(&store, id, is).unwrap(), b"12345");
        store.release(id, is.len);
        append(&store, b"b", b"6789");
    }

    #[test]
    #[should_panic(expected = "for a record released")]
    fn a_sync_awaited_for_a_released_record_panics() {
        let store = MemoryStore::new(1, 1 << 20);
        let (a, _) = append(&store, b"a", b"value");
        let (b, is) = append(&store, b"b", b"value");
        store.durable(&[a, b]).wait().unwrap();
        store.release(b, is.len);
        drop(store.durable(&[a, b]));
    }

    #[test]
    #[should_panic(expected = "released twice")]
    fn a_second_release_panics() {
        let store = MemoryStore::new(1, 1 << 20);
        let (id, is) = append(&store, b"a", b"value");
        store.release(id, is.len);
        store.release(id, is.len);
    }

    /// A snapshot counts until its file has gone.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_that_could_not_be_removed_counts() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let store = MemoryStore::recover(MemoryStore::at(dir.path()).unwrap(), None).unwrap();
        store.bound();
        let publish = |ids: &[ExtentId]| {
            let capture = store.capture(CaptureKind::Checkpoint).unwrap();
            for id in ids {
                store.resolve(&capture, *id).unwrap();
            }
            store.publish(store.resolved(capture)).unwrap()
        };
        let may_change = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(dir.path(), mode).unwrap();
        };
        let counts = || (store.stats().snapshots, store.stats().disk_bytes);
        let (a, _) = append(&store, b"a", b"value");
        publish(&[a]);
        let empty = publish(&[]);
        assert_eq!(counts(), (2, 10));
        may_change(0o500);
        store.installed(empty);
        may_change(0o700);
        assert_eq!(counts(), (2, 10));
        store.installed(publish(&[]));
        assert_eq!(counts(), (1, 5));
    }
}
