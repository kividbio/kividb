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
use super::{EntryRef, Kind, Store, Taken, get_shard};
use crate::tier::{Buf, Completion, Expect, Record, SegmentStore as _};
use crate::types::KiviDBValue;
use parking_lot::Mutex;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

thread_local! {
    /// By where each is: once, however often the command names its key. A hold
    /// for each would be as many as a client cares to name.
    static MET: RefCell<BTreeMap<usize, EntryRef>> = const { RefCell::new(BTreeMap::new()) };
}

/// Values read back into memory since the server started.
static PROMOTED: AtomicU64 = AtomicU64::new(0);

/// A record longer than this is decoded on a thread of its own.
const LONG: u32 = 256 << 10;
/// How long a replay asks for a value that the disk has no time for.
const REPLAY_REFUSED: Duration = Duration::from_secs(60);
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

/// Give the databases the identities they had when a dump was written, before any
/// record is appended: whether they can be, each a database's and no other's.
pub fn restore_identities(of: Vec<u16>) -> bool {
    let mut seen = vec![false; of.len()];
    let each_once = of.iter().all(|id| {
        seen.get_mut(*id as usize)
            .is_some_and(|was| !std::mem::replace(was, true))
    });
    if each_once {
        *IDENTITIES.write() = of;
    }
    each_once
}

/// The identities of the databases after the first `databases`, which this server does
/// not have: one with more saved the dump it started from. No key has them, and they
/// stay taken: `SWAPDB` had given theirs to some that are here.
pub fn identities_past(databases: usize) -> Vec<u16> {
    let identities = IDENTITIES.read();
    identities.get(databases..).unwrap_or_default().to_vec()
}

