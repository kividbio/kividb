use crate::commands::ctx::Ctx;

use crate::commands::memory_layout as layout;
use crate::member_set::MemberSet;
use crate::read_lock;
use crate::resp::write::*;
use crate::store;
use crate::store::ValueRef;
use crate::types::{HashFields, HashInner, ListValues, SortedSetInner, StreamInner};
use parking_lot::RwLock;

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    if name != "MEMORY" {
        return None;
    }
    let cmd = &ctx.cmd;
    if cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'memory' command",
        ));
    }
    let sub = String::from_utf8_lossy(cmd[1]).to_ascii_uppercase();
    match sub.as_str() {
        "USAGE" => memory_usage(ctx),
        "STATS" => Some(memory_stats(ctx)),
        "DOCTOR" => Some(memory_doctor()),
        "PURGE" => Some(memory_purge()),
        "MALLOC-STATS" => Some(memory_malloc_stats()),
        "HELP" => Some(resp_array(
            [
                "MEMORY <subcommand> [<arg> [value] [opt] ...]. Subcommands are:",
                "DOCTOR",
                "    Return memory problems reports.",
                "MALLOC-STATS",
                "    Return internal statistics report from the memory allocator.",
                "PURGE",
                "    Attempt to purge dirty pages for reclamation by the allocator.",
                "STATS",
                "    Return information about the memory usage of the server.",
                "USAGE <key> [SAMPLES <count>]",
                "    Return memory in bytes used by <key> and its value. Nested values are",
                "    sampled up to <count> times (default: 5, 0 means sample all).",
                "HELP",
                "    Print this help.",
            ]
            .iter()
            .map(|line| resp_simple(line))
            .collect(),
        )),
        _ => Some(resp_error(&format!(
            "ERR unknown subcommand '{}'. Try MEMORY HELP.",
            String::from_utf8_lossy(ctx.cmd.get(1).copied().unwrap_or_default())
        ))),
    }
}

/// The size the allocator gives a request of `n` bytes, in jemalloc's
/// classes (Redis's): 8, then steps of 16 to 128, then four to each
/// doubling.
fn size_class(n: usize) -> usize {
    if n <= 8 {
        return 8;
    }
    if n <= 128 {
        return n.div_ceil(16) * 16;
    }
    let step = 1usize << ((usize::BITS - (n - 1).leading_zeros() - 1) - 2);
    n.div_ceil(step) * step
}

