//! Values on disk that a command needs: found by its lookups, and read back
//! before it runs again.
//!
//! A lookup that is asked for a value and finds it on disk
//! (`ShardMap::get` and those like it) says so here, on the thread it runs
//! on. The command then answers as it does for a value of another type,
//! having changed nothing, and whoever runs commands asks [`met`]: the
//! answer is dropped, the values are read back ([`promote_met`]), and the
//! command runs again, whole.
//!
//! What is kept is a hold of each entry met, not a name: it is that value
//! that is read back, whatever key and database a command reached it by.

use super::on_disk::OnDisk;
use super::{EntryRef, Kind, Store, get_shard};
use crate::tier::{Expect, Record, SegmentStore as _};
use crate::types::KiviDBValue;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

thread_local! {
    static MET: RefCell<Vec<EntryRef>> = const { RefCell::new(Vec::new()) };
}

/// Values read back into memory since the server started.
static PROMOTED: AtomicU64 = AtomicU64::new(0);

/// How long a read may wait to be admitted.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The identity a database's records carry. `SWAPDB` moves it with the keys
/// ([`swap_identities`]), so that no record changes database.
static IDENTITIES: parking_lot::RwLock<Vec<u16>> = parking_lot::RwLock::new(Vec::new());

/// The identity of the database at `db`.
pub fn identity_of(db: usize) -> u16 {
    IDENTITIES.read().get(db).copied().unwrap_or(db as u16)
}

/// The databases at `a` and `b` have changed places. Called with every shard
/// of both locked for writing.
pub fn swap_identities(a: usize, b: usize) {
    let mut identities = IDENTITIES.write();
    let len = identities.len().max(a.max(b) + 1);
    for db in identities.len()..len {
        identities.push(db as u16);
    }
    identities.swap(a, b);
}

/// What the entry of a key and its database keeps of a record that was
/// another's, whether the other was the key it was written for or had it
/// from one before.
pub fn handed_over(at: OnDisk, from: (&[u8], usize), to: (&[u8], usize)) -> OnDisk {
    let tier = crate::tier::store().expect("a value on disk, and no store");
    let named = |(key, db): (&[u8], usize)| (tier.record_hash(key), identity_of(db));
    let written_for = at.record_of.unwrap_or_else(|| named(from));
    OnDisk {
        record_of: (written_for != named(to)).then_some(written_for),
        ..at
    }
}

/// A lookup asked for this entry's value, which is on disk.
pub(super) fn meet(entry: EntryRef) {
    MET.with_borrow_mut(|met| met.push(entry));
}

/// Whether values may be on disk. Commands ask the flag they test anyway
/// (`keyspace_events::KS_TIER`).
pub fn on() -> bool {
    crate::tier::store().is_some()
}

/// Whether the command this thread ran asked for a value that is on disk.
#[cold]
pub fn met() -> bool {
    MET.with_borrow(|met| !met.is_empty())
}

/// Before the command `name` runs, with its gates held: whether it is to have
/// values read back first, noted as [`met`] ones are.
///
/// That a command changes nothing before it meets a value on disk holds for
/// one that names a key: the first look at it tells. It does not for one that
/// names several, which may have popped from the first by the time it looks
/// at the second; nor for one that blocks, which waits when it finds nothing
/// to serve, and holds its place among those that wait. So those have all they
/// name read back before they start. All but the commands that need no value
/// of the keys they name.
pub fn needed_first(store: &Store, db: usize, name: &str, cmd: &[&[u8]]) -> bool {
    // What was met by a look nobody asked about, as a sweep's on this thread.
    MET.with_borrow_mut(Vec::clear);
    if cmd.len() < 3
        || matches!(
            name,
            "DEL"
                | "UNLINK"
                | "EXISTS"
                | "TOUCH"
                | "WATCH"
                | "RENAME"
                | "RENAMENX"
                | "MSET"
                | "MSETNX"
                | "MSETEX"
        )
    {
        return false;
    }
    let positions = crate::keyspec::key_positions(name, cmd);
    let blocks = matches!(
        name,
        "BLPOP"
            | "BRPOP"
            | "BLMPOP"
            | "BZPOPMIN"
            | "BZPOPMAX"
            | "BZMPOP"
            | "BLMOVE"
            | "BLMOVEM"
            | "BRPOPLPUSH"
            | "BZMOVE"
            | "XREAD"
            | "XREADGROUP"
            | "TS.READ"
    );
    if positions.iter().nth(1).is_none() && !blocks {
        return false;
    }
    let Some(db) = store.get(db) else {
        return false;
    };
    let mut any = false;
    for pos in positions.iter() {
        any |= crate::read_lock!(get_shard(db, cmd[pos])).want(cmd[pos]);
    }
    any
}