/// There is a store from now on: values may be on disk.
pub fn tier_opened() {
    static OPENED: std::sync::Once = std::sync::Once::new();
    // Done before it returns to anyone.
    OPENED.call_once(|| {
        crate::keyspace_events::tier_is_on();
        // Keys' use is recorded from now on, whatever the policy.
        crate::eviction::set_policy(crate::eviction::policy());
    });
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
    MET.with_borrow_mut(|met| {
        met.entry(entry.id()).or_insert(entry);
    });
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

/// What a look nobody asked about met on this thread, as a sweep's, is not the
/// next command's.
pub fn forget_met() {
    MET.with_borrow_mut(BTreeMap::clear);
}

/// Before the command `name` runs, with its gates held: whether it is to have
/// values read back first, noted as [`met`] ones are.
///
/// That a command changes nothing before it meets a value on disk holds for
/// one that names a key: the first look at it tells. It does not for one that
/// names several, which may have popped from the first by the time it looks
/// at the second; nor for one that blocks, which waits when it finds nothing
/// to serve, and holds its place among those that wait; nor for a script,
/// which has no connection to wait once it runs. So those have all they
/// name read back before they start. All but the commands that need no value
/// of the keys they name.
pub fn needed_first(store: &Store, db: usize, name: &str, cmd: &[&[u8]]) -> bool {
    forget_met();
    if cmd.len() < 3 || needs_no_value(name) {
        return false;
    }
    let positions = crate::keyspec::key_positions(name, cmd);
    let all_first = matches!(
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
            | "EVAL"
            | "EVALSHA"
            | "EVAL_RO"
            | "EVALSHA_RO"
            | "FCALL"
            | "FCALL_RO"
    );
    if positions.iter().nth(1).is_none() && !all_first {
        return false;
    }
    want_all(store, db, cmd, &positions)
}

/// Whether the command needs no value of the keys it names, though it may
/// name several.
fn needs_no_value(name: &str) -> bool {
    matches!(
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
}

/// Whether the command gives its key a value whatever it had, and does not
/// ask what that was.
fn writes_whole(name: &str, cmd: &[&[u8]]) -> bool {
    match name {
        "SETEX" | "PSETEX" => true,
        // `GET`, and the conditions on the value (`IFEQ` and those like it).
        "SET" => !cmd.iter().skip(3).any(|option| {
            option.eq_ignore_ascii_case(b"GET")
                || option
                    .get(..2)
                    .is_some_and(|start| start.eq_ignore_ascii_case(b"IF"))
        }),
        _ => false,
    }
}

/// Note the values on disk of the keys at `positions`: whether there are any.
fn want_all(store: &Store, db: usize, cmd: &[&[u8]], positions: &crate::keyspec::Keys) -> bool {
    let Some(db) = store.get(db) else {
        return false;
    };
    let mut any = false;
    for pos in positions.iter() {
        any |= crate::read_lock!(get_shard(db, cmd[pos])).want(cmd[pos]);
    }
    any
}

/// Before an `EXEC` runs, holding nothing yet: whether the commands queued
/// name keys whose values are on disk, noted as [`met`] ones are. The
/// transaction runs alone, so what it waits for, everybody does: its
/// connection has them read back before it starts. A value that goes to disk
/// after that is read as it runs.
#[cold]
pub fn needed_by_transaction(store: &Store, mut db: usize, queue: &[Vec<Vec<u8>>]) -> bool {
    forget_met();
    // Where the keys the queue changes will have their values from by then:
    // from the values these keys have now, or from none of them.
    let mut from = Origins {
        dbs: (0..store.len()).collect(),
        changed: ahash::AHashMap::new(),
    };
    let mut any = false;
    for queued in queue {
        let cmd: Vec<&[u8]> = queued.iter().map(Vec::as_slice).collect();
        let Some(name) = cmd.first() else { continue };
        let name = String::from_utf8_lossy(name).to_ascii_uppercase();
        // A database named as the command itself reads it: one it refuses
        // changes nothing.
        let named = |at: usize| {
            cmd.get(at)
                .and_then(|arg| crate::commands::helpers::db_index_arg(arg, false))
                .and_then(|to| usize::try_from(to).ok())
                .filter(|to| *to < store.len())
        };
        let positions = crate::keyspec::key_positions(&name, &cmd);
        match name.as_str() {
            "SELECT" if cmd.len() == 2 => db = named(1).unwrap_or(db),
            "SWAPDB" if cmd.len() == 3 => {
                if let (Some(a), Some(b)) = (named(1), named(2)) {
                    from.dbs.swap(a, b);
                }
            }
            "RENAME" if cmd.len() == 3 => {
                let origin = from.of(db, cmd[1]);
                from.change(db, cmd[1], Vec::new());
                from.change(db, cmd[2], origin);
            }
            // Whether it renames is not known here: either value may be asked
            // for.
            "RENAMENX" if cmd.len() == 3 => {
                let mut origin = from.of(db, cmd[2]);
                for other in from.of(db, cmd[1]) {
                    if !origin.contains(&other) && origin.len() < ORIGINS_MAX {
                        origin.push(other);
                    }
                }
                from.change(db, cmd[2], origin);
            }
            "DEL" | "UNLINK" | "MSET" => {
                for pos in positions.iter() {
                    from.change(db, cmd[pos], Vec::new());
                }
            }
            _ if writes_whole(&name, &cmd) => {
                if !is_conditional(&cmd) {
                    from.change(db, cmd[1], Vec::new());
                }
            }
            _ if needs_no_value(&name) => {}
            _ => {
                for pos in positions.iter() {
                    for (at, key) in from.of(db, cmd[pos]) {
                        any |= crate::read_lock!(get_shard(&store[at], key)).want(key);
                    }
                }
            }
        }
    }
    any
}

/// The keys whose values, as they are now, a key may have the value of: each
/// by its database's place now.
type Origin<'a> = Vec<(usize, &'a [u8])>;

/// The most of them kept for one key. The value of one left out is read as the
/// transaction runs, if it asks for it.
const ORIGINS_MAX: usize = 4;

/// See [`needed_by_transaction`].
struct Origins<'a> {
    /// Which of the databases, by its place now, is at each place by then.
    dbs: Vec<usize>,
    /// By the database's place now, and the key.
    changed: ahash::AHashMap<(usize, &'a [u8]), Origin<'a>>,
}

impl<'a> Origins<'a> {
    fn of(&self, db: usize, key: &'a [u8]) -> Origin<'a> {
        let at = self.dbs[db];
        let changed = self.changed.get(&(at, key));
        changed.cloned().unwrap_or_else(|| vec![(at, key)])
    }

    fn change(&mut self, db: usize, key: &'a [u8], origin: Origin<'a>) {
        self.changed.insert((self.dbs[db], key), origin);
    }
}

/// Whether a `SET` depends on the key's being there.
fn is_conditional(cmd: &[&[u8]]) -> bool {
    cmd.iter()
        .skip(3)
        .any(|option| option.eq_ignore_ascii_case(b"NX") || option.eq_ignore_ascii_case(b"XX"))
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
/// Called with no shard locked. Waits for the disk on this thread: for a
/// command with no connection to wait (a script's, the replica's applier, a
/// transaction's whose value went to disk after [`needed_by_transaction`]).
/// Any other's are [`begin`]'s.
///
/// What it gives is to be kept until the command has run.
///
/// A replay of the log asks a busy disk again: its commands are not to be left out,
/// and nothing else is held up by it.
pub fn promote_met(store: &Store) -> std::io::Result<Pins> {
    let mut pins = Pins::default();
    let insists = crate::expiry::replaying();
    for held in MET.take().into_values() {
        let Ok(mut read) = Read::begin(store, held) else {
            continue;
        };
        let (began, mut pause) = (Instant::now(), CAPTURE_PAUSE);
        let payload = loop {
            match read.payload.wait() {
                Err(e)
                    if insists
                        && e.kind() == std::io::ErrorKind::WouldBlock
                        && began.elapsed() < REPLAY_REFUSED => {}
                answer => break Some((answer, read.held, read.db)),
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_secs(1));
            match Read::begin(store, read.held) {
                Ok(again) => read = again,
                Err(_) => break None,
            }
        };
        if let Some((payload, held, db)) = payload {
            pins.hold(install(store, held, db, payload).0?);
        }
    }
    Ok(pins)
}

/// Read `key`'s value back, if it is on disk, waiting for it here: for a walk over
/// the documents of a search index, which holds the key's order. `db` is the
/// database at place `at`.
pub fn read_back(db: &super::Db, at: usize, key: &[u8]) -> std::io::Result<()> {
    let shard = get_shard(db, key);
    let found = {
        let map = crate::read_lock!(shard);
        map.get_ref(key).and_then(|held| {
            let disk = held.disk()?;
            let tier = crate::tier::store()?;
            let of = disk.record_of;
            let (key_hash, db) = of.unwrap_or_else(|| (tier.record_hash(key), identity_of(at)));
            let expect = Expect {
                key_hash,
                db,
                len: disk.len,
            };
            Some((held, tier.pin(disk.extent, expect), tier))
        })
    };
    let Some((held, pinned, tier)) = found else {
        return Ok(());
    };
    let payload = tier.read_now(pinned, Instant::now() + READ_TIMEOUT)?;
    let value = crate::snapshot::value_of_record(&payload).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "a record that is no value")
    })?;
    let before = crate::write_lock!(shard).promote(held, value);
    if before.is_ok() {
        PROMOTED.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

/// A key whose value is on disk, as a snapshot captured it: its entry, and its
/// record held where it is. It is read once writes go on again, whatever became of
/// the key, and again if the disk did not take the read.
pub struct Captured {
    held: EntryRef,
    pinned: <crate::tier::Store as crate::tier::SegmentStore>::Pinned,
}

/// How long a snapshot's read may wait to be admitted: the clients' come first.
pub const CAPTURE_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a snapshot goes on asking for one that is refused, for that or because
/// too many wait, before it fails: for each record, as one that gets some of them
/// goes on, however slowly.
const CAPTURE_REFUSED: Duration = Duration::from_secs(600);
/// The first pause before it asks again; each is twice the one before, up to a
/// second.
const CAPTURE_PAUSE: Duration = Duration::from_millis(5);

impl Captured {
    /// Of `entry`, a key of the database at place `db`, whose shard is locked and
    /// whose value is on disk.
    pub fn new(entry: &super::EntryView<'_>, db: usize) -> Captured {
        let held = entry.hold();
        let tier = crate::tier::store().expect("a value on disk, and no store");
        let at = held.disk().expect("a value on disk");
        let (key_hash, db) = at
            .record_of
            .unwrap_or_else(|| (tier.record_hash(held.key()), identity_of(db)));
        let expect = Expect {
            key_hash,
            db,
            len: at.len,
        };
        let pinned = tier.pin(at.extent, expect);
        Captured { held, pinned }
    }

    /// The key, and what its value takes on disk.
    pub fn entry(&self) -> &EntryRef {
        &self.held
    }

    pub fn on_disk_len(&self) -> usize {
        self.held.disk().map_or(0, |at| at.len as usize)
    }

    /// Begin to read the record: [`wait_for_capture`] gives it.
    pub fn read(&self) -> Completion<Buf> {
        let tier = crate::tier::store().expect("a value on disk, and no store");
        tier.read(self.pinned.clone(), Instant::now() + CAPTURE_TIMEOUT)
    }
}

/// The record that `read` reads for a snapshot. One the disk had no time for is
/// asked for `again`: a busy disk makes a snapshot slow, and does not fail it. Not
/// once `wanted` is an error, which is the answer then.
///
/// A pause is not longer than what is left until `until`.
pub fn wait_for_capture(
    mut read: Completion<Buf>,
    again: impl Fn() -> Completion<Buf>,
    wanted: impl Fn() -> std::io::Result<()>,
    until: Option<Instant>,
) -> std::io::Result<Buf> {
    let began = Instant::now();
    let mut pause = CAPTURE_PAUSE;
    loop {
        match read.wait_while(&wanted) {
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && began.elapsed() < CAPTURE_REFUSED => {}
            answer => return answer,
        }
        std::thread::sleep(pause_within(pause, until));
        wanted()?;
        pause = (pause * 2).min(Duration::from_secs(1));
        read = again();
    }
}

fn pause_within(pause: Duration, until: Option<Instant>) -> Duration {
    until.map_or(pause, |until| {
        pause.min(until.saturating_duration_since(Instant::now()))
    })
}

/// How often a record is read that [`read_each`] could not have, and the pause before
/// the second time: each is twice the one before.
const EACH_TRIES: u32 = 4;
const EACH_PAUSE: Duration = Duration::from_millis(50);
/// How many records it reads at once, and about how many bytes.
const EACH_AT_ONCE: usize = 32;
const EACH_BYTES: usize = 8 << 20;

/// Give `each` the values of `keys`, which stay on disk, until it fails. For what has to
/// have every one of them: one that cannot be read is asked for again, and is the end
/// of this if it still cannot. Not past `until`, also where the disk is busy.
pub fn read_each<'a>(
    keys: &'a [Captured],
    until: Option<Instant>,
    mut each: impl FnMut(&'a Captured, KiviDBValue) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let in_time = || match until {
        Some(until) if Instant::now() > until => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "the values on disk take too long to read",
        )),
        _ => Ok(()),
    };
    let mut left = keys.iter();
    let mut reading = std::collections::VecDeque::new();
    let mut bytes = 0;
    loop {
        while reading.len() < EACH_AT_ONCE
            && bytes < EACH_BYTES
            && let Some(one) = left.next()
        {
            bytes += one.on_disk_len();
            reading.push_back((one, one.read()));
        }
        let Some((one, mut read)) = reading.pop_front() else {
            return match keys.is_empty() {
                true => Ok(()),
                false => in_time(),
            };
        };
        bytes -= one.on_disk_len();
        let mut tried = 1;
        let value = loop {
            let record = wait_for_capture(read, || one.read(), in_time, until);
            let value = record.and_then(|record| {
                crate::snapshot::value_of_record(&record).ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "a record that is no value",
                    )
                })
            });
            match value {
                Ok(value) => break value,
                Err(e) if in_time().is_err() => return Err(e),
                // Damaged, it is so the next time too.
                Err(e) if tried == EACH_TRIES || e.kind() == std::io::ErrorKind::InvalidData => {
                    let key = String::from_utf8_lossy(one.entry().key());
                    let why = format!("the value of '{key}' could not be read from disk: {e}");
                    return Err(std::io::Error::new(e.kind(), why));
                }
                Err(_) => {}
            }
            std::thread::sleep(pause_within(EACH_PAUSE * (1 << (tried - 1)), until));
            in_time()?;
            tried += 1;
            read = one.read();
        };
        // A read that was ready did not wait.
        in_time()?;
        each(one, value)?;
    }
}