fn memory_usage(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;
    if cmd.len() < 3 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'memory|usage' command",
        ));
    }
    let key: &[u8] = cmd[2];

    // `SAMPLES count`, as Redis reads it: how many elements of a collection
    // are looked at, 5 by default; 0 is all of them. It divided by zero for
    // a hash, set or sorted set, and the worker panicked (#151).
    let samples = match &cmd[3..] {
        [] => 5,
        [opt, count] if opt.eq_ignore_ascii_case(b"SAMPLES") => {
            match crate::commands::login::strict_integer(count) {
                None => return Some(resp_error("ERR value is not an integer or out of range")),
                Some(n) if n < 0 => return Some(resp_error("ERR syntax error")),
                Some(0) => usize::MAX,
                Some(n) => n as usize,
            }
        }
        _ => return Some(resp_error("ERR syntax error")),
    };

    let db = &ctx.store[*ctx.selected_db];
    let shard = store::get_shard(db, key);
    let map = read_lock!(shard);

    let value = match map.look(key) {
        Some((v, _)) => v,
        None => return Some(resp_null_bulk()),
    };

    // What the key's entry takes: forty bytes of a table that is, on
    // average, two thirds full. The key's own bytes are inside the entry
    // unless there are more than twenty-four of them (`store::Key`).
    let key_overhead = 64 + if key.len() > 24 { key.len() } else { 0 };

    // For a set or a hash, what its entry takes is counted from the entry
    // itself: its block (header, key, time to live and the value's handle)
    // and its share of the shard's table (`ShardMap::entry_footprint`).
    let entry = || map.entry_footprint(key).unwrap_or(key_overhead);

    let bytes: usize = match value {
        // As Redis 8 counts a string: one object holding its header, the
        // key and the value, as the allocator rounds it. Redis's suite
        // holds it to that (at least the three, at most twice them or 64),
        // which a share of the table's entries does not fit.
        // A long string an APPEND grew counts the room it keeps for the
        // next appends too: memory it holds.
        ValueRef::String(b) => size_class(16 + key.len() + 2 + b.len() + 2) + b.spare(),

        // Its record takes disk, not memory: a string's key is counted as
        // above, with what finds the record for a value.
        ValueRef::OnDisk(disk) if disk.at().kind == crate::store::Kind::String => {
            size_class(16 + key.len() + 4)
        }
        ValueRef::OnDisk(_) => entry(),

        // Chunks of packed elements are counted as allocated, room to spare
        // included.
        ValueRef::List(arc) if arc.read().is_packed() => {
            let inner = arc.read();
            entry()
                + layout::arc_of::<RwLock<ListValues>>()
                + inner.packed_bytes().unwrap_or_default()
        }

        ValueRef::List(arc) => {
            let inner = arc.read();
            let len = inner.len();
            let avg = if len == 0 || samples == 0 {
                0
            } else {
                let sample_n = samples.min(len);
                let step = (len / sample_n).max(1);
                let total: usize = inner
                    .iter()
                    .step_by(step)
                    .take(sample_n)
                    .map(|v| v.len())
                    .sum();
                total / sample_n
            };
            key_overhead + avg * len + 80
        }

        ValueRef::Hash(arc) => {
            let inner = arc.read();
            entry() + layout::arc_of::<RwLock<HashFields>>() + layout::hash_fields(&inner, samples)
        }

        ValueRef::Set(arc) => {
            // Exact in every form, and in O(1), whatever SAMPLES says: an
            // array of integers or a block of members (#297) is one
            // allocation, counted as allocated, room to spare included; the
            // table (#764) counts its groups and its members' entries as it
            // makes them, at their pool class's size.
            entry() + layout::arc_of::<RwLock<MemberSet>>() + arc.read().allocation_size()
        }

        ValueRef::SortedSet(arc) => {
            let inner = arc.read();
            if let Some(block) = inner.packed_bytes() {
                // A block of entries (#297) is one allocation, counted as
                // allocated, room to spare included.
                entry() + layout::arc_of::<RwLock<SortedSetInner>>() + block
            } else {
                // In O(1), whatever SAMPLES says: the table (#875) counts its
                // groups and its members' entries (score and bytes, one
                // pool block each) as it makes them, and the index of
                // their order its nodes (`CountedOrder::heap_bytes`).
                let _ = samples;
                entry() + layout::arc_of::<RwLock<SortedSetInner>>() + inner.allocation_size()
            }
        }

        ValueRef::Stream(arc) => {
            let inner = arc.read();
            // Its entries are counted exactly: a few blocks of packed
            // entries. Its groups are not counted.
            entry() + layout::arc_of::<RwLock<StreamInner>>() + inner.entries.heap_bytes()
        }

        ValueRef::Json(arc) => {
            entry()
                + layout::arc_of::<RwLock<crate::json_tree::Value>>()
                + crate::commands::json::allocated_heap(&arc.read())
        }

        ValueRef::TimeSeries(arc) => {
            let inner = arc.read();
            // Each sample: 8 bytes timestamp + 8 bytes f64
            key_overhead + inner.samples.len() * 16 + 200
        }

        ValueRef::VectorSet(arc) => {
            let inner = arc.read();
            // Counts stored vector bytes, so quantized sets report less.
            let elements = layout::sampled(inner.entries.len(), samples, || {
                inner.entries.iter().map(|(name, entry)| {
                    crate::key_bytes::KeyBytes::heap_bytes_of(name.as_bytes())
                        + entry.vector.as_ref().map_or(0, |v| v.heap_bytes())
                        + entry.attrs.as_ref().map_or(0, |a| a.len())
                })
            });
            // The graph, once the set has one: f32 vectors and links, and
            // each name twice more (the name's heap bytes, sampled).
            let graph = inner.graph.get().map_or(0, |graph| {
                let names = layout::sampled(inner.entries.len(), samples, || {
                    inner.entries.keys().map(|name| name.as_bytes().len())
                });
                graph.bytes(names)
            });
            entry()
                + layout::arc_of::<RwLock<crate::types::VectorSetInner>>()
                + layout::std_hash_map::<crate::key_bytes::KeyBytes, crate::types::VSetEntry>(
                    inner.entries.capacity(),
                )
                + elements
                + graph
        }

        ValueRef::Array(arc) => {
            let inner = arc.read();
            let len = inner.entries.len();
            // Sample values the same way the other collection types do —
            // arrays are sparse, so cost tracks stored elements, not `ARLEN`.
            let avg = if len == 0 || samples == 0 {
                0
            } else {
                let sample_n = samples.min(len);
                let step = (len / sample_n).max(1);
                let total: usize = inner
                    .entries
                    .values()
                    .step_by(step)
                    .take(sample_n)
                    .map(|v| v.len())
                    .sum();
                total / sample_n.max(1)
            };
            // Per entry: 8-byte index key + value bytes + BTreeMap node share.
            key_overhead + len * (8 + avg + 32) + 100
        }

        // What it takes: its structures and its bytes, all of them.
        ValueRef::Sketch(arc) => {
            key_overhead
                + 16
                + std::mem::size_of::<parking_lot::RwLock<crate::sketch::Sketch>>()
                + arc.read().memory_bytes()
        }
        ValueRef::HashEx(arc) => {
            let inner = arc.read();
            let expiring = inner.expiries.len();
            // A field with a time to live has a second copy of its name, as
            // the key of `expiries`, and the hash is on the list of hashes
            // whose fields expire (`field_expiry`): one entry for the hash.
            let names = layout::sampled(expiring, samples, || {
                inner.expiries.keys().map(|name| name.len())
            });
            let watched = if expiring == 0 {
                0
            } else {
                crate::field_expiry::watch_entry_size(key)
            };
            entry()
                + layout::arc_of::<RwLock<HashInner>>()
                + layout::hash_fields(&inner.fields, samples)
                + layout::std_hash_map::<Box<[u8]>, crate::types::FieldDeadline>(
                    inner.expiries.capacity(),
                )
                + names
                + watched
        }
        // A set with member TTLs: its members as a plain set's, and as for a
        // hash's fields, a second copy of the name of each member with a
        // deadline, and one entry on the list `field_expiry` watches.
        ValueRef::SetEx(arc) => {
            let inner = arc.read();
            let expiring = inner.expiries.len();
            let names = layout::sampled(expiring, samples, || {
                inner.expiries.keys().map(|name| name.len())
            });
            let watched = if expiring == 0 {
                0
            } else {
                crate::field_expiry::watch_entry_size(key)
            };
            entry()
                + layout::arc_of::<RwLock<crate::types::SetInner>>()
                + inner.members.allocation_size()
                + layout::std_hash_map::<Box<[u8]>, crate::types::FieldDeadline>(
                    inner.expiries.capacity(),
                )
                + names
                + watched
        }
    };

    Some(resp_integer(bytes as i64))
}