thread_local! {
    static AGAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run a command again, its values read back.
pub fn again<T>(run: impl FnOnce() -> T) -> T {
    // Set again should `run` unwind.
    struct Was(bool);
    impl Drop for Was {
        fn drop(&mut self) {
            AGAIN.set(self.0);
        }
    }
    let _was = Was(AGAIN.replace(true));
    run()
}

/// Whether the command this thread runs is run again: it was shown to
/// `MONITOR` when it came.
pub fn running_again() -> bool {
    AGAIN.get()
}

/// Values read back since the server started.
pub fn promoted() -> u64 {
    PROMOTED.load(Ordering::Relaxed)
}

/// Read back what this thread's command met. A key written, renamed or
/// deleted meanwhile is left as it is. An error is one read's: the keys whose
/// values were read before it have them.
///
/// Called with no shard locked. Waits for the disk on this thread.
pub fn promote_met(store: &Store) -> std::io::Result<()> {
    let met = MET.take();
    for held in met {
        promote(store, held)?;
    }
    Ok(())
}

fn promote(store: &Store, held: EntryRef) -> std::io::Result<()> {
    let Some(at) = held.disk() else {
        return Ok(());
    };
    let key: Box<[u8]> = held.key().into();
    let tier = crate::tier::store().expect("a value on disk, and no store");
    // Pinned with its shard locked: the record is there for as long as the
    // entry is its key's.
    let found = (0..store.len()).find_map(|db| {
        let map = crate::read_lock!(get_shard(&store[db], &key));
        map.holds(&key, &held).then(|| {
            let (key_hash, db_identity) = at
                .record_of
                .unwrap_or_else(|| (tier.record_hash(&key), identity_of(db)));
            let expect = Expect {
                key_hash,
                db: db_identity,
                len: at.len,
            };
            (db, tier.pin(at.extent, expect))
        })
    });
    let Some((db, pinned)) = found else {
        return Ok(());
    };
    let payload = tier.read_now(pinned, Instant::now() + READ_TIMEOUT)?;
    let value = crate::snapshot::value_of_record(&payload).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "a record that is no value")
    })?;
    let done = crate::write_lock!(get_shard(&store[db], &key)).promote(held, value);
    // The old entry, or the hold on one that is no longer its key's: let go
    // of with the shard unlocked.
    if done.is_ok() {
        PROMOTED.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

/// Whether a value of this kind can go to disk. Not a time series, which
/// other keys may feed or be fed by, nor a vector set. Nor a hash or a set
/// with deadlines of its own: the sweep that keeps them (`field_expiry`)
/// looks at the value.
fn goes_to_disk(kind: Kind) -> bool {
    !matches!(
        kind,
        Kind::TimeSeries | Kind::VectorSet | Kind::HashEx | Kind::SetEx
    )
}

/// Put `key`'s value on disk: whether it went. For tests: nothing else
/// writes to the key meanwhile, so that a collection has not changed since
/// it was serialized.
#[cfg(any(test, debug_assertions))]
pub fn demote_for_test(store: &Store, db: usize, key: &[u8]) -> std::io::Result<bool> {
    let tier = crate::tier::open(|| {
        crate::tier::memory::MemoryStore::new(rand::random::<u64>(), u64::MAX)
    });
    crate::keyspace_events::tier_is_on();
    let Some(held) = crate::read_lock!(get_shard(&store[db], key)).get_ref(key) else {
        return Ok(false);
    };
    let kind = Kind::of(held.value());
    if held.disk().is_some() || !goes_to_disk(kind) {
        return Ok(false);
    }
    let value: KiviDBValue = held.value().to_value();
    let payload = crate::snapshot::record_of(&value)?;
    drop(value);
    let extent = tier.append(Record {
        key_hash: tier.record_hash(key),
        db: identity_of(db),
        kind: kind as u8,
        payload: &payload,
    })?;
    let len = payload.len() as u32;
    tier.durable(&[extent]).wait()?;
    let at = OnDisk {
        extent,
        kind,
        len,
        record_of: None,
    };
    let done = crate::write_lock!(get_shard(&store[db], key)).demote(held, at);
    if done.is_err() {
        tier.release(extent, len);
    }
    Ok(done.is_ok())
}