/// How much [`read_all_back`] has in memory at once, about.
const AT_ONCE: usize = 16 << 20;
/// How many values it reads at once.
const READS_AT_ONCE: usize = 64;
/// How many keys it looks at, most of which may be in memory.
const LOOKED_AT_ONCE: usize = 1024;

/// Read back the values on disk of the first of `keys`, each with its database, all
/// at once, waiting for them here: for the sweep of fields (`field_expiry`), and
/// only those with one that is due at `now`. How many
/// of the keys it looked at, one at least, how many it read, and why some could not
/// be.
pub fn read_all_back(
    store: &Store,
    keys: &[(usize, super::Key)],
    now: crate::types::FieldDeadline,
) -> (usize, usize, Vec<std::io::Error>) {
    let mut reads = Vec::new();
    let (mut looked, mut bytes) = (0, 0);
    for (db, key) in keys {
        if reads.len() == READS_AT_ONCE || bytes >= AT_ONCE || looked == LOOKED_AT_ONCE {
            break;
        }
        let held = store
            .get(*db)
            .and_then(|db| crate::read_lock!(get_shard(db, key)).get_ref(key));
        if let Some(held) = held
            && let Some(at) = held.disk()
            && at.due.is_some_and(|due| crate::types::field_due(due, now))
            && let Ok(read) = Read::begin(store, held)
        {
            bytes += at.len as usize;
            reads.push(read);
        }
        looked += 1;
    }
    let (mut failed, begun) = (Vec::new(), reads.len());
    for read in reads {
        let payload = read.payload.wait();
        if let Err(e) = install(store, read.held, read.db, payload).0 {
            failed.push(e);
        }
    }
    (looked, begun, failed)
}