/// Redis's fields, in its order and as its types, then those KiviDB has given
/// since before it had them, named as `INFO memory` names them. What KiviDB
/// does not have (jemalloc's arenas, hash templates, a fork's copies) is 0;
/// the allocator's pages are the process's, as in `INFO memory`.
fn memory_stats(ctx: &Ctx) -> Vec<u8> {
    use crate::commands::handler::effective_resp_for_reply;
    let resp = effective_resp_for_reply(ctx);
    let (rss, _, vsize) = read_proc_status();
    // Allocated, as in `INFO memory`: see `memory_use`.
    let (used, peak) = used_and_peak();

    let rss_human = human_bytes(rss);
    let peak_human = human_bytes(peak);
    let vsize_human = human_bytes(vsize);

    let (frag_ratio, frag_bytes) = fragmentation(rss, used);

    let mut pairs: Vec<Vec<u8>> = Vec::new();
    let startup = startup_used().min(used);
    let dataset = used - startup;
    let keys: usize = ctx
        .store
        .iter()
        .flat_map(|db| db.iter())
        .map(|shard| crate::read_lock!(shard).len())
        .sum();
    let (clients, replicas) = ctx.client_registry.buffer_totals();
    #[cfg(feature = "lua")]
    let (scripts, vms) = {
        use crate::commands::lua;
        let vms = lua::eval_vm_bytes() + lua::functions_vm_bytes();
        (lua::cached_scripts_bytes() as i64, vms as i64)
    };
    #[cfg(not(feature = "lua"))]
    let (scripts, vms) = (0, 0);
    let backlog = crate::memory_use::backlog_allocated();
    let aof = crate::memory_use::queued(crate::memory_use::Queue::Aof);
    let share = |part: usize, whole: usize| match whole {
        0 => 0.0,
        _ => part as f64 / whole as f64 * 100.0,
    };
    enum Field {
        Count(i64),
        Real(f64),
    }
    use Field::{Count, Real};
    for (name, value) in [
        ("peak.allocated", Count(peak as i64)),
        ("total.allocated", Count(used as i64)),
        ("startup.allocated", Count(startup as i64)),
        ("replication.backlog", Count(backlog as i64)),
        ("replica.fullsync.buffer", Count(0)),
        ("clients.slaves", Count(replicas as i64)),
        ("clients.normal", Count(clients as i64)),
        ("clients.normal.shared", Count(0)),
        ("clients.normal.unshared", Count(clients as i64)),
        ("cluster.links", Count(0)),
        ("aof.buffer", Count(aof as i64)),
        ("lua.caches", Count(scripts)),
        ("functions.caches", Count(0)),
        ("script.VMs", Count(vms)),
        ("hash.templates", Count(0)),
        ("overhead.db.hashtable.lut", Count(0)),
        ("overhead.db.hashtable.rehashing", Count(0)),
        ("overhead.total", Count(startup as i64)),
        ("db.dict.rehashing.count", Count(0)),
        ("keys.count", Count(keys as i64)),
        (
            "keys.bytes-per-key",
            Count(dataset.checked_div(keys).unwrap_or(0) as i64),
        ),
        ("dataset.bytes", Count(dataset as i64)),
        ("dataset.percentage", Real(share(dataset, used))),
        ("peak.percentage", Real(share(used, peak))),
        ("allocator.allocated", Count(used as i64)),
        ("allocator.active", Count(rss as i64)),
        ("allocator.resident", Count(rss as i64)),
        ("allocator.muzzy", Count(0)),
        ("allocator-fragmentation.ratio", Real(frag_ratio)),
        ("allocator-fragmentation.bytes", Count(frag_bytes)),
        ("allocator-rss.ratio", Real(1.0)),
        ("allocator-rss.bytes", Count(0)),
        ("rss-overhead.ratio", Real(1.0)),
        ("rss-overhead.bytes", Count(0)),
        ("fragmentation", Real(frag_ratio)),
        ("fragmentation.bytes", Count(frag_bytes)),
    ] {
        pairs.push(resp_bulk_str(name));
        pairs.push(match value {
            Count(n) => resp_integer(n),
            Real(n) if resp >= 3 => resp_double_resp3(n),
            Real(n) => resp_bulk_str(&n.to_string()),
        });
    }
    macro_rules! kv {
        ($k:expr, $v:expr) => {
            pairs.push(resp_bulk_str($k));
            pairs.push(resp_bulk_str(&$v.to_string()));
        };
    }

    kv!("used_memory", used);
    kv!("used_memory_human", human_bytes(used));
    kv!("used_memory_rss", rss);
    kv!("used_memory_rss_human", rss_human);
    kv!("used_memory_peak", peak);
    kv!("used_memory_peak_human", peak_human);
    kv!("used_memory_vsize", vsize);
    kv!("used_memory_vsize_human", vsize_human);
    kv!(
        "used_memory_peak_perc",
        format!(
            "{:.2}%",
            if peak > 0 {
                used as f64 / peak as f64 * 100.0
            } else {
                100.0
            }
        )
    );
    kv!("mem_fragmentation_ratio", format!("{:.4}", frag_ratio));
    kv!("mem_fragmentation_bytes", frag_bytes);
    kv!("allocator_frag_ratio", "1.0");
    kv!("allocator_frag_bytes", "0");
    kv!("allocator_rss_ratio", "1.0");
    kv!("allocator_rss_bytes", "0");
    kv!("rss_overhead_ratio", "1.0");
    kv!("rss_overhead_bytes", "0");
    kv!(
        "active_defrag_running",
        u8::from(crate::compaction::running()).to_string()
    );
    kv!(
        "lazyfree_pending_objects",
        crate::lazyfree::pending_objects().to_string()
    );
    kv!(
        "lazyfreed_objects",
        crate::lazyfree::freed_objects().to_string()
    );

    resp_map_for(resp, pairs)
}

