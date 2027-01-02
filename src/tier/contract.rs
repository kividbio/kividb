//! What the engine may expect of any [`SegmentStore`], asked of each.

use super::capture::{CaptureKind, Captures, Restart, SnapshotId};
#[cfg(unix)]
use super::disk::{DiskPlace, DiskStore, Options};
#[cfg(unix)]
use super::identity::TierDir;
use super::memory::MemoryStore;
#[cfg(unix)]
use super::reads::ReadLimits;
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
            $(#[test]
            fn $name() {
                let path = tempfile::tempdir().unwrap();
                super::$name(&super::on_disk(&path));
            })*
        }
    };
}

#[cfg(unix)]
const SMALL: Options = Options {
    segment_len: 1024,
    batch_len: 256,
    align: 64,
    most_disk_bytes: 4096,
    spare_files: 2,
    reads: ReadLimits {
        threads: 8,
        admitted: 8,
        bytes: 2048,
        waiting: 100,
    },
};

#[cfg(unix)]
fn on_disk(path: &tempfile::TempDir) -> DiskStore {
    DiskStore::new(TierDir::create(path.path()).unwrap(), SMALL, |_| true).unwrap()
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

/// What the engine may expect of the captures of any store, and of a start from
/// them. Each test has a store, and what ends the process and starts it again
/// where that one was.
macro_rules! of_captures {
    ($($name:ident)*) => {
        mod memory_captures {
            use super::{MemoryStore, Restart};

            $(#[test]
            fn $name() {
                super::$name(MemoryStore::new(1, 4000), &MemoryStore::recover);
            })*
        }

        #[cfg(unix)]
        mod disk_captures {
            use super::{DiskPlace, DiskStore, Restart, SMALL};

            $(#[test]
            fn $name() {
                let path = tempfile::tempdir().unwrap();
                super::$name(super::on_disk(&path), &|store, snapshot| {
                    drop(store);
                    let place = DiskPlace {
                        path: path.path().to_owned(),
                        options: SMALL,
                        may_grow: Box::new(|_| true),
                    };
                    DiskStore::recover(place, snapshot)
                });
            })*
        }
    };
}

type Start<'a, S> = &'a dyn Fn(S, Option<SnapshotId>) -> io::Result<S>;

of_captures! {
    a_capture_has_what_was_named_when_it_took_its_turn
    captures_take_turns
    a_dropped_capture_holds_nothing
    only_a_checkpoint_is_published
    a_start_finds_what_the_snapshot_names
    a_snapshot_goes_once_a_later_one_is_installed
    a_load_may_go_past_the_bound
    a_start_without_a_snapshot_has_no_records
    a_snapshot_of_another_tier_is_not_found
    records_are_resolved_while_others_are_released
}

fn a_capture_has_what_was_named_when_it_took_its_turn<S: Captures>(store: S, _: Start<S>) {
    let (a, a_is) = append(&store, b'a', b"first").unwrap();
    let (b, b_is) = append(&store, b'b', b"second").unwrap();
    store.durable(&[a, b]).wait().unwrap();
    let capture = store.capture(CaptureKind::Backup).unwrap();
    // Gone before it is resolved, and its id is nobody's yet.
    store.release(a, a_is.len);
    assert_eq!(store.stats().records, 1);
    let (c, c_is) = append(&store, b'c', b"third").unwrap();
    assert_ne!(c, a);
    let at = [a, b].map(|id| store.resolve(&capture, id).unwrap());
    assert_ne!(at[0], at[1]);
    let capture = store.resolved(capture);
    // And after.
    store.release(b, b_is.len);
    for (at, expect, payload) in [(at[0], a_is, &b"first"[..]), (at[1], b_is, b"second")] {
        let read = |expect| {
            store
                .read_captured(&capture, at, expect, Instant::now())
                .wait()
        };
        assert_eq!(&*read(expect).unwrap(), payload);
        let other = Expect { db: 9, ..expect };
        assert_eq!(read(other).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
    assert_eq!(read(&store, c, c_is).unwrap(), b"third");
    store.release(c, c_is.len);
    assert_eq!(store.stats().records, 0);
}

fn captures_take_turns<S: Captures>(store: S, _: Start<S>) {
    let (a, is) = append(&store, b'a', b"value").unwrap();
    store.durable(&[a]).wait().unwrap();
    let first = store.capture(CaptureKind::FullSync).unwrap();
    assert!(store.try_capture(CaptureKind::Backup).unwrap().is_none());
    std::thread::scope(|scope| {
        let second = scope.spawn(|| store.capture(CaptureKind::Backup).unwrap());
        std::thread::sleep(Duration::from_millis(20));
        assert!(!second.is_finished());
        let at = store.resolve(&first, a).unwrap();
        let first = store.resolved(first);
        // The second has the turn while the first is read.
        let second = second.join().unwrap();
        assert_eq!(store.resolve(&second, a).unwrap(), at);
        let read = store.read_captured(&first, at, is, Instant::now());
        assert_eq!(&*read.wait().unwrap(), b"value");
    });
    assert!(store.try_capture(CaptureKind::Backup).unwrap().is_some());
    store.release(a, is.len);
}

fn a_dropped_capture_holds_nothing<S: Captures>(store: S, _: Start<S>) {
    let (a, is) = append(&store, b'a', b"value").unwrap();
    store.durable(&[a]).wait().unwrap();
    let capture = store.capture(CaptureKind::Checkpoint).unwrap();
    store.resolve(&capture, a).unwrap();
    store.release(a, is.len);
    drop(capture);
    drop(store.try_capture(CaptureKind::Checkpoint).unwrap().unwrap());
    // The id released meanwhile can be given out again, and once.
    let (b, b_is) = append(&store, b'b', b"b").unwrap();
    let (c, c_is) = append(&store, b'c', b"c").unwrap();
    assert_ne!(b, c);
    store.release(b, b_is.len);
    store.release(c, c_is.len);
}

fn publish(store: &impl Captures, ids: &[ExtentId]) -> (SnapshotId, Vec<super::capture::Location>) {
    let capture = store.capture(CaptureKind::Checkpoint).unwrap();
    let at = ids.iter().map(|id| store.resolve(&capture, *id).unwrap());
    let at = at.collect();
    (store.publish(store.resolved(capture)).unwrap(), at)
}

fn only_a_checkpoint_is_published<S: Captures>(store: S, _: Start<S>) {
    for kind in [CaptureKind::FullSync, CaptureKind::Backup] {
        let capture = store.resolved(store.capture(kind).unwrap());
        let refused = store.publish(capture).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput, "{kind:?}");
    }
    let (a, is) = append(&store, b'a', b"value").unwrap();
    store.durable(&[a]).wait().unwrap();
    let (first, _) = publish(&store, &[]);
    assert_eq!(store.stats().snapshot_bytes, 0, "it names nothing");
    let (second, _) = publish(&store, &[a]);
    let bytes = store.stats().snapshot_bytes;
    assert!(bytes >= 5);
    publish(&store, &[a]);
    assert_eq!(store.stats().snapshot_bytes, bytes, "each once");
    store.release(a, is.len);
    assert_eq!(store.stats().snapshot_bytes, bytes, "they hold it");
    assert_eq!(first.tier, second.tier);
    assert!(first.number < second.number);
}

fn a_start_finds_what_the_snapshot_names<S: Captures + Restart>(store: S, start: Start<S>) {
    let (a, a_is) = append(&store, b'a', b"first").unwrap();
    let (between, _) = append(&store, b'x', b"").unwrap();
    let (b, b_is) = append(&store, b'b', b"second").unwrap();
    store.durable(&[a, b]).wait().unwrap();
    store.release(between, 0);
    let hash = store.record_hash(b"key");
    let (snapshot, at) = publish(&store, &[a, b]);
    // After it: released, and appended.
    store.release(a, a_is.len);
    let (late, _) = append(&store, b'c', b"late").unwrap();
    store.durable(&[late]).wait().unwrap();

    let store = start(store, Some(snapshot)).unwrap();
    assert_eq!(store.record_hash(b"key"), hash);
    let nowhere = super::capture::Location {
        segment: u64::MAX,
        offset: 0,
    };
    let refused = store.bind(ExtentId(9), nowhere, 5).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
    // By the ids they had, in any order, with one between them that is free.
    store.bind(b, at[1], b_is.len).unwrap();
    // Not by an id that is higher than any it names, nor once more.
    for (id, at, len) in [(ExtentId(u32::MAX), at[0], a_is.len), (b, at[1], b_is.len)] {
        let refused = store.bind(id, at, len).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData, "{id:?}");
    }
    store.bind(a, at[0], a_is.len).unwrap();
    store.bound();
    store.started();
    assert_eq!((store.stats().records, store.stats().live_bytes), (2, 11));
    assert_eq!(read(&store, a, a_is).unwrap(), b"first");
    assert_eq!(read(&store, b, b_is).unwrap(), b"second");
    let mut given = vec![a, b];
    for key in 0..10 {
        let (id, _) = append(&store, key, b"new").unwrap();
        assert!(!given.contains(&id));
        given.push(id);
    }
    // A record appended now is where none of the snapshot's is.
    store.durable(&given[2..]).wait().unwrap();
    let (_, new) = publish(&store, &given[2..]);
    assert!(new.iter().all(|new| !at.contains(new)));
}

/// The store on disk would have to read the record: the first read of it finds that.
#[test]
fn the_store_in_memory_binds_a_record_as_it_is() {
    let store = MemoryStore::new(1, 4000);
    let (a, is) = append(&store, b'a', b"first").unwrap();
    let (b, _) = append(&store, b'b', b"second").unwrap();
    let (snapshot, at) = publish(&store, &[a, b]);
    let store = MemoryStore::recover(store, Some(snapshot)).unwrap();
    for (id, len) in [(b, is.len), (a, is.len + 1)] {
        let refused = store.bind(id, at[0], len).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData, "{id:?}");
    }
    store.bind(a, at[0], is.len).unwrap();
}