/// A value being read back.
struct Read {
    held: EntryRef,
    db: usize,
    payload: Completion<Buf>,
}

impl Read {
    /// Begin to read the value of `held`; or `held` back, if its key has another
    /// by now.
    fn begin(store: &Store, held: EntryRef) -> Result<Read, EntryRef> {
        let Some(at) = held.disk() else {
            return Err(held);
        };
        let key = held.key();
        let tier = crate::tier::store().expect("a value on disk, and no store");
        // Pinned with its shard locked: the record is there for as long as the
        // entry is its key's.
        let found = (0..store.len()).find_map(|db| {
            let map = crate::read_lock!(get_shard(&store[db], key));
            map.holds(key, &held).then(|| {
                let (key_hash, db_identity) = at
                    .record_of
                    .unwrap_or_else(|| (tier.record_hash(key), identity_of(db)));
                let expect = Expect {
                    key_hash,
                    db: db_identity,
                    len: at.len,
                };
                (db, tier.pin(at.extent, expect))
            })
        });
        let Some((db, pinned)) = found else {
            return Err(held);
        };
        let payload = tier.read(pinned, Instant::now() + READ_TIMEOUT);
        Ok(Read { held, db, payload })
    }
}

/// Give a key its value back, if it still has the entry that was read for. How
/// that ended for the commands that wait for it: a read that failed is no error
/// if the key has another value by now, which is theirs. And the old entry, if
/// it is not kept for the value to go again (`clean`), or the hold on one that is
/// no longer its key's: to be let go of with no shard locked.
fn install(
    store: &Store,
    held: EntryRef,
    db: usize,
    payload: std::io::Result<Buf>,
) -> (
    std::io::Result<Option<EntryRef>>,
    Option<Result<Taken, EntryRef>>,
) {
    let value = payload.and_then(|payload| {
        crate::snapshot::value_of_record(&payload).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "a record that is no value")
        })
    });
    let key: Box<[u8]> = held.key().into();
    match value {
        Ok(value) => {
            let kept = matches!(&value, KiviDBValue::String(text)
                if text.len() >= super::clean::MIN_SIZE);
            let mut map = crate::write_lock!(get_shard(&store[db], &key));
            let before = match map.promote(held, value) {
                Ok(before) => before,
                Err(held) => return (Ok(None), Some(Err(held))),
            };
            let pin = map.get_ref(&key);
            let before = match &pin {
                Some(now) if kept => {
                    // The shard is locked, which `SWAPDB` would need.
                    super::clean::keep(super::clean::Clean {
                        now: now.clone(),
                        before,
                        db: identity_of(db),
                    });
                    None
                }
                _ => Some(Ok(before)),
            };
            drop(map);
            PROMOTED.fetch_add(1, Ordering::Relaxed);
            (Ok(pin), before)
        }
        Err(e) => {
            let there = store
                .iter()
                .any(|db| crate::read_lock!(get_shard(db, &key)).holds(&key, &held));
            (if there { Err(e) } else { Ok(None) }, Some(Err(held)))
        }
    }
}