/// High-water mark of observed RSS.
///
/// Linux's `VmPeak` is peak *virtual* address space, not peak resident memory.
/// Reporting it as `used_memory_peak` is wildly misleading — tokio's thread
/// stacks and io_uring's reservations alone put an idle, empty server at
/// `used_memory_peak:1.4G` — and it makes `used_memory_peak_perc` meaningless.
/// Tracking the largest RSS we have actually sampled is the honest analogue of
/// what Redis reports.
static PEAK_RSS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Record `rss` and return the high-water mark including it.
fn observe_peak_rss(rss: usize) -> usize {
    use std::sync::atomic::Ordering;
    PEAK_RSS.fetch_max(rss, Ordering::Relaxed).max(rss)
}

pub(crate) fn read_proc_status() -> (usize, usize, usize) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string("/proc/self/status") {
            let mut rss = 0usize;
            let mut vsize = 0usize;
            for line in content.lines() {
                if let Some(rest) = line.strip_prefix("VmRSS:") {
                    rss = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(0)
                        * 1024;
                } else if let Some(rest) = line.strip_prefix("VmSize:") {
                    vsize = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(0)
                        * 1024;
                }
            }
            return (rss, observe_peak_rss(rss), vsize);
        }
        (0, 0, 0)
    }
    // FreeBSD's `ps` takes the same options and also reports kilobytes.
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    {
        // ps -o rss= -p <pid> returns RSS in kilobytes
        let pid = std::process::id();
        let rss = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0)
            * 1024; // ps reports KB

        let vsize = std::process::Command::new("ps")
            .args(["-o", "vsz=", "-p", &pid.to_string()])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0)
            * 1024;

        // Neither exposes a peak-RSS counter, so the tracked high-water mark
        // is all there is.
        (rss, observe_peak_rss(rss), vsize)
    }
    // Windows has no /proc and no `ps`, so this used to fall through to the
    // catch-all below and report zero. That is not a cosmetic gap: `INFO
    // memory` reported `used_memory:0`, and — worse — `check_memory_limit`
    // compares `used >= limit`, so `maxmemory` was silently unenforced. A dev
    // box would accept `CONFIG SET maxmemory 1` and happily keep writing.
    //
    // `K32GetProcessMemoryInfo` lives in kernel32 on Windows 7+ (the
    // K32-prefixed form specifically, so no psapi.dll import library is
    // needed), which keeps this to a bare `extern` block rather than a new
    // dependency for one call.
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[derive(Default)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }

        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(
                process: isize,
                counters: *mut ProcessMemoryCounters,
                cb: u32,
            ) -> i32;
        }

        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        // SAFETY: `pmc` is a live, correctly-sized, repr(C) allocation and `cb`
        // describes it; the pseudo-handle from GetCurrentProcess needs no
        // closing. A non-zero return means the struct was filled.
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut pmc,
                std::mem::size_of::<ProcessMemoryCounters>() as u32,
            )
        };
        // Working set is the closest analogue to VmRSS, and peak working set is
        // a true peak-resident counter (unlike Linux's VmPeak), so it is used
        // directly. `PagefileUsage` (private commit) stands in for VmSize, but
        // it is NOT comparable the way Linux's is — see `fragmentation`, which
        // declines to derive a ratio from it.
        if ok == 0 {
            (0, 0, 0)
        } else {
            (
                pmc.working_set_size,
                observe_peak_rss(pmc.working_set_size).max(pmc.peak_working_set_size),
                pmc.pagefile_usage,
            )
        }
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd",
        target_os = "windows"
    )))]
    {
        (0, 0, 0)
    }
}