fn a_load_may_go_past_the_bound<S: Captures + Restart>(store: S, start: Start<S>) {
    let full = |store: &S| loop {
        if let Err(e) = append(store, 0, &[0; 500]) {
            assert_eq!(e.kind(), io::ErrorKind::StorageFull);
            break;
        }
    };
    full(&store);
    let (snapshot, _) = publish(&store, &[]);
    store.loading();
    append(&store, 1, &[0; 500]).unwrap();
    store.started();
    full(&store);
    // A start is one too.
    let store = start(store, Some(snapshot)).unwrap();
    store.bound();
    for key in 0..20 {
        append(&store, key, &[0; 500]).unwrap();
    }
    store.started();
    full(&store);
}

fn a_snapshot_goes_once_a_later_one_is_installed<S: Captures + Restart>(store: S, start: Start<S>) {
    // Each has a segment of its own on disk.
    let (a, a_is) = append(&store, b'a', &[1; 900]).unwrap();
    let (b, b_is) = append(&store, b'b', &[2; 900]).unwrap();
    store.durable(&[a, b]).wait().unwrap();
    let (first, of_first) = publish(&store, &[a]);
    let (second, of_second) = publish(&store, &[b]);
    // The second may not be in place: a start may find either.
    let (empty, _) = publish(&store, &[]);
    let numbers = [
        (first.number, true),
        (second.number, true),
        (empty.number, false),
    ];
    let there = |store: &S| {
        let there = store.published().into_iter();
        there
            .map(|one| (one.number, one.values))
            .collect::<Vec<_>>()
    };
    assert_eq!(there(&store), numbers);
    let store = start(store, Some(first)).unwrap();
    // Before anything is bound.
    assert_eq!(there(&store), numbers);
    assert_eq!(store.tier_id(), first.tier);
    assert_eq!(store.stats().snapshots, 3);
    let refused = store.bind(b, of_second[0], b_is.len).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
    store.bind(a, of_first[0], a_is.len).unwrap();
    store.bound();
    store.started();
    let (third, of_third) = publish(&store, &[a]);
    assert!(third.number > empty.number);
    assert_eq!(store.stats().snapshots, 4);
    store.installed(third);
    assert_eq!(there(&store), [(third.number, true)]);
    assert_eq!(store.stats().snapshots, 1);
    let store = start(store, Some(third)).unwrap();
    store.bind(a, of_third[0], a_is.len).unwrap();
    store.bound();
    assert_eq!(read(&store, a, a_is).unwrap(), [1; 900]);
    let gone = start(store, Some(second)).map(|_| ());
    assert_eq!(gone.unwrap_err().kind(), io::ErrorKind::NotFound);
}

