//! What the engine may expect of any [`SegmentStore`], asked of each.

use super::memory::MemoryStore;
use super::{Expect, ExtentId, Record, SegmentStore};
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Makes each a test of the store in memory and of the one on disk. Both take
/// 2 KiB of payloads, and not much more.
macro_rules! both {
    ($($name:ident)*) => {
        mod memory {
            $(#[test]
            fn $name() {
                super::$name(&super::MemoryStore::new(1, 4000));
            })*
        }

        #[cfg(unix)]
        mod disk {
            use crate::tier::disk::{DiskStore, Options};
            use crate::tier::identity::TierDir;
            use crate::tier::reads::ReadLimits;

            $(#[test]
            fn $name() {
                let path = tempfile::tempdir().unwrap();
                let dir = TierDir::create(path.path()).unwrap();
                let options = Options {
                    segment_len: 1024,
                    batch_len: 256,
                    align: 64,
                    most_disk_bytes: 4096,
                    reads: ReadLimits {
                        threads: 8,
                        admitted: 8,
                        bytes: 2048,
                        waiting: 100,
                    },
                };
                super::$name(&DiskStore::new(dir, options, |_| true).unwrap());
            })*
        }
    };
}

both! {
    a_record_is_kept_until_its_release
    what_was_pinned_is_read_whatever_becomes_of_its_id
    another_record_than_expected_is_an_error
    what_is_refused_leaves_nothing
    a_request_is_answered_for_the_records_it_names
    reads_begun_together_are_each_answered
    a_read_that_nobody_waits_for_ends
    threads_demote_and_read
}

fn append(store: &impl SegmentStore, key: u8, payload: &[u8]) -> io::Result<(ExtentId, Expect)> {
    let expect = Expect {
        key_hash: store.record_hash(&[key]),
        db: 3,
        len: payload.len() as u32,
    };
    let id = store.append(Record {
        key_hash: expect.key_hash,
        db: expect.db,
        kind: 1,
        payload,
    })?;
    Ok((id, expect))
}

fn read(store: &impl SegmentStore, id: ExtentId, expect: Expect) -> io::Result<Vec<u8>> {
    let read = store.read_now(store.pin(id, expect), Instant::now());
    read.map(|payload| payload.to_vec())
}

fn held(store: &impl SegmentStore) -> (u64, u64) {
    let stats = store.stats();
    (stats.records, stats.live_bytes)
}

fn a_record_is_kept_until_its_release(store: &impl SegmentStore) {
    let mut payload = vec![7; 300];
    let (a, a_is) = append(store, 1, &payload).unwrap();
    payload.fill(8);
    let (b, b_is) = append(store, 2, &payload).unwrap();
    let (c, c_is) = append(store, 3, b"").unwrap();
    assert!(a != b && b != c && c != a);
    assert_eq!(held(store), (3, 600));
    store.release(b, b_is.len);
    assert_eq!(held(store), (2, 300));
    assert_eq!(read(store, a, a_is).unwrap(), [7; 300]);
    assert_eq!(read(store, c, c_is).unwrap(), b"");
    store.release(a, a_is.len);
    store.release(c, c_is.len);
    assert_eq!(held(store), (0, 0));
}

fn what_was_pinned_is_read_whatever_becomes_of_its_id(store: &impl SegmentStore) {
    let (id, is) = append(store, 1, &[1; 900]).unwrap();
    let pins = [store.pin(id, is), store.pin(id, is)];
    store.release(id, is.len);
    let (again, _) = append(store, 2, &[2; 900]).unwrap();
    assert_eq!(again, id, "else this shows less than it should");
    for pin in pins {
        assert_eq!(*store.read_now(pin, Instant::now()).unwrap(), [1; 900]);
    }
}

fn another_record_than_expected_is_an_error(store: &impl SegmentStore) {
    assert_eq!(store.record_hash(b"key"), store.record_hash(b"key"));
    let (id, is) = append(store, 1, b"value").unwrap();
    let key_hash = store.record_hash(&[2]);
    assert_ne!(key_hash, is.key_hash);
    for other in [
        Expect { key_hash, ..is },
        Expect { db: 0, ..is },
        Expect { len: 4, ..is },
        Expect { len: 6, ..is },
    ] {
        let error = read(store, id, other).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{other:?}");
    }
    assert_eq!(read(store, id, is).unwrap(), b"value");
}