/// How a read ended, for each connection that waits for it.
/// The key's entry, held: it does not go to disk again until the command that
/// asked for it has run (`demote`: something else holds it). `None` if the key
/// has another value by now.
type Outcome = Result<Option<EntryRef>, Arc<std::io::Error>>;

/// The values read back for a command, held until it has run. Without that the
/// first of many could be on disk again by the time the last is back, and the
/// command would never have them all.
#[derive(Default)]
pub struct Pins {
    /// By where each is, once.
    held: BTreeMap<usize, EntryRef>,
    /// Whether it was looked for what the command needs from disk.
    pub looked: bool,
}

impl Pins {
    pub fn join(&mut self, other: Pins) {
        self.held.extend(other.held);
        self.looked |= other.looked;
    }

    fn hold(&mut self, entry: Option<EntryRef>) {
        if let Some(entry) = entry {
            self.held.entry(entry.id()).or_insert(entry);
        }
    }
}

/// The entries whose values are being read for connections, by where they are
/// (each is held until its value is installed), and the connections that wait.
static READING: Mutex<BTreeMap<usize, Vec<Waiting>>> = Mutex::new(BTreeMap::new());

/// A command that waits for a read, whoever began it.
struct Waiting {
    tell: oneshot::Sender<Outcome>,
    /// Let go of once the read is over.
    place: Option<Place>,
}

/// Takes an entry out of [`READING`] when its read is over, however it ended,
/// and tells those that wait for it.
struct Reading {
    at: usize,
    outcome: Outcome,
    /// Whether the entry is still in [`READING`] for this read: once it is
    /// taken out, the place may be another read's.
    there: bool,
}

impl Reading {
    fn new(at: usize) -> Self {
        Reading {
            at,
            // Of a read that was dropped before its end: never "run again",
            // which could go on for good.
            outcome: Err(Arc::new(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "the read was given up",
            ))),
            there: true,
        }
    }

    /// `held` is let go of once its place is nobody's in [`READING`]: until
    /// then no other entry can be there. (One kept by `clean` may go before. A
    /// command that meets another in its place is told of this read, runs
    /// again, and meets it again.)
    fn ended<T>(mut self, outcome: Outcome, held: T) {
        self.outcome = outcome;
        self.there = false;
        let waiting = READING.lock().remove(&self.at);
        drop(held);
        self.tell(waiting);
    }

    /// With the table free: telling them may run them.
    fn tell(&self, waiting: Option<Vec<Waiting>>) {
        for Waiting { tell, place } in waiting.into_iter().flatten() {
            // Before its place is another's: no more are begun for a command
            // that is not to run.
            if let (Err(_), Some(place)) = (&self.outcome, &place) {
                place.failed.store(true, Ordering::Relaxed);
            }
            drop(place);
            let _ = tell.send(self.outcome.clone());
        }
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        // A read that was dropped before its end.
        if self.there {
            let waiting = READING.lock().remove(&self.at);
            self.tell(waiting);
        }
    }
}