fn human_bytes(bytes: usize) -> String {
    if bytes >= 1 << 30 {
        format!("{:.2}G", bytes as f64 / (1u64 << 30) as f64)
    } else if bytes >= 1 << 20 {
        format!("{:.2}M", bytes as f64 / (1u64 << 20) as f64)
    } else if bytes >= 1 << 10 {
        format!("{:.2}K", bytes as f64 / (1u64 << 10) as f64)
    } else {
        format!("{}B", bytes)
    }
}

pub fn read_proc_status_pub() -> (usize, usize, usize) {
    read_proc_status()
}

/// Redis's `(mem_fragmentation_ratio, mem_fragmentation_bytes)`: what the
/// operating system holds for the process (`rss`) over what it has allocated
/// (`used`, `used_memory`), and the difference (#152). Above 1, memory freed
/// is held in pages that something still uses, or by the allocator.
///
/// It was the virtual size over the RSS: 176 on an empty server and 56 with
/// 100,000 keys, where RSS over `used_memory` was about 1.8, so that
/// `MEMORY DOCTOR` always warned and alerts above 1.5 always fired.
pub(crate) fn fragmentation(rss: usize, used: usize) -> (f64, i64) {
    let ratio = if used > 0 {
        rss as f64 / used as f64
    } else {
        1.0
    };
    (ratio, rss as i64 - used as i64)
}

