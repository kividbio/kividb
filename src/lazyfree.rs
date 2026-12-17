//! Freeing in the background what takes long to free, as Redis's lazyfree
//! does: a large value `UNLINK` removes, or `SDIFFSTORE`, `SINTERSTORE` and
//! `SUNIONSTORE` replace when no `maxmemory` is set, the keyspace `FLUSHALL
//! ASYNC` and `FLUSHDB ASYNC` remove, the libraries `FUNCTION FLUSH ASYNC`
//! removes.
//!
//! `INFO` reports the count: `lazyfree_pending_objects`, handed over and
//! not yet freed, and `lazyfreed_objects`, freed so far (reset by `CONFIG
//! RESETSTAT`). Monitoring reads them, and the Redis suite checks them
//! (#19). They used to be `0` always, and everything was freed on the thread
//! that removed it, under the shard lock.

use crate::cpus::BuilderExt as _;
use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SendError, Sender, channel};

use crate::types::KiviDBValue;

/// Redis's `LAZYFREE_THRESHOLD`: a value that takes more than this much work
/// to free (see [`effort`]) is freed in the background.
pub const THRESHOLD: u64 = 64;

/// Objects handed to the background thread and not yet freed.
static PENDING: AtomicU64 = AtomicU64::new(0);
/// Objects freed in the background since start, or since `CONFIG RESETSTAT`.
static FREED: AtomicU64 = AtomicU64::new(0);

type Job = (Box<dyn Send>, u64);

/// The thread that frees, started the first time there is something for it.
fn worker() -> &'static Sender<Job> {
    static WORKER: OnceLock<Sender<Job>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        // Should it fail to start, the receiver goes with it and
        // `free_later` frees in place.
        let started = std::thread::Builder::new()
            .name("kividb-lazyfree".into())
            .spawn_released(move || {
                for (what, objects) in rx {
                    // For a test: frees that fall behind. Each one waits
                    // for its `failpoint.lazyfree-held.<n>` file to be
                    // removed, so that what is handed over piles up for
                    // as long as the test likes, however fast the machine
                    // builds what is handed over (a fixed delay for each
                    // free was outrun only when the machine was quick).
                    crate::aof::failpoint("lazyfree-held");
                    drop(what);
                    done(objects);
                }
            });
        if let Err(e) = started {
            crate::log_warn!("lazyfree: could not start the thread, freeing in place: {e}");
        }
        tx
    })
}

/// Counted freed before no longer pending, so whoever sees nothing pending
/// sees all of it freed.
fn done(objects: u64) {
    FREED.fetch_add(objects, Ordering::SeqCst);
    PENDING.fetch_sub(objects, Ordering::SeqCst);
}

/// Free `what`, which holds `objects` objects, on the background thread.
pub fn free_later<T: Send + 'static>(what: T, objects: u64) {
    PENDING.fetch_add(objects, Ordering::SeqCst);
    if let Err(SendError((what, objects))) = worker().send((Box::new(what), objects)) {
        drop(what);
        done(objects);
    }
}

/// `objects` objects a command freed itself, waiting until they were: what a
/// plain `FLUSHALL` or `FLUSHDB` does outside a transaction or a script. Redis
/// runs those as an `ASYNC` flush the client waits for, and counts them.
pub fn record_freed(objects: u64) {
    FREED.fetch_add(objects, Ordering::SeqCst);
}

pub fn pending_objects() -> u64 {
    PENDING.load(Ordering::SeqCst)
}

pub fn freed_objects() -> u64 {
    FREED.load(Ordering::SeqCst)
}

/// `CONFIG RESETSTAT`.
pub fn reset_freed() {
    FREED.store(0, Ordering::SeqCst);
}