/// The values a command met, on their way: its connection waits for them
/// ([`Reads::done`]) while its thread serves others. Dropped, those that are
/// begun are read all the same: other connections may wait for them.
pub struct Reads {
    waits: Vec<oneshot::Receiver<Outcome>>,
    /// What was read back for the command before.
    pub pins: Pins,
    /// See [`Reads::for_command`].
    pub takes: bool,
    /// And for so many bytes of room under `maxmemory` (`demote::room`), until
    /// then at most.
    pub room: Option<(usize, tokio::time::Instant)>,
}

/// The most values one command has on their way at once. The disk takes a
/// limited number of reads, and refuses more: a command that names a hundred
/// thousand keys leaves room for the others, and is not refused itself.
const COMMAND_READS: usize = 256;

/// Begin to read back what this thread's command met, [`COMMAND_READS`] of them
/// at once. Never waits.
pub fn begin(store: &Store) -> Reads {
    let met = MET.take();
    let mut waits = Vec::with_capacity(met.len());
    if met.len() <= COMMAND_READS {
        for held in met.into_values() {
            let (tell, told) = oneshot::channel();
            waits.push(told);
            begin_one(store, held, tell, None);
        }
    } else {
        let mut asked = Vec::with_capacity(met.len());
        for held in met.into_values() {
            let (tell, told) = oneshot::channel();
            waits.push(told);
            asked.push((held, tell));
        }
        let store = store.clone();
        tokio::spawn(async move {
            let places = Arc::new(Semaphore::new(COMMAND_READS));
            let failed = Arc::new(AtomicBool::new(false));
            for (held, tell) in asked {
                let Ok(permit) = places.clone().acquire_owned().await else {
                    return;
                };
                // One that failed is the command's answer, and comes before
                // these in what it waits for.
                if failed.load(Ordering::Relaxed) {
                    return;
                }
                let place = Place {
                    _permit: permit,
                    failed: Arc::clone(&failed),
                };
                // Those of a connection that was closed are not begun.
                if !tell.is_closed() {
                    begin_one(&store, held, tell, Some(place));
                }
            }
        });
    }
    Reads {
        waits,
        pins: Pins {
            held: BTreeMap::new(),
            looked: true,
        },
        takes: false,
        room: None,
    }
}

/// One of the reads a command may have under way at once.
struct Place {
    _permit: OwnedSemaphorePermit,
    /// Whether one of the command's reads failed.
    failed: Arc<AtomicBool>,
}

/// Begin to read back the value of `held`, and tell `tell` when it is there. Each
/// read is a task of its own, whoever asked first: a connection may be held up by
/// its client, or end, and others wait for the same value. `place` is let go of
/// once it is over, also if another command's read is waited for.
fn begin_one(store: &Store, held: EntryRef, tell: oneshot::Sender<Outcome>, place: Option<Place>) {
    let at = held.id();
    let waiting = Waiting { tell, place };
    match READING.lock().entry(at) {
        std::collections::btree_map::Entry::Occupied(mut others) => {
            others.get_mut().push(waiting);
            return;
        }
        std::collections::btree_map::Entry::Vacant(free) => {
            free.insert(vec![waiting]);
        }
    }
    let reading = Reading::new(at);
    let read = match Read::begin(store, held) {
        Ok(read) => read,
        Err(held) => {
            reading.ended(Ok(None), held);
            return;
        }
    };
    let store = store.clone();
    let long = read.held.disk().is_some_and(|at| at.len > LONG);
    tokio::spawn(async move {
        let Read { held, db, payload } = read;
        let payload = payload.await;
        let put = move || install(&store, held, db, payload);
        // A large value takes a while to build: not on a thread that serves
        // connections. `reading` stays here, and tells those that wait
        // however this ends.
        let put = if long {
            crate::cpus::spawn_blocking(put).await
        } else {
            Ok(put())
        };
        if let Ok((installed, held)) = put {
            reading.ended(installed.map_err(Arc::new), held);
        }
    });
}

/// Nothing to read, and nothing to wait for yet ([`Reads::and_room`]).
pub fn nothing() -> Reads {
    Reads {
        waits: Vec::new(),
        pins: Pins::default(),
        takes: false,
        room: None,
    }
}