fn what_is_refused_leaves_nothing(store: &impl SegmentStore) {
    for round in 1..4 {
        let mut kept = Vec::new();
        let error = loop {
            match append(store, round, &[round; 600]) {
                Ok(record) => kept.push(record),
                Err(e) => break e,
            }
        };
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert!(kept.len() > 2);
        let records = kept.len() as u64;
        assert_eq!(held(store), (records, 600 * records));
        for (id, is) in kept {
            assert_eq!(read(store, id, is).unwrap(), [round; 600]);
            store.release(id, is.len);
        }
    }
    assert_eq!(held(store), (0, 0));
}

fn a_request_is_answered_for_the_records_it_names(store: &impl SegmentStore) {
    store.durable(&[]).wait().unwrap();
    let records = [1, 2, 3].map(|key| append(store, key, &[key; 600]).unwrap());
    let ids = records.map(|(id, _)| id);
    // Nothing is appended after it, and nothing else asks.
    store.durable(&ids[..1]).wait().unwrap();
    store.durable(&[ids[1], ids[0], ids[1]]).wait().unwrap();
    store.release(ids[1], 600);
    store.durable(&[ids[2], ids[0]]).wait().unwrap();
    store.durable(&ids[..1]).wait().unwrap();
    assert_eq!(read(store, ids[2], records[2].1).unwrap(), [3; 600]);
    store.release(ids[0], 600);
    store.release(ids[2], 600);
}

/// As many as a snapshot and a sweep have on the way, each with the time it
/// gives them.
fn reads_begun_together_are_each_answered(store: &impl SegmentStore) {
    let records = [1, 2, 3].map(|key| (key, append(store, key, &[key; 600]).unwrap()));
    let mut reads = Vec::new();
    for n in 0..96 {
        let (key, (id, is)) = records[n % 3];
        let seconds = if n < 32 { 60 } else { 5 };
        let deadline = Instant::now() + Duration::from_secs(seconds);
        reads.push((key, store.read(store.pin(id, is), deadline)));
    }
    for (_, (id, is)) in records {
        store.release(id, is.len);
    }
    for (key, read) in reads.into_iter().rev() {
        assert_eq!(*read.wait().unwrap(), [key; 600]);
    }
    let stats = store.stats();
    assert_eq!((held(store), stats.reads_in_flight), ((0, 0), 0));
    assert_eq!(stats.reads_refused, 0);
}

fn a_read_that_nobody_waits_for_ends(store: &impl SegmentStore) {
    let (id, is) = append(store, 1, &[1; 900]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    for _ in 0..50 {
        drop(store.read(store.pin(id, is), deadline));
    }
    let last = store.read(store.pin(id, is), deadline);
    store.release(id, is.len);
    assert_eq!(*last.wait().unwrap(), [1; 900]);
    while store.stats().reads_in_flight > 0 {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

/// As the engine does it: append, durable, a while as an entry, release.
fn threads_demote_and_read(store: &impl SegmentStore) {
    let appended = &AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for thread in 0..6 {
            scope.spawn(move || {
                for step in 0..60 {
                    let payload = [thread * 40 + step % 40; 90];
                    let mut records = Vec::new();
                    for _ in 0..2 {
                        match append(store, thread, &payload) {
                            Ok(record) => records.push(record),
                            // Full at times, which is no error of the records there are.
                            Err(e) => assert_eq!(e.kind(), io::ErrorKind::StorageFull),
                        }
                    }
                    appended.fetch_add(records.len(), Relaxed);
                    let ids: Vec<_> = records.iter().map(|&(id, _)| id).collect();
                    store.durable(&ids).wait().unwrap();
                    for &(id, is) in &records {
                        assert_eq!(read(store, id, is).unwrap(), payload);
                        store.release(id, is.len);
                    }
                }
            });
        }
    });
    assert_ne!(appended.load(Relaxed), 0);
    assert_eq!(held(store), (0, 0));
}