thread_local! {
    static QUEUED_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Held while `EXEC` runs a transaction's commands, and while a script's
/// `redis.call` runs one. A client cannot wait in either, so Redis does not
/// make a plain `FLUSHALL` there a background flush it waits for: it frees
/// in place and counts nothing.
pub struct RunningQueued(());

pub fn running_queued() -> RunningQueued {
    QUEUED_DEPTH.with(|d| d.set(d.get() + 1));
    RunningQueued(())
}

impl Drop for RunningQueued {
    fn drop(&mut self) {
        QUEUED_DEPTH.with(|d| d.set(d.get() - 1));
    }
}

/// Whether this thread is running a transaction's commands, or a script's
/// (`running_queued`): inside an `EXEC` or a script, nothing is evicted or
/// refused for memory command by command.
#[inline]
pub fn in_exec() -> bool {
    !flush_counts()
}

/// Whether a plain flush now counts its keys as lazily freed: outside a
/// transaction and a script.
pub fn flush_counts() -> bool {
    QUEUED_DEPTH.with(|d| d.get() == 0)
}

/// How much work freeing `value` is, as Redis's `lazyfreeGetFreeEffort`
/// measures it: the elements of a collection, the nodes of a stream and of
/// its groups' pending lists. A string is one allocation.
pub fn effort(value: &KiviDBValue) -> u64 {
    let n = match value {
        KiviDBValue::String(_) => 1,
        // A quicklist's nodes, as Redis counts them: chunks, or plain
        // elements.
        KiviDBValue::List(list) => list.read().free_effort(),
        // A block of fields is one allocation, as Redis counts a listpack.
        KiviDBValue::Hash(hash) => hash.read().free_effort(),
        // An array counts its elements whether or not they are packed.
        KiviDBValue::Json(json) => match &*json.read() {
            crate::json_tree::Value::Array(items) => items.len(),
            crate::json_tree::Value::Object(fields) => fields.len(),
            _ => 1,
        },
        // An array or a block of members (#297) is one allocation, as
        // Redis counts an intset or a listpack.
        KiviDBValue::Set(set) => set.read().free_effort(),
        // The elements, and the nodes of the set's graph (a node is its key
        // and its links above layer 0).
        KiviDBValue::VectorSet(set) => {
            let set = set.read();
            set.entries.len() + set.graph.get().map_or(0, |g| g.node_slots())
        }
        // A block of entries (#297) is one allocation.
        KiviDBValue::SortedSet(zset) => zset.read().free_effort(),
        KiviDBValue::Stream(stream) => {
            let stream = stream.read();
            // A stream loaded from disk has not recorded its nodes: take them
            // to be of the default `stream-node-max-entries`.
            let nodes = if stream.node_starts.is_empty() {
                stream.entries.len().div_ceil(100)
            } else {
                stream.node_starts.len()
            };
            let groups: usize = stream.groups.values().map(|g| 1 + g.pel.len()).sum();
            nodes + groups
        }
        KiviDBValue::TimeSeries(series) => series.read().samples.len(),
        KiviDBValue::HashEx(hash) => hash.read().fields.free_effort(),
        KiviDBValue::SetEx(set) => {
            let set = set.read();
            set.members.free_effort() + set.expiries.len()
        }
        KiviDBValue::Array(array) => array.read().count() as usize,
        KiviDBValue::Sketch(sketch) => sketch.read().free_effort() as usize,
    };
    n as u64
}

/// Free a value `UNLINK` removed: in the background if that is much work.
pub fn release(value: KiviDBValue) {
    if effort(&value) > THRESHOLD {
        free_later(value, 1);
    }
}

/// Free a value `DEL` removed, as Redis's `lazyfree-lazy-user-del` says:
/// with `yes`, as `UNLINK` frees it; with `no`, the default, before the
/// reply, as Redis does.
///
/// Freeing millions of elements takes a while. It takes no lock, but it
/// used to hold up other connections' commands for as long: every one on
/// the Tokio runtime (#754), the ones of its thread on io_uring (#762). The
/// command's connection frees it once the command is done, out of its gates
/// (a `DEL` of several keys takes the command gate alone), and on a thread of
/// its own on io_uring, before it replies (`deferred::free_weighed`).
#[inline]
pub fn release_deleted(
    blocking: &mut Option<&mut crate::commands::blocking::BlockingCtl>,
    value: KiviDBValue,
) {
    let effort = effort(&value);
    if effort <= THRESHOLD {
        return;
    }
    if lazy_user_del() {
        free_later(value, 1);
    } else {
        crate::deferred::free_weighed(blocking, value, effort);
    }
}

/// `lazyfree-lazy-user-del`. Asked only of a value that is much work to free.
fn lazy_user_del() -> bool {
    crate::commands::server::remembered_config("lazyfree-lazy-user-del")
        .is_some_and(|v| v.eq_ignore_ascii_case("yes"))
}