/// The most `used_memory` has been: Redis's `used_memory_peak` (#152). It
/// was the most RSS seen, and only when `INFO` or `MEMORY` ran.
static PEAK_USED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `used_memory` now, and its peak including now. Sampled every 100 ms (see
/// `stats::spawn_instantaneous_ops_sampler`) and whenever it is read, as
/// Redis samples it in its cron and its commands.
pub(crate) fn used_and_peak() -> (usize, usize) {
    use std::sync::atomic::Ordering;
    let used = crate::memory_use::allocated();
    (used, PEAK_USED.fetch_max(used, Ordering::Relaxed).max(used))
}

/// `used_memory` once the server has started, before any data:
/// `used_memory_startup`.
static STARTUP_USED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The server has started: what it has allocated is its own, not data's.
pub(crate) fn note_startup() {
    let _ = STARTUP_USED.compare_exchange(
        0,
        crate::memory_use::allocated(),
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// See [`STARTUP_USED`].
pub(crate) fn startup_used() -> usize {
    STARTUP_USED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn human_bytes_pub(bytes: usize) -> String {
    human_bytes(bytes)
}

/// As Redis's: nothing to say about an almost empty instance, whose RSS is
/// mostly the program's own; fragmentation above 1.4 that is more than
/// 10 MB; a peak half as large again as now.
fn memory_doctor() -> Vec<u8> {
    let (rss, _, _) = read_proc_status();
    let (used, peak) = used_and_peak();
    let (frag_ratio, frag_bytes) = fragmentation(rss, used);
    resp_bulk_str(doctor_says(
        used,
        peak,
        frag_ratio,
        frag_bytes,
        crate::compaction::enabled(),
        crate::compaction::off_by_panics(),
    ))
}

/// What MEMORY DOCTOR says, given `used_memory`, its peak, the
/// fragmentation, and whether active defrag is on, or turned itself off.
fn doctor_says(
    used: usize,
    peak: usize,
    frag_ratio: f64,
    frag_bytes: i64,
    defrag_on: bool,
    defrag_off_by_panics: bool,
) -> &'static str {
    if used < 5 << 20 {
        "Hi Sam, this instance is empty or is using very little memory, my issues detector \
         can't be used in these conditions."
    } else if frag_ratio > 1.4 && frag_bytes > 10 << 20 && defrag_off_by_panics {
        // Turning it on again is not all there is to say (#370).
        "High fragmentation: RSS fragmentation ratio above 1.4 (the process holds over 40% more \
         than it has allocated). Active defrag turned itself off after passes that kept \
         panicking (the ERROR lines in the log say where); CONFIG SET activedefrag yes turns it \
         back on. MEMORY PURGE gives freed memory back to the system at once."
    } else if frag_ratio > 1.4 && frag_bytes > 10 << 20 && defrag_on {
        // Active defrag is on (the default since 1.2): it told the reader to
        // turn it on (#173).
        "High fragmentation: RSS fragmentation ratio above 1.4 (the process holds over 40% more \
         than it has allocated). Active defrag is on and works through it as the server runs; \
         MEMORY PURGE gives freed memory back to the system at once."
    } else if frag_ratio > 1.4 && frag_bytes > 10 << 20 {
        "High fragmentation: RSS fragmentation ratio above 1.4 (the process holds over 40% more \
         than it has allocated). Consider MEMORY PURGE, or turn on activedefrag."
    } else if peak > used / 2 * 3 {
        "Peak memory: in the past this instance used more than 150% of the memory it is using \
         now. The allocator keeps some of it, which shows as fragmentation."
    } else {
        "Sam, I love your taste in T-shirts, but your memory is just fine."
    }
}

/// Hand free pages back to the OS.
///
/// Freeing a Rust allocation only returns it to the allocator. glibc keeps the
/// pages mapped in its arena free lists until asked, so without this a flush
/// shows up nowhere in RSS (`used_memory_rss`). Used by `MEMORY PURGE`, by
/// flushes big enough to be worth the walk over every arena, and by the thread
/// that gives memory back after a large fall in what is allocated
/// (`give_back`).
pub(crate) fn purge_allocator() {
    #[cfg(target_os = "linux")]
    unsafe {
        libc::malloc_trim(0);
    }
}

fn memory_purge() -> Vec<u8> {
    purge_allocator();
    // mimalloc (the builds with Lua): every worker's heap (`give_back`).
    crate::give_back::hand_back_everywhere();
    resp_simple("OK")
}

fn memory_malloc_stats() -> Vec<u8> {
    // What Redis answers when built without jemalloc, as KiviDB is: it was
    // a fixed piece of XML that looked like statistics (#152).
    resp_bulk_str("Stats not supported for the current allocator")
}

#[cfg(test)]
mod tests {
    use super::size_class;

    #[test]
    fn memory_doctor_says_when_active_defrag_turned_itself_off() {
        let gib = 1 << 30;
        let says = |on, by_panics| super::doctor_says(gib, gib, 1.6, 600 << 20, on, by_panics);
        assert!(says(false, true).contains("turned itself off"));
        assert!(says(false, true).contains("CONFIG SET activedefrag yes"));
        assert!(says(true, false).contains("Active defrag is on"));
        assert!(says(false, false).contains("turn on activedefrag"));
    }

    #[test]
    fn size_classes_are_jemallocs() {
        let classes: Vec<usize> = [1, 8, 9, 17, 128, 129, 160, 161, 256, 257, 1000, 4097]
            .iter()
            .map(|&n| size_class(n))
            .collect();
        assert_eq!(
            classes,
            [8, 8, 16, 32, 128, 160, 160, 192, 256, 320, 1024, 5120]
        );
    }
}
