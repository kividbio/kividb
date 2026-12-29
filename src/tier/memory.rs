//! A [`SegmentStore`] that keeps its records in memory: what the engine's
//! tests run on. It is as strict as the interface allows, so that a caller
//! that breaks a rule of it panics here: a record released twice, or with
//! another length, or pinned or awaited after its release. Ids are used
//! again at once, the last one released first, so that an id kept too long
//! names another record.

use super::{Buf, Completion, Expect, ExtentId, Record, SegmentStore, TierStats};
use parking_lot::Mutex;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

struct Kept {
    key_hash: u64,
    db: u16,
    payload: Vec<u8>,
}

#[derive(Default)]
struct Table {
    slots: Vec<Option<Arc<Kept>>>,
    free: Vec<u32>,
    live_bytes: u64,
}

pub struct MemoryStore {
    seed: u64,
    /// The bytes of payloads it takes: past them, an append finds it full.
    most_bytes: u64,
    table: Mutex<Table>,
    /// How long a read takes, and how many there were: for tests of what waits
    /// for one.
    slow_ms: AtomicU64,
    reads: AtomicU64,
    /// How many of the reads to come fail.
    failing: AtomicU64,
    /// How many of the reads to come are refused.
    refusing: AtomicU64,
    /// The reads under way, and the most there were at once.
    under_way: Arc<AtomicU64>,
    most_under_way: AtomicU64,
}

/// Whether this read is one of the `next` to come, which are one fewer then.
fn one_of(next: &AtomicU64) -> bool {
    let mut left = next.load(Ordering::Relaxed);
    while left > 0 {
        match next.compare_exchange_weak(left, left - 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(now) => left = now,
        }
    }
    false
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
            seed,
            most_bytes,
            table: Mutex::default(),
            slow_ms: AtomicU64::new(0),
            reads: AtomicU64::new(0),
            failing: AtomicU64::new(0),
            refusing: AtomicU64::new(0),
            under_way: Arc::default(),
            most_under_way: AtomicU64::new(0),
        }
    }
}

impl MemoryStore {
    /// Have every read from now on take `ms`.
    pub fn read_in(&self, ms: u64) {
        self.slow_ms.store(ms, Ordering::Relaxed);
    }

    /// Have the next `n` reads fail.
    pub fn fail(&self, n: u64) {
        self.failing.store(n, Ordering::Relaxed);
    }

    /// Have the next `n` reads refused, as when too many wait.
    pub fn refuse(&self, n: u64) {
        self.refusing.store(n, Ordering::Relaxed);
    }

    /// The most reads that were under way at once.
    pub fn most_under_way(&self) -> u64 {
        self.most_under_way.load(Ordering::Relaxed)
    }

    /// Reads asked for since the start.
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }
}

impl SegmentStore for MemoryStore {
    type Pinned = Pinned;

    fn append(&self, record: Record<'_>) -> io::Result<ExtentId> {
        if u32::try_from(record.payload.len()).is_err() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut table = self.table.lock();
        let bytes = table.live_bytes + record.payload.len() as u64;
        if bytes > self.most_bytes {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let kept = Arc::new(Kept {
            key_hash: record.key_hash,
            db: record.db,
            payload: record.payload.to_vec(),
        });
        let id = match table.free.pop() {
            Some(id) => {
                table.slots[id as usize] = Some(kept);
                id
            }
            None => {
                let id =
                    u32::try_from(table.slots.len()).map_err(|_| io::ErrorKind::OutOfMemory)?;
                table.slots.push(Some(kept));
                id
            }
        };
        table.live_bytes = bytes;
        // On disk, as far as `maxmemory` goes.
        crate::memory_use::not_counted_add(record.payload.len());
        Ok(ExtentId(id))
    }

    fn durable(&self, extents: &[ExtentId]) -> Completion<()> {
        let table = self.table.lock();
        for extent in extents {
            let record = table.slots.get(extent.0 as usize).and_then(Option::as_ref);
            assert!(record.is_some(), "a sync awaited for a record released");
        }
        Completion::ready(Ok(()))
    }

    fn record_hash(&self, key: &[u8]) -> u64 {
        xxhash_rust::xxh3::xxh3_64_with_seed(key, self.seed)
    }

    fn pin(&self, extent: ExtentId, expect: Expect) -> Pinned {
        let table = self.table.lock();
        let record = table.slots.get(extent.0 as usize).cloned().flatten();
        Pinned {
            record: record.expect("an entry names a record that was released"),
            expect,
        }
    }

    fn read(&self, pinned: Pinned, _deadline: Instant) -> Completion<Buf> {
        let Pinned { record, expect } = pinned;
        let found = (record.key_hash, record.db, record.payload.len());
        let answer = if one_of(&self.refusing) {
            Err(io::ErrorKind::WouldBlock.into())
        } else if one_of(&self.failing) {
            Err(io::Error::other("the read was to fail"))
        } else if found == (expect.key_hash, expect.db, expect.len as usize) {
            Ok(Buf::new(record.payload.clone()))
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the record is not the one its entry names",
            ))
        };
        self.reads.fetch_add(1, Ordering::Relaxed);
        let ms = self.slow_ms.load(Ordering::Relaxed);
        if ms == 0 {
            return Completion::ready(answer);
        }
        let (completer, completion) = super::completion();
        let under_way = self.under_way.clone();
        let now = under_way.fetch_add(1, Ordering::Relaxed) + 1;
        self.most_under_way.fetch_max(now, Ordering::Relaxed);
        crate::cpus::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            under_way.fetch_sub(1, Ordering::Relaxed);
            completer.complete(answer);
        });
        completion
    }

    fn release(&self, extent: ExtentId, len: u32) {
        let mut table = self.table.lock();
        let record = table
            .slots
            .get_mut(extent.0 as usize)
            .and_then(Option::take);
        let record = record.expect("a record was released twice");
        assert_eq!(
            record.payload.len(),
            len as usize,
            "a record was released with another length"
        );
        table.live_bytes -= record.payload.len() as u64;
        crate::memory_use::counted_again(record.payload.len());
        table.free.push(extent.0);
    }

    fn stats(&self) -> TierStats {
        let table = self.table.lock();
        TierStats {
            records: (table.slots.len() - table.free.len()) as u64,
            live_bytes: table.live_bytes,
            table_bytes: (table.slots.capacity() * size_of::<Option<Arc<Kept>>>()) as u64,
            ..TierStats::default()
        }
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
}