impl Reads {
    /// Hold what `cmd` names and is in memory, too: it could go while the rest
    /// is read, and be what the command meets next. In `db`, as the command
    /// would find it.
    pub fn with_the_others(mut self, store: &Store, db: usize, cmd: &[&[u8]]) -> Self {
        let (Some(shards), Some(name)) = (store.get(db), cmd.first()) else {
            return self;
        };
        let name = String::from_utf8_lossy(name).to_ascii_uppercase();
        for pos in crate::keyspec::key_positions(&name, cmd).iter() {
            let held = crate::read_lock!(get_shard(shards, cmd[pos])).get_ref(cmd[pos]);
            self.pins.hold(held.filter(|held| held.disk().is_none()));
        }
        self
    }

    /// Wait for room as well.
    pub fn and_room(mut self, wanted: usize, until: tokio::time::Instant) -> Self {
        self.room = Some((wanted, until));
        self
    }

    /// For a blocking command, which takes an element for a client that is
    /// there to have it: one whose client leaves while its values are read is
    /// not run (as one whose client leaves while it stands in line is not).
    /// Any other runs, as it would have on its arrival.
    pub fn for_command(mut self, cmd: &[&[u8]]) -> Self {
        // Past the group and the consumer, which may have any name.
        let mut options = cmd
            .iter()
            .skip(4)
            .take_while(|arg| !arg.eq_ignore_ascii_case(b"STREAMS"));
        self.takes = matches!(
            cmd[0].to_ascii_uppercase().as_slice(),
            b"BLPOP"
                | b"BRPOP"
                | b"BLMPOP"
                | b"BZPOPMIN"
                | b"BZPOPMAX"
                | b"BZMPOP"
                | b"BLMOVE"
                | b"BLMOVEM"
                | b"BRPOPLPUSH"
                | b"BZMOVE"
        ) || cmd[0].eq_ignore_ascii_case(b"XREADGROUP")
            && options.any(|arg| arg.eq_ignore_ascii_case(b"BLOCK"));
        self
    }

    /// Every value is back, or its key has another. An error if one could not
    /// be read: the command is not to run. What it is to hold while it runs.
    pub async fn done(self) -> std::io::Result<Pins> {
        // The first error is the command's, which is not to run: those not begun
        // by then are not read, and the others come whether this waits or not.
        let mut outcome = Ok(self.pins);
        let some = !self.waits.is_empty();
        for told in self.waits {
            let ended = match told.await {
                Ok(ended) => ended.map_err(|e| std::io::Error::new(e.kind(), e.to_string())),
                Err(_) => Err(std::io::ErrorKind::BrokenPipe.into()),
            };
            outcome = outcome.and_then(|mut pins| {
                pins.hold(ended?);
                Ok(pins)
            });
            if outcome.is_err() {
                break;
            }
        }
        if let Some((wanted, until)) = self.room {
            super::demote::room(wanted, until).await;
        } else if some {
            super::demote::room_after_reading().await;
        }
        outcome
    }
}

/// Whether a value can go to disk. Not a vector set, nor a time series that
/// others feed or are fed by ([`super::demote::is_linked`]).
fn goes_to_disk(value: super::ValueRef<'_>) -> bool {
    match value {
        super::ValueRef::VectorSet(_) => false,
        super::ValueRef::TimeSeries(series) => !super::demote::is_linked(&series.read()),
        _ => true,
    }
}

/// The store tests run on, and all that follows from there being one: the
/// stand-in, or with `KIVIDB_TEST_TIER=disk` in the environment one on disk, in
/// a new directory of the data directory.
#[cfg(any(test, debug_assertions))]
pub fn open_for_test() -> &'static crate::tier::Store {
    let tier = crate::tier::open(|| {
        #[cfg(unix)]
        if std::env::var_os("KIVIDB_TEST_TIER").is_some_and(|tier| tier == "disk") {
            return disk_for_test().expect("a store on disk").into();
        }
        crate::tier::memory::MemoryStore::new(rand::random::<u64>(), u64::MAX).into()
    });
    tier_opened();
    tier
}

/// Where a start keeps the store tests run on: of the same kind, in `dir`.
#[cfg(debug_assertions)]
pub fn place_for_test(dir: std::path::PathBuf) -> crate::tier::store::Place {
    use crate::tier::store::Place;
    #[cfg(unix)]
    if std::env::var_os("KIVIDB_TEST_TIER").is_some_and(|tier| tier == "disk") {
        return Place::Disk(crate::tier::disk::DiskPlace {
            path: dir,
            options: crate::tier::disk::Options::new(4 << 30),
            may_grow: Box::new(|_| true),
        });
    }
    Place::Memory(dir)
}