/// The log alone, or a dump with every value in it: what was on disk is nobody's.
fn a_start_without_a_snapshot_has_no_records<S: Captures + Restart>(store: S, start: Start<S>) {
    let (a, is) = append(&store, b'a', &[1; 900]).unwrap();
    store.durable(&[a]).wait().unwrap();
    let hash = store.record_hash(b"key");
    let store = start(store, None).unwrap();
    store.bound();
    store.started();
    assert_eq!(held(&store), (0, 0));
    assert_eq!(store.record_hash(b"key"), hash);
    let (a, _) = append(&store, b'a', &[2; 900]).unwrap();
    store.durable(&[a]).wait().unwrap();
    assert_eq!(read(&store, a, is).unwrap(), [2; 900]);
    // One that was published stays, for a start that names it.
    let (snapshot, at) = publish(&store, &[a]);
    let store = start(store, None).unwrap();
    store.bound();
    assert_eq!((held(&store), store.stats().snapshots), ((0, 0), 1));
    assert!(store.stats().snapshot_bytes >= 900);
    let store = start(store, Some(snapshot)).unwrap();
    store.bind(a, at[0], is.len).unwrap();
    store.bound();
    assert_eq!(read(&store, a, is).unwrap(), [2; 900]);
}

fn a_snapshot_of_another_tier_is_not_found<S: Captures + Restart>(store: S, start: Start<S>) {
    let (a, _) = append(&store, b'a', b"value").unwrap();
    store.durable(&[a]).wait().unwrap();
    let (ours, _) = publish(&store, &[a]);
    let theirs = SnapshotId {
        tier: [0; 16],
        ..ours
    };
    let refused = start(store, Some(theirs)).map(|_| ());
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::NotFound);
}

/// Several threads resolve while keys are deleted and written.
fn records_are_resolved_while_others_are_released<S: Captures>(store: S, _: Start<S>) {
    const RECORDS: u8 = 30;
    let records = (0..RECORDS).map(|key| append(&store, key, &[key; 20]).unwrap());
    let records: Vec<_> = records.collect();
    let ids: Vec<_> = records.iter().map(|&(id, _)| id).collect();
    store.durable(&ids).wait().unwrap();
    let capture = store.capture(CaptureKind::FullSync).unwrap();
    let mut at = Vec::new();
    std::thread::scope(|scope| {
        let (store, capture) = (&store, &capture);
        let resolving: Vec<_> = ids
            .chunks(8)
            .map(|ids| {
                scope.spawn(move || {
                    let at = ids.iter().map(|id| store.resolve(capture, *id).unwrap());
                    at.collect::<Vec<_>>()
                })
            })
            .collect();
        scope.spawn(|| {
            for (n, &(id, is)) in records.iter().enumerate() {
                store.release(id, is.len);
                let (new, new_is) = append(store, 200, &[n as u8; 20]).unwrap();
                assert!(!ids.contains(&new), "an id of the capture is given out");
                store.release(new, new_is.len);
            }
        });
        for part in resolving {
            at.extend(part.join().unwrap());
        }
    });
    let capture = store.resolved(capture);
    for (key, (at, (_, is))) in at.into_iter().zip(records).enumerate() {
        let read = store.read_captured(&capture, at, is, Instant::now());
        assert_eq!(*read.wait().unwrap(), [key as u8; 20]);
    }
    assert_eq!(held(&store), (0, 0));
}