#[cfg(all(unix, any(test, debug_assertions)))]
fn disk_for_test() -> std::io::Result<crate::tier::disk::DiskStore> {
    use crate::tier::{disk, identity::TierDir};
    let dir = std::path::PathBuf::from(format!("tier-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    disk::DiskStore::new(TierDir::create(&dir)?, disk::Options::new(4 << 30), |_| {
        true
    })
}

/// Put `key`'s value on disk: whether it went. For tests: nothing else
/// writes to the key meanwhile, so that a collection has not changed since
/// it was serialized.
#[cfg(any(test, debug_assertions))]
pub fn demote_for_test(store: &Store, db: usize, key: &[u8]) -> std::io::Result<bool> {
    // A value that was just read back is held for a moment longer than the reply
    // of the command it was read for, and does not go while it is.
    let until = Instant::now() + Duration::from_millis(500);
    loop {
        match demote_once(store, db, key)? {
            Some(gone) => return Ok(gone),
            None if Instant::now() > until => return Ok(false),
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

/// `None` if the key was written meanwhile, or something else holds its value.
#[cfg(any(test, debug_assertions))]
fn demote_once(store: &Store, db: usize, key: &[u8]) -> std::io::Result<Option<bool>> {
    let tier = open_for_test();
    // With the shard locked, the identity is that of the entry's database.
    let (held, identity) = {
        let map = crate::read_lock!(get_shard(&store[db], key));
        (map.get_ref(key), identity_of(db))
    };
    let Some(held) = held else {
        return Ok(Some(false));
    };
    let kind = Kind::of(held.value());
    if held.disk().is_some() || !goes_to_disk(held.value()) {
        return Ok(Some(false));
    }
    // Written anew, whatever is kept of it.
    drop(super::clean::take(held.id()));
    let value: KiviDBValue = held.value().to_value();
    let in_memory = super::demote::document_size(&value);
    let payload = crate::snapshot::record_of(&value)?;
    drop(value);
    let extent = tier.append(Record {
        key_hash: tier.record_hash(key),
        db: identity,
        kind: kind as u8,
        payload: &payload,
    })?;
    let len = payload.len() as u32;
    if let Err(e) = tier.durable(&[extent]).wait() {
        tier.release(extent, len);
        return Err(e);
    }
    let at = OnDisk {
        extent,
        kind,
        len,
        record_of: None,
        due: crate::field_expiry::earliest_of(held.value()),
        in_memory,
    };
    let done = {
        let mut map = crate::write_lock!(get_shard(&store[db], key));
        // Nor has `SWAPDB` put it in another database since.
        (identity_of(db) == identity).then(|| map.demote(held, at))
    };
    let went = matches!(done, Some(Ok(_)));
    if !went {
        tier.release(extent, len);
    }
    Ok(went.then_some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also where no read has to be waited for.
    #[test]
    fn no_value_is_given_after_the_time_is_up() {
        let store = crate::store::new_store(1);
        let text = vec![b'v'; 1000];
        let value = KiviDBValue::String(crate::types::SharedBytes::from(&text[..]));
        crate::write_lock!(get_shard(&store[0], "k")).insert("k", value);
        assert!(demote_for_test(&store, 0, b"k").unwrap());
        let mut keys = Vec::new();
        for entry in crate::read_lock!(get_shard(&store[0], "k")).entries() {
            keys.push(Captured::new(&entry, 0));
        }
        let given = |until: Option<Instant>| {
            let mut given = 0;
            let ended = read_each(&keys, until, |_, _| {
                given += 1;
                Ok(())
            });
            (given, ended.map_err(|e| e.kind()))
        };
        assert_eq!(given(None), (1, Ok(())));
        let past = Instant::now() - Duration::from_millis(1);
        assert_eq!(given(Some(past)), (0, Err(std::io::ErrorKind::TimedOut)));
        // Nor is what was given in time enough, if the last took too long.
        let soon = Instant::now() + Duration::from_millis(300);
        let ended = read_each(&keys, Some(soon), |_, _| {
            std::thread::sleep(Duration::from_millis(400));
            Ok(())
        });
        assert_eq!(ended.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        // A disk that refuses, or fails, is not waited for past it either. Without a
        // bound, the pause that it ends in would be twice as long as all before.
        use crate::tier::store::faults::Faults;
        let tier = open_for_test();
        let ends = |longest: u64| {
            let began = Instant::now();
            let until = began + Duration::from_millis(longest);
            let ended = read_each(&keys, Some(until), |_, _| Ok(()));
            assert_eq!(ended.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
            began.elapsed()
        };
        Faults::refuse(&tier.faults, 1_000_000);
        let took = ends(700);
        Faults::refuse(&tier.faults, 0);
        assert!(took >= Duration::from_millis(700) && took < Duration::from_millis(1200));
        Faults::fail(&tier.faults, 1_000_000);
        ends(120);
        Faults::fail(&tier.faults, 0);
    }
}
