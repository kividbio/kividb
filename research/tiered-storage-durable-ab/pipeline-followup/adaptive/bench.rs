//! X06: append contracts compared on one storage path.
//!
//! bsync1  B only, one record per write, fdatasync before the append completes.
//! bgroup  B only, up to --group records per write, one fdatasync before any of them completes.
//! bpipe   as bgroup, but a second thread syncs while the next batch is written.
//! badapt  as bpipe, but the appender writes during a sync only while more appends are waiting;
//!         otherwise it waits until its last batch is durable, as bgroup waits for its own sync.
//! ab      A+B, up to --group records per write, completes once written; a root thread
//!         fdatasyncs what was written at each publication (--root-ms).
//!
//! Every contract runs the same root/checkpoint thread (a small checkpoint file written, synced
//! and renamed into place); only under `ab` does it also sync segments. "Append completion" is
//! what a demotion waits for; "durable completion" is when a crash can no longer lose the record.

use ab_harness::store::encode_record;
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const MARKER: &str = ".ab-bench-run";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Contract {
    BSync1,
    BGroup,
    BPipe,
    BAdapt,
    AB,
}

impl Contract {
    fn name(self) -> &'static str {
        match self {
            Contract::BSync1 => "bsync1",
            Contract::BGroup => "bgroup",
            Contract::BPipe => "bpipe",
            Contract::BAdapt => "badapt",
            Contract::AB => "ab",
        }
    }
}

/// Deliberately broken acknowledgement rules, the negative controls for the checks.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fault {
    None,
    /// Also acknowledges batches that arrived while the sync ran.
    AckEarly,
    /// Never syncs odd-numbered segments: the sync goes to the wrong file.
    SkipFile,
    /// Acknowledges every fourth round without syncing.
    AckNoSync,
    /// Retries a failed sync and acknowledges if the retry succeeds (the fsyncgate mistake).
    RetrySync,
    /// Never syncs segments; whatever else syncs the device makes them durable, if anything does.
    NoSync,
    /// Reuses a segment a snapshot still links to.
    ReusePinned,
}

#[derive(Clone)]
struct Cfg {
    dir: PathBuf,
    contract: Contract,
    value: usize,
    producers: usize,
    depth: usize,
    /// Changing load: producers keep schedule[i] appends outstanding in turn, PHASE_NS each; empty = depth.
    schedule: Vec<usize>,
    group: usize,
    queue: usize,
    root_ms: u64,
    warmup: f64,
    duration: f64,
    direct: bool,
    align: usize,
    seg_bytes: u64,
    max_bytes: u64,
    keep: usize,
    prealloc: bool,
    /// Reuse reclaimed segment files, so appends overwrite written space (as WAL recycling does).
    recycle: bool,
    raw: Option<PathBuf>,
    label: String,
    /// A+B only: a flusher syncs segments whenever this much is unsynced (0 = never).
    bg_flush: u64,
    /// A+B only: also flush once the oldest unsynced append is this old (0 = never).
    bg_flush_ms: u64,
    /// Offered load in appends/s across all producers; 0 = closed loop (each producer keeps
    /// `depth` appends outstanding and submits as soon as one completes).
    rate: f64,
    /// Block device whose /sys/class/block/<dev>/stat counters are read over the window.
    diskstat: Option<String>,
    fault: Fault,
    /// bpipe: the most written-but-unsynced bytes the appender may run ahead of the syncer.
    pipe_max_bytes: u64,
    /// One line per acknowledged batch, written before its acknowledgements (crash tests).
    ack_log: Option<PathBuf>,
    /// Hard-links every Nth reclaimed segment, as a snapshot would, to test reuse safety.
    pin_every: u64,
    /// A growing dataset: segments are never reclaimed during the run.
    grow: bool,
    /// Negative controls: stop the process right after the first acknowledgement a fault makes.
    fault_stop: bool,
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const O_DIRECT: i32 = 0o40000;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const O_DIRECT: i32 = 0o200000;
#[cfg(not(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))))]
const O_DIRECT: i32 = 0;

#[cfg(target_os = "linux")]
extern "C" {
    fn fallocate(fd: i32, mode: i32, offset: i64, len: i64) -> i32;
    fn statx(dirfd: i32, path: *const std::ffi::c_char, flags: i32, mask: u32, buf: *mut u8) -> i32;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
    fn mincore(addr: *mut u8, len: usize, vec: *mut u8) -> i32;
    fn sysconf(name: i32) -> i64;
}

/// (memory alignment, file offset alignment) for direct I/O on this file, from statx
/// STATX_DIOALIGN; None if the kernel or filesystem doesn't report it.
#[cfg(target_os = "linux")]
fn dio_align(path: &Path) -> Option<(u32, u32)> {
    use std::os::unix::ffi::OsStrExt;
    const AT_FDCWD: i32 = -100;
    const STATX_DIOALIGN: u32 = 0x2000;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut buf = [0u64; 32];
    // SAFETY: buf is 256 bytes, the size of struct statx.
    if unsafe { statx(AT_FDCWD, c.as_ptr(), 0, STATX_DIOALIGN, buf.as_mut_ptr() as *mut u8) } != 0 {
        return None;
    }
    let b: Vec<u8> = buf.iter().flat_map(|w| w.to_ne_bytes()).collect();
    let field = |off: usize| u32::from_ne_bytes(b[off..off + 4].try_into().unwrap());
    if field(0) & STATX_DIOALIGN == 0 {
        return None;
    }
    Some((field(152), field(156)))
}

#[cfg(not(target_os = "linux"))]
fn dio_align(_: &Path) -> Option<(u32, u32)> {
    None
}

/// Pages of the file held in the page cache, out of all its pages. Direct I/O leaves them out;
/// a filesystem that quietly buffers "direct" writes doesn't.
#[cfg(target_os = "linux")]
fn resident_pages(path: &Path) -> Option<(u64, u64)> {
    use std::os::fd::AsRawFd;
    let f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len() as usize;
    if len == 0 {
        return Some((0, 0));
    }
    // SAFETY: plain libc calls on a descriptor and a mapping this function owns.
    unsafe {
        let page = sysconf(30) as usize; // _SC_PAGESIZE
        let addr = mmap(std::ptr::null_mut(), len, 1, 1, f.as_raw_fd(), 0); // PROT_READ, MAP_SHARED
        if addr as isize == -1 {
            return None;
        }
        let pages = len.div_ceil(page);
        let mut vec = vec![0u8; pages];
        let ok = mincore(addr, len, vec.as_mut_ptr()) == 0;
        munmap(addr, len);
        ok.then(|| (vec.iter().filter(|v| **v & 1 == 1).count() as u64, pages as u64))
    }
}

#[cfg(not(target_os = "linux"))]
fn resident_pages(_: &Path) -> Option<(u64, u64)> {
    None
}

#[cfg(target_os = "macos")]
type Usec = i32;
#[cfg(not(target_os = "macos"))]
type Usec = i64;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Timeval {
    sec: i64,
    usec: Usec,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RUsage {
    utime: Timeval,
    stime: Timeval,
    maxrss: i64,
    rest: [i64; 13],
}

extern "C" {
    fn getrusage(who: i32, usage: *mut RUsage) -> i32;
}

fn rusage() -> RUsage {
    let mut r = RUsage::default();
    // SAFETY: getrusage fills a struct with this layout for RUSAGE_SELF (0).
    unsafe { getrusage(0, &mut r) };
    r
}

fn cpu_us(r: &RUsage) -> f64 {
    let t = |v: Timeval| v.sec as f64 * 1e6 + v.usec as f64;
    t(r.utime) + t(r.stime)
}

/// A zeroed buffer aligned for direct I/O.
struct ABuf {
    ptr: *mut u8,
    layout: Layout,
}

// SAFETY: the buffer is owned and only used by one thread at a time.
unsafe impl Send for ABuf {}

impl ABuf {
    fn new(cap: usize, align: usize) -> ABuf {
        let layout = Layout::from_size_align(cap.max(align), align).expect("bad alignment");
        // SAFETY: layout has a non-zero size.
        let ptr = unsafe { alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "allocation failed");
        ABuf { ptr, layout }
    }

    fn slice(&mut self, len: usize) -> &mut [u8] {
        assert!(len <= self.layout.size());
        // SAFETY: ptr is valid for layout.size() bytes and exclusively borrowed.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, len) }
    }
}

impl Drop for ABuf {
    fn drop(&mut self) {
        // SAFETY: allocated in `new` with this layout.
        unsafe { dealloc(self.ptr, self.layout) }
    }
}

fn round_up(n: usize, a: usize) -> usize {
    n.div_ceil(a) * a
}

struct Seg {
    id: u64,
    file: Arc<File>,
    written: u64,
    synced: u64,
    dir_synced: bool,
    closed: bool,
}

struct Shared {
    segs: Mutex<Vec<Seg>>,
    written_lsn: AtomicU64,
    durable_lsn: AtomicU64,
    stop: AtomicBool,
    appender_done: AtomicBool,
    submitted: AtomicU64,
    acked: AtomicU64,
    truncated: AtomicBool,
    created: Mutex<Vec<PathBuf>>,
    pool: Mutex<Vec<PathBuf>>,
    poisoned: AtomicBool,
    failure: Mutex<String>,
    batches: Mutex<Vec<BatchEv>>,
    recycle_skipped: AtomicU64,
    recycle_misses: AtomicU64,
    /// When the first write or sync failed.
    failed_at: Mutex<Option<Instant>>,
    reclaim_log: Mutex<Option<File>>,
    pins: Mutex<Vec<(PathBuf, u64)>>,
    /// Completion time of the oldest unsynced append, or 0; written under `segs`.
    oldest_unsynced_ns: AtomicU64,
    age_flushes: AtomicU64,
    /// badapt: the syncer signals here after each round's acknowledgements.
    round_lock: Mutex<()>,
    round_cv: Condvar,
}

struct Req {
    producer: usize,
    rec: Vec<u8>,
    payload: usize,
}

#[derive(Clone, Copy)]
struct SyncEv {
    start: u64,
    end: u64,
    bytes: u64,
    /// Segment id synced; 0 for anything else.
    seg: u64,
}

/// One acknowledged batch of a B contract.
#[derive(Clone, Copy)]
struct BatchEv {
    seg: u64,
    off: u64,
    len: u64,
    records: u64,
    written_ns: u64,
    acked_ns: u64,
    hash: u64,
}

struct AckLog(Option<File>);

impl AckLog {
    fn open(cfg: &Cfg) -> Self {
        AckLog(cfg.ack_log.as_ref().map(|p| OpenOptions::new().create(true).append(true).open(p).expect("opening --ack-log")))
    }

    fn log(&mut self, b: &BatchEv) {
        if let Some(f) = &mut self.0 {
            f.write_all(format!("{} {} {} {} {:016x}\n", b.seg, b.off, b.len, b.records, b.hash).as_bytes()).expect("writing --ack-log");
        }
    }
}

/// Records acknowledged with no sync of their segment between their write and the acknowledgement.
fn uncovered_acks(batches: &[BatchEv], syncs: &[SyncEv], failed_ns: u64) -> u64 {
    let mut by_seg: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
    for e in syncs.iter().filter(|e| e.seg != 0) {
        by_seg.entry(e.seg).or_default().push((e.start, e.end));
    }
    for v in by_seg.values_mut() {
        v.sort_unstable();
    }
    let covered = |b: &BatchEv| {
        by_seg.get(&b.seg).is_some_and(|v| {
            let i = v.partition_point(|e| e.0 < b.written_ns);
            v[i..].iter().take_while(|e| e.0 <= b.acked_ns).any(|e| e.1 <= b.acked_ns)
        })
    };
    // After a failed sync, a later success proves nothing (fsyncgate): later acknowledgements don't count.
    batches.iter().filter(|b| b.acked_ns > failed_ns || !covered(b)).map(|b| b.records).sum()
}

fn round_done(sh: &Shared) {
    let _held = sh.round_lock.lock().unwrap();
    sh.round_cv.notify_all();
}

fn note_failure(sh: &Shared) {
    sh.failed_at.lock().unwrap().get_or_insert_with(Instant::now);
}

/// Stops the process after a fault's acknowledgement, so a crash test cuts power there.
fn stop_here(cfg: &Cfg) {
    if cfg.fault_stop {
        extern "C" {
            fn raise(sig: i32) -> i32;
        }
        const SIGSTOP: i32 = 19;
        // SAFETY: raise() with a valid signal number; SIGSTOP is 19 on Linux x86-64 and aarch64.
        unsafe { raise(SIGSTOP) };
    }
}

/// Stops the run after a failed write or sync; nothing is acknowledged afterwards.
fn poison(sh: &Shared, what: &str, e: std::io::Error) {
    note_failure(sh);
    let mut f = sh.failure.lock().unwrap();
    if f.is_empty() {
        *f = format!("{what}: {e}");
    }
    sh.poisoned.store(true, Ordering::Release);
    sh.stop.store(true, Ordering::Release);
}

#[derive(Clone, Copy)]
struct RootEv {
    start: u64,
    end: u64,
    snap: u64,
    bytes: u64,
}

fn open_seg(cfg: &Cfg, path: &Path) -> std::io::Result<File> {
    open_file(cfg, path, true)
}

fn open_file(cfg: &Cfg, path: &Path, create: bool) -> std::io::Result<File> {
    let mut o = OpenOptions::new();
    o.read(true).write(true).create_new(create);
    if cfg.direct {
        o.custom_flags(O_DIRECT);
    }
    o.open(path)
}

/// Every fsync and fdatasync the bench makes, from any thread.
static SYNC_CALLS: AtomicU64 = AtomicU64::new(0);

fn fdatasync(f: &File) -> std::io::Result<()> {
    SYNC_CALLS.fetch_add(1, Ordering::Relaxed);
    f.sync_data()
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    SYNC_CALLS.fetch_add(1, Ordering::Relaxed);
    File::open(dir)?.sync_all()
}

fn new_segment(cfg: &Cfg, sh: &Shared, id: u64) -> std::io::Result<Seg> {
    let path = cfg.dir.join(format!("seg-{id:08}.dat"));
    let reused = if cfg.recycle { sh.pool.lock().unwrap().pop() } else { None };
    let file = match &reused {
        Some(old) => {
            fs::rename(old, &path)?;
            open_file(cfg, &path, false)?
        }
        None => {
            if cfg.recycle {
                sh.recycle_misses.fetch_add(1, Ordering::Relaxed);
            }
            open_seg(cfg, &path)?
        }
    };
    sh.created.lock().unwrap().push(path);
    #[cfg(target_os = "linux")]
    if (cfg.prealloc || cfg.recycle) && reused.is_none() {
        use std::os::fd::AsRawFd;
        // SAFETY: fallocate on a descriptor this File owns.
        if unsafe { fallocate(file.as_raw_fd(), 0, 0, cfg.seg_bytes as i64) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    let mut hdr = ABuf::new(cfg.align, cfg.align);
    let h = hdr.slice(cfg.align);
    h[0..4].copy_from_slice(b"KSEG");
    h[4..12].copy_from_slice(&id.to_le_bytes());
    file.write_all_at(h, 0)?;
    let mut seg = Seg { id, file: Arc::new(file), written: cfg.align as u64, synced: 0, dir_synced: false, closed: false };
    if cfg.contract != Contract::AB {
        fdatasync(&seg.file)?;
        sync_dir(&cfg.dir)?;
        seg.synced = seg.written;
        seg.dir_synced = true;
    }
    Ok(seg)
}

/// Fills the reuse pool with written segment files before the run starts.
fn preseed_pool(cfg: &Cfg, sh: &Shared) -> u64 {
    let chunk = 1 << 20;
    let mut zeros = ABuf::new(chunk, cfg.align);
    zeros.slice(chunk).fill(0);
    let mut bytes = 0;
    // Room for A+B at full rate between two reclaims, so reuse never falls back.
    for i in 0..cfg.keep + 24 {
        let path = cfg.dir.join(format!("seg-pre-{i:04}.dat"));
        let file = open_seg(cfg, &path).expect("creating a pool file");
        let mut off = 0;
        while off < cfg.seg_bytes {
            file.write_all_at(zeros.slice(chunk), off).expect("writing a pool file");
            off += chunk as u64;
        }
        fdatasync(&file).expect("syncing a pool file");
        bytes += off;
        sh.created.lock().unwrap().push(path.clone());
        sh.pool.lock().unwrap().push(path);
    }
    sync_dir(&cfg.dir).expect("syncing the run directory");
    bytes
}

/// After a crash, checks that every batch the ack log names reads back intact.
fn verify(dir: &Path, log: &Path) {
    let text = fs::read_to_string(log).expect("reading the ack log");
    let reclaimed: std::collections::HashSet<u64> =
        fs::read_to_string(log.with_extension("reclaimed")).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect();
    let (mut checked, mut bad, mut missing, mut skipped) = (0u64, 0u64, 0u64, 0u64);
    let mut first_bad = String::new();
    let mut files: HashMap<u64, Option<File>> = HashMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        // A line cut short when the writer was stopped names nothing.
        if f.len() != 5 {
            continue;
        }
        let (Ok(seg), Ok(off), Ok(len), Ok(hash)) = (f[0].parse::<u64>(), f[1].parse::<u64>(), f[2].parse::<usize>(), u64::from_str_radix(f[4], 16)) else {
            continue;
        };
        if reclaimed.contains(&seg) {
            skipped += 1;
            continue;
        }
        checked += 1;
        let file = files.entry(seg).or_insert_with(|| File::open(dir.join(format!("seg-{seg:08}.dat"))).ok());
        let ok = match file {
            None => {
                missing += 1;
                false
            }
            Some(file) => {
                let mut b = vec![0u8; len];
                file.read_exact_at(&mut b, off).is_ok() && fnv64(&b) == hash
            }
        };
        if !ok {
            bad += 1;
            if first_bad.is_empty() {
                first_bad = line.to_string();
            }
        }
    }
    println!("{{\"checked_batches\":{checked},\"bad_batches\":{bad},\"missing_segment_files\":{missing},\"skipped_reclaimed\":{skipped},\"first_bad\":\"{first_bad}\"}}");
    std::process::exit(if bad == 0 && checked > 0 { 0 } else { 3 });
}

// Not CRC32C: over records ending in their own CRC32C it is constant.
fn fnv64(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn file_hash(path: &Path) -> u64 {
    fnv64(&fs::read(path).unwrap_or_default())
}

/// Deletes the oldest closed segments that are fully durable, keeping `keep` of them.
fn reclaim(cfg: &Cfg, sh: &Shared) {
    if cfg.grow {
        return;
    }
    let mut segs = sh.segs.lock().unwrap();
    let closed_durable: Vec<u64> = segs.iter().filter(|s| s.closed && s.synced >= s.written && s.dir_synced).map(|s| s.id).collect();
    if closed_durable.len() <= cfg.keep {
        return;
    }
    let victims: Vec<u64> = closed_durable[..closed_durable.len() - cfg.keep].to_vec();
    segs.retain(|s| !victims.contains(&s.id));
    drop(segs);
    for id in victims {
        let path = cfg.dir.join(format!("seg-{id:08}.dat"));
        // Logged before the file goes, so a crash check never expects a reclaimed segment.
        if let Some(f) = sh.reclaim_log.lock().unwrap().as_mut() {
            f.write_all(format!("{id}\n").as_bytes()).expect("writing the reclaim log");
        }
        if cfg.pin_every > 0 && id % cfg.pin_every == 0 {
            let pin = cfg.dir.join(format!("snap-{id:08}.dat"));
            if fs::hard_link(&path, &pin).is_ok() {
                let hash = file_hash(&pin);
                sh.created.lock().unwrap().push(pin.clone());
                sh.pins.lock().unwrap().push((pin, hash));
            }
        }
        if cfg.recycle {
            // Rename first, then check links: a file a snapshot still links is never overwritten.
            // Named seg-* so run.sh cleans it up after a crash.
            let pooled = cfg.dir.join(format!("seg-pool-{id:08}.dat"));
            if fs::rename(&path, &pooled).is_err() {
                continue;
            }
            let shared = fs::metadata(&pooled).map(|m| m.nlink() > 1).unwrap_or(true);
            if shared && cfg.fault != Fault::ReusePinned {
                sh.recycle_skipped.fetch_add(1, Ordering::Relaxed);
                let _ = fs::remove_file(pooled);
            } else {
                sh.created.lock().unwrap().push(pooled.clone());
                sh.pool.lock().unwrap().push(pooled);
            }
        } else {
            let _ = fs::remove_file(path);
        }
    }
}

/// A batch written by the appender and waiting for the syncer (bpipe).
struct Pending {
    seg: u64,
    file: Arc<File>,
    end: u64,
    lsn: u64,
    len: u64,
    written_ns: u64,
    hash: u64,
    producers: Vec<usize>,
}

/// Syncs whatever the appender has written since the last round, then acknowledges it.
fn syncer(cfg: Cfg, sh: Arc<Shared>, rx: mpsc::Receiver<Pending>, acks: Vec<Sender<u64>>, t0: Instant) -> Vec<SyncEv> {
    let ns = |t: Instant| t.duration_since(t0).as_nanos() as u64;
    let mut syncs = Vec::new();
    let mut log = AckLog::open(&cfg);
    let mut round = 0u64;
    let mut failed_round: Option<u64> = None;
    while let Ok(first) = rx.recv() {
        let mut items = vec![first];
        items.extend(rx.try_iter());
        if sh.poisoned.load(Ordering::Acquire) {
            // Drained unacknowledged, so the appender never blocks on a full pipe.
            continue;
        }
        round += 1;
        let mut files: Vec<(u64, Arc<File>, u64, u64)> = Vec::new();
        for p in &items {
            match files.iter_mut().find(|f| f.0 == p.seg) {
                Some(f) => {
                    f.2 += p.len;
                    f.3 = f.3.max(p.end);
                }
                None => files.push((p.seg, p.file.clone(), p.len, p.end)),
            }
        }
        let skip_sync = cfg.fault == Fault::NoSync || (cfg.fault == Fault::AckNoSync && round % 4 == 0);
        // The round after a retried failure acknowledges batches written while the failing flush was pending.
        let mut faulted = skip_sync || failed_round.is_some_and(|r| round > r);
        let mut round_s0: Vec<(u64, u64)> = Vec::new();
        let mut failed = None;
        for (seg, file, bytes, _) in &files {
            if skip_sync || (cfg.fault == Fault::SkipFile && seg % 2 == 1) {
                faulted = true;
                continue;
            }
            let s0 = Instant::now();
            let mut r = fdatasync(file);
            if let (Err(e), Fault::RetrySync) = (&r, cfg.fault) {
                note_failure(&sh);
                failed_round.get_or_insert(round);
                eprintln!("retrysync: sync of segment {seg} failed ({e}); retrying");
                r = fdatasync(file);
                eprintln!("retrysync: retry {}", if r.is_ok() { "succeeded; acknowledging anyway" } else { "failed too" });
            }
            if let Err(e) = r {
                failed = Some(e);
                break;
            }
            round_s0.push((*seg, ns(s0)));
            syncs.push(SyncEv { start: ns(s0), end: ns(Instant::now()), bytes: *bytes, seg: *seg });
        }
        if let Some(e) = failed {
            poison(&sh, "sync", e);
            if cfg.contract == Contract::BAdapt {
                round_done(&sh);
            }
            continue;
        }
        {
            let mut segs = sh.segs.lock().unwrap();
            for (seg, _, _, end) in &files {
                if let Some(s) = segs.iter_mut().find(|s| s.id == *seg) {
                    s.synced = s.synced.max(*end);
                }
            }
        }
        if cfg.fault == Fault::AckEarly {
            let before = items.len();
            items.extend(rx.try_iter());
            // Stop only at a real violation: a batch written after its segment's sync began.
            faulted |= items[before..].iter().any(|p| round_s0.iter().any(|(seg, s0)| *seg == p.seg && p.written_ns > *s0));
        }
        if sh.poisoned.load(Ordering::Acquire) {
            continue;
        }
        sh.durable_lsn.fetch_max(items.iter().map(|p| p.lsn).max().unwrap(), Ordering::AcqRel);
        let acked_ns = ns(Instant::now());
        let mut done = sh.batches.lock().unwrap();
        for p in &items {
            let b = BatchEv { seg: p.seg, off: p.end - p.len, len: p.len, records: p.producers.len() as u64, written_ns: p.written_ns, acked_ns, hash: p.hash };
            log.log(&b);
            done.push(b);
            for &producer in &p.producers {
                sh.acked.fetch_add(1, Ordering::Relaxed);
                let _ = acks[producer].send(p.lsn);
            }
        }
        drop(done);
        if cfg.contract == Contract::BAdapt {
            round_done(&sh);
        }
        if faulted {
            stop_here(&cfg);
        }
    }
    syncs
}

struct AppOut {
    syncs: Vec<SyncEv>,
    /// (completion time, records) per batch.
    batch_ev: Vec<(u64, u64)>,
    /// badapt: (decision time, waited for the round, ns waited) per batch.
    adapt: Vec<(u64, bool, u64)>,
    bytes_written: u64,
    record_bytes: u64,
    payload: u64,
    batches: u64,
    segments: u64,
}

fn appender(cfg: Cfg, sh: Arc<Shared>, rx: mpsc::Receiver<Req>, acks: Vec<Sender<u64>>, t0: Instant) -> AppOut {
    let group = if cfg.contract == Contract::BSync1 { 1 } else { cfg.group };
    let rec_max = round_up(ab_harness::store::encode_record(0, &vec![0u8; cfg.value]).0.len(), 512);
    let cap = round_up(rec_max * group, cfg.align);
    let mut buf = ABuf::new(cap, cfg.align);
    let mut syncs = Vec::new();
    let mut batch_ev = Vec::new();
    // Under bpipe the syncer acknowledges, and logs.
    let mut log = if matches!(cfg.contract, Contract::BPipe | Contract::BAdapt) { AckLog(None) } else { AckLog::open(&cfg) };
    let (mut bytes_written, mut payload, mut batches, mut record_bytes) = (0u64, 0u64, 0u64, 0u64);
    let mut next_id = 1u64;
    let mut batches_since_sync = 0u64;
    let mut faulted = false;
    let mut active: Option<u64> = None;
    let ns = |t: Instant| t.duration_since(t0).as_nanos() as u64;
    let pipe_batches = (cfg.pipe_max_bytes / cap as u64).max(1) as usize;
    let mut carry: Option<Req> = None;
    let mut adapt = Vec::with_capacity(if cfg.contract == Contract::BAdapt { 1 << 20 } else { 0 });
    let pipe = matches!(cfg.contract, Contract::BPipe | Contract::BAdapt).then(|| {
        let (ptx, prx) = mpsc::sync_channel::<Pending>(pipe_batches);
        let (cfg, sh, acks) = (cfg.clone(), sh.clone(), acks.clone());
        (ptx, std::thread::spawn(move || syncer(cfg, sh, prx, acks, t0)))
    });
    loop {
        if sh.poisoned.load(Ordering::Acquire) {
            break;
        }
        let next = match carry.take() {
            Some(r) => Ok(r),
            None => rx.recv_timeout(Duration::from_millis(5)),
        };
        let first = match next {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => {
                if sh.stop.load(Ordering::Acquire) {
                    break;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let mut batch = vec![first];
        while batch.len() < group {
            match rx.try_recv() {
                Ok(r) => batch.push(r),
                Err(_) => break,
            }
        }
        let total: usize = batch.iter().map(|r| r.rec.len()).sum();
        let len = round_up(total, cfg.align);

        let need_new = match active {
            Some(id) => {
                let segs = sh.segs.lock().unwrap();
                segs.iter().find(|s| s.id == id).unwrap().written + len as u64 > cfg.seg_bytes
            }
            None => true,
        };
        if need_new {
            let seg = match new_segment(&cfg, &sh, next_id) {
                Ok(seg) => seg,
                Err(e) => {
                    poison(&sh, "segment", e);
                    break;
                }
            };
            let mut segs = sh.segs.lock().unwrap();
            if let Some(id) = active {
                segs.iter_mut().find(|s| s.id == id).unwrap().closed = true;
            }
            segs.push(seg);
            drop(segs);
            active = Some(next_id);
            next_id += 1;
            reclaim(&cfg, &sh);
        }
        let id = active.unwrap();
        let (file, off) = {
            let segs = sh.segs.lock().unwrap();
            let s = segs.iter().find(|s| s.id == id).unwrap();
            (s.file.clone(), s.written)
        };

        let b = buf.slice(len);
        let mut pos = 0;
        for r in &batch {
            b[pos..pos + r.rec.len()].copy_from_slice(&r.rec);
            pos += r.rec.len();
        }
        b[pos..].fill(0);
        if let Err(e) = file.write_all_at(b, off) {
            poison(&sh, "write", e);
            break;
        }
        let written_ns = ns(Instant::now());
        let hash = if cfg.ack_log.is_some() { fnv64(b) } else { 0 };
        let lsn = {
            let mut segs = sh.segs.lock().unwrap();
            segs.iter_mut().find(|s| s.id == id).unwrap().written += len as u64;
            if cfg.contract == Contract::AB && sh.oldest_unsynced_ns.load(Ordering::Acquire) == 0 {
                sh.oldest_unsynced_ns.store(ns(Instant::now()).max(1), Ordering::Release);
            }
            sh.written_lsn.fetch_add(len as u64, Ordering::AcqRel) + len as u64
        };
        if let Some((ptx, _)) = &pipe {
            let end = off + len as u64;
            let producers = batch.iter().map(|r| r.producer).collect();
            let p = Pending { seg: id, file: file.clone(), end, lsn, len: len as u64, written_ns, hash, producers };
            if ptx.send(p).is_err() {
                break;
            }
            if cfg.contract == Contract::BAdapt {
                // Write the next batch during this sync only if appends are already waiting; otherwise
                // let them gather until this batch is durable, as bgroup lets them gather during its sync.
                let t = Instant::now();
                match rx.try_recv() {
                    Ok(r) => {
                        carry = Some(r);
                        adapt.push((ns(t), false, 0));
                    }
                    Err(_) => {
                        let mut held = sh.round_lock.lock().unwrap();
                        while sh.durable_lsn.load(Ordering::Acquire) < lsn
                            && !sh.poisoned.load(Ordering::Acquire)
                            && !sh.stop.load(Ordering::Acquire)
                        {
                            held = sh.round_cv.wait_timeout(held, Duration::from_millis(1)).unwrap().0;
                        }
                        drop(held);
                        adapt.push((ns(t), true, ns(Instant::now()) - ns(t)));
                    }
                }
            }
        } else if cfg.contract != Contract::AB {
            batches_since_sync += 1;
            let skip_sync = cfg.fault == Fault::NoSync || (cfg.fault == Fault::AckNoSync && batches_since_sync % 4 == 0);
            faulted = skip_sync;
            if !skip_sync {
                let s0 = Instant::now();
                let mut r = fdatasync(&file);
                if r.is_err() && cfg.fault == Fault::RetrySync {
                    note_failure(&sh);
                    faulted = true;
                    r = fdatasync(&file);
                }
                if let Err(e) = r {
                    poison(&sh, "sync", e);
                    break;
                }
                syncs.push(SyncEv { start: ns(s0), end: ns(Instant::now()), bytes: len as u64, seg: id });
            }
            if sh.poisoned.load(Ordering::Acquire) {
                break;
            }
            let mut segs = sh.segs.lock().unwrap();
            let s = segs.iter_mut().find(|s| s.id == id).unwrap();
            s.synced = s.written;
            sh.durable_lsn.store(lsn, Ordering::Release);
        }
        bytes_written += len as u64;
        record_bytes += total as u64;
        batches += 1;
        batch_ev.push((ns(Instant::now()), batch.len() as u64));
        if pipe.is_none() && cfg.contract != Contract::AB {
            let b = BatchEv { seg: id, off, len: len as u64, records: batch.len() as u64, written_ns, acked_ns: ns(Instant::now()), hash };
            log.log(&b);
            sh.batches.lock().unwrap().push(b);
        }
        for r in &batch {
            payload += r.payload as u64;
            if pipe.is_none() {
                sh.acked.fetch_add(1, Ordering::Relaxed);
                let _ = acks[r.producer].send(lsn);
            }
        }
        if faulted {
            faulted = false;
            stop_here(&cfg);
        }
        if bytes_written > cfg.max_bytes {
            sh.truncated.store(true, Ordering::Release);
            sh.stop.store(true, Ordering::Release);
        }
    }
    if let Some((ptx, handle)) = pipe {
        drop(ptx);
        syncs.extend(handle.join().unwrap());
    }
    sh.appender_done.store(true, Ordering::Release);
    AppOut { syncs, batch_ev, adapt, bytes_written, record_bytes, payload, batches, segments: next_id - 1 }
}

/// Syncs (A+B only) everything written so far; returns the covered LSN and the bytes synced.
fn sync_segments(cfg: &Cfg, sh: &Shared, t0: Instant, syncs: &mut Vec<SyncEv>) -> (u64, u64) {
    let ns = |t: Instant| t.duration_since(t0).as_nanos() as u64;
    let (snap, snap_t, todo, dir_dirty) = {
        let segs = sh.segs.lock().unwrap();
        let snap = sh.written_lsn.load(Ordering::Acquire);
        let snap_t = ns(Instant::now()).max(1);
        let todo: Vec<(u64, Arc<File>, u64, u64)> = segs
            .iter()
            .filter(|s| cfg.contract == Contract::AB && s.written > s.synced)
            .map(|s| (s.id, s.file.clone(), s.written, s.synced))
            .collect();
        let dir_dirty: Vec<u64> = segs.iter().filter(|s| !s.dir_synced).map(|s| s.id).collect();
        (snap, snap_t, todo, dir_dirty)
    };
    let mut bytes = 0;
    for (id, f, w, s) in &todo {
        let s0 = Instant::now();
        if let Err(e) = fdatasync(f) {
            poison(sh, "root sync", e);
            return (0, 0);
        }
        syncs.push(SyncEv { start: ns(s0), end: ns(Instant::now()), bytes: w - s, seg: *id });
        bytes += w - s;
    }
    if !dir_dirty.is_empty() {
        if let Err(e) = sync_dir(&cfg.dir) {
            poison(sh, "directory sync", e);
            return (0, 0);
        }
    }
    let mut segs = sh.segs.lock().unwrap();
    for s in segs.iter_mut() {
        if let Some((_, _, w, _)) = todo.iter().find(|(id, ..)| *id == s.id) {
            s.synced = s.synced.max(*w);
        }
        if dir_dirty.contains(&s.id) {
            s.dir_synced = true;
        }
    }
    if cfg.contract == Contract::AB {
        let durable = sh.durable_lsn.fetch_max(snap, Ordering::AcqRel).max(snap);
        let left = if sh.written_lsn.load(Ordering::Acquire) > durable { snap_t } else { 0 };
        sh.oldest_unsynced_ns.store(left, Ordering::Release);
    }
    drop(segs);
    (snap, bytes)
}

fn publish_root(cfg: &Cfg, sh: &Shared, t0: Instant, syncs: &mut Vec<SyncEv>) -> RootEv {
    let ns = |t: Instant| t.duration_since(t0).as_nanos() as u64;
    let start = Instant::now();
    let (snap, bytes) = sync_segments(cfg, sh, t0, syncs);
    // The engine's own checkpoint publication, the same under every contract.
    let publish = || -> std::io::Result<()> {
        let tmp = cfg.dir.join("ckpt.tmp");
        let mut f = File::create(&tmp)?;
        f.write_all(&[7u8; 4096])?;
        fdatasync(&f)?;
        fs::rename(&tmp, cfg.dir.join("ckpt"))?;
        sync_dir(&cfg.dir)
    };
    match publish() {
        Ok(()) => reclaim(cfg, sh),
        Err(e) => poison(sh, "checkpoint", e),
    }
    RootEv { start: ns(start), end: ns(Instant::now()), snap, bytes }
}

fn flusher(cfg: Cfg, sh: Arc<Shared>, t0: Instant) -> (Vec<RootEv>, Vec<SyncEv>) {
    let mut flushes = Vec::new();
    let mut syncs = Vec::new();
    if cfg.contract != Contract::AB || (cfg.bg_flush == 0 && cfg.bg_flush_ms == 0) {
        return (flushes, syncs);
    }
    while !sh.appender_done.load(Ordering::Acquire) {
        let unsynced = sh.written_lsn.load(Ordering::Acquire).saturating_sub(sh.durable_lsn.load(Ordering::Acquire));
        let by_size = cfg.bg_flush > 0 && unsynced >= cfg.bg_flush;
        let oldest = sh.oldest_unsynced_ns.load(Ordering::Acquire);
        let by_age = cfg.bg_flush_ms > 0 && oldest != 0 && (t0.elapsed().as_nanos() as u64).saturating_sub(oldest) >= cfg.bg_flush_ms * 1_000_000;
        if !by_size && !by_age {
            std::thread::sleep(Duration::from_micros(200));
            continue;
        }
        if !by_size {
            sh.age_flushes.fetch_add(1, Ordering::Relaxed);
        }
        let start = t0.elapsed().as_nanos() as u64;
        let (snap, bytes) = sync_segments(&cfg, &sh, t0, &mut syncs);
        flushes.push(RootEv { start, end: t0.elapsed().as_nanos() as u64, snap, bytes });
    }
    (flushes, syncs)
}

fn root_thread(cfg: Cfg, sh: Arc<Shared>, t0: Instant) -> (Vec<RootEv>, Vec<SyncEv>) {
    let mut roots = Vec::new();
    let mut syncs = Vec::new();
    if cfg.root_ms == 0 {
        return (roots, syncs);
    }
    let period = Duration::from_millis(cfg.root_ms);
    let mut next = Instant::now() + period;
    loop {
        while Instant::now() < next {
            if sh.appender_done.load(Ordering::Acquire) {
                return (roots, syncs);
            }
            std::thread::sleep(Duration::from_millis(1).min(next.saturating_duration_since(Instant::now())));
        }
        roots.push(publish_root(&cfg, &sh, t0, &mut syncs));
        next += period;
        if next < Instant::now() {
            next = Instant::now() + period;
        }
    }
}

/// Changing load: how long each phase of the depth schedule lasts.
const PHASE_NS: u64 = 500_000_000;

fn depth_at(cfg: &Cfg, t: u64) -> usize {
    if cfg.schedule.is_empty() {
        cfg.depth
    } else {
        cfg.schedule[(t / PHASE_NS) as usize % cfg.schedule.len()]
    }
}

struct Sample {
    submit: u64,
    ack: u64,
    lsn: u64,
}

struct ProducerOut {
    samples: Vec<Sample>,
    blocked: u64,
    /// Open loop: how far behind its schedule the producer submitted, at worst.
    max_lag: u64,
    late: u64,
    /// Open loop: due times inside the window that were never submitted because the producer
    /// fell behind, or because the appender stopped. They count as completing at the end of the
    /// run (a lower bound).
    unsent: Vec<u64>,
    /// Submitted inside the window but not completed when the run ended (appender stopped early).
    unfinished: Vec<u64>,
}

/// Closed loop: latency runs from the moment the producer submits. Open loop (`rate`): appends
/// are due on a fixed schedule and latency runs from the due time, so time spent waiting for a
/// free slot or a full queue is counted (no coordinated omission).
fn producer(cfg: Cfg, id: usize, tx: SyncSender<Req>, rx: mpsc::Receiver<u64>, sh: Arc<Shared>, t0: Instant, win: (u64, u64), end: u64) -> ProducerOut {
    let ns = || t0.elapsed().as_nanos() as u64;
    let value: Vec<u8> = (0..cfg.value).map(|i| (i * 31 + id) as u8).collect();
    let mut inflight: VecDeque<u64> = VecDeque::new();
    let mut out = ProducerOut { samples: Vec::new(), blocked: 0, max_lag: 0, late: 0, unsent: Vec::new(), unfinished: Vec::new() };
    let inwin = |t: u64| t >= win.0 && t < win.1;
    let mut seq = 0u64;
    let interval = if cfg.rate > 0.0 { (cfg.producers as f64 / cfg.rate * 1e9) as u64 } else { 0 };
    let mut due = interval * id as u64 / cfg.producers.max(1) as u64;
    loop {
        let now = ns();
        let open = now < end && !sh.stop.load(Ordering::Acquire);
        if open && inflight.len() < depth_at(&cfg, now) && (interval == 0 || now >= due) {
            seq += 1;
            // Packed: records share alignment blocks inside a batch; only the batch is padded, as in the #1225 design.
            let (mut rec, len, _) = encode_record((id as u64) << 40 | seq, &value);
            rec.truncate(len as usize);
            let t = ns();
            let start = if interval == 0 { t } else { due };
            if interval > 0 {
                let lag = t.saturating_sub(due);
                out.max_lag = out.max_lag.max(lag);
                if lag > 1_000_000 {
                    out.late += 1;
                }
                due += interval;
            }
            if tx.send(Req { producer: id, rec, payload: cfg.value }).is_err() {
                if inwin(start) {
                    out.unsent.push(start);
                }
                break;
            }
            if t >= win.0 && t < win.1 {
                out.blocked += ns() - t;
            }
            sh.submitted.fetch_add(1, Ordering::Relaxed);
            inflight.push_back(start);
            continue;
        }
        let Some(&submit) = inflight.front() else {
            if !open {
                break;
            }
            std::thread::sleep(Duration::from_nanos(due.saturating_sub(now).min(1_000_000)));
            continue;
        };
        // Wait for the oldest completion, but not past the next due time when a slot is free.
        let wait = if open && interval > 0 && inflight.len() < depth_at(&cfg, now) { due.saturating_sub(now) } else { 30_000_000_000 };
        match rx.recv_timeout(Duration::from_nanos(wait.max(1))) {
            Ok(lsn) => {
                inflight.pop_front();
                if submit >= win.0 && submit < win.1 {
                    out.samples.push(Sample { submit, ack: ns(), lsn });
                }
            }
            Err(RecvTimeoutError::Timeout) if wait < 30_000_000_000 => {}
            Err(_) => break,
        }
    }
    out.unfinished.extend(inflight.into_iter().filter(|s| inwin(*s)));
    if interval > 0 {
        while due < win.1 {
            if due >= win.0 {
                out.unsent.push(due);
            }
            due += interval;
        }
    }
    out
}

/// Counters from /sys/class/block/<dev>/stat. Flush requests and their milliseconds are reported
/// by Linux 5.5 and later, and count what reached the block layer, not fsync calls.
#[derive(Clone, Copy)]
struct DiskStat {
    write_bytes: u64,
    write_ios: u64,
    flushes: Option<u64>,
    flush_ms: Option<u64>,
}

fn diskstat(dev: &Option<String>) -> Option<DiskStat> {
    let d = dev.as_ref()?;
    let s = fs::read_to_string(format!("/sys/class/block/{d}/stat")).ok()?;
    let f: Vec<u64> = s.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    Some(DiskStat { write_bytes: *f.get(6)? * 512, write_ios: *f.get(4)?, flushes: f.get(15).copied(), flush_ms: f.get(16).copied() })
}

fn pct(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let i = ((p / 100.0) * (sorted.len() - 1) as f64).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn dist(mut v: Vec<u64>) -> String {
    v.sort_unstable();
    format!(
        "{{\"n\":{},\"p50\":{},\"p95\":{},\"p99\":{},\"p999\":{},\"max\":{}}}",
        v.len(),
        pct(&v, 50.0),
        pct(&v, 95.0),
        pct(&v, 99.0),
        pct(&v, 99.9),
        v.last().copied().unwrap_or(0)
    )
}

fn run(cfg: Cfg) {
    assert!(cfg.dir.join(MARKER).exists(), "refusing to write into {}: no {MARKER} marker (create the run directory with the package's run.sh)", cfg.dir.display());
    for e in fs::read_dir(&cfg.dir).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap_or_default();
        assert!(name == MARKER, "refusing to run: {} is not empty ({name})", cfg.dir.display());
    }
    if cfg.direct {
        assert!(O_DIRECT != 0, "direct I/O is only implemented on Linux x86_64 and aarch64");
        if let Some((mem, off)) = dio_align(&cfg.dir.join(MARKER)) {
            assert!(
                mem as usize <= cfg.align && off as usize <= cfg.align && mem != 0 && off != 0,
                "this filesystem needs direct-I/O alignment memory {mem} / offset {off}, more than --align {} (or reports 0: no direct I/O)",
                cfg.align
            );
        }
    }
    let sh = Arc::new(Shared {
        segs: Mutex::new(Vec::new()),
        written_lsn: AtomicU64::new(0),
        durable_lsn: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        appender_done: AtomicBool::new(false),
        submitted: AtomicU64::new(0),
        acked: AtomicU64::new(0),
        truncated: AtomicBool::new(false),
        created: Mutex::new(Vec::new()),
        pool: Mutex::new(Vec::new()),
        poisoned: AtomicBool::new(false),
        failure: Mutex::new(String::new()),
        // Reserved up front so the ack path never pays for the log growing.
        batches: Mutex::new(if cfg.contract == Contract::AB { Vec::new() } else { Vec::with_capacity(1 << 21) }),
        recycle_skipped: AtomicU64::new(0),
        recycle_misses: AtomicU64::new(0),
        failed_at: Mutex::new(None),
        reclaim_log: Mutex::new(cfg.ack_log.as_ref().map(|l| OpenOptions::new().create(true).append(true).open(l.with_extension("reclaimed")).expect("opening the reclaim log"))),
        pins: Mutex::new(Vec::new()),
        oldest_unsynced_ns: AtomicU64::new(0),
        age_flushes: AtomicU64::new(0),
        round_lock: Mutex::new(()),
        round_cv: Condvar::new(),
    });
    let preseed_bytes = if cfg.recycle { preseed_pool(&cfg, &sh) } else { 0 };
    let t0 = Instant::now();
    let win = ((cfg.warmup * 1e9) as u64, ((cfg.warmup + cfg.duration) * 1e9) as u64);
    let cooldown = (cfg.root_ms * 2_000_000).max(200_000_000);
    let end = win.1 + cooldown;

    let (tx, rx) = mpsc::sync_channel::<Req>(cfg.queue);
    let mut ack_txs = Vec::new();
    let mut ack_rxs = Vec::new();
    for _ in 0..cfg.producers {
        let (a, b) = mpsc::channel();
        ack_txs.push(a);
        ack_rxs.push(b);
    }
    let app = {
        let (cfg, sh) = (cfg.clone(), sh.clone());
        std::thread::spawn(move || appender(cfg, sh, rx, ack_txs, t0))
    };
    let roots = {
        let (cfg, sh) = (cfg.clone(), sh.clone());
        std::thread::spawn(move || root_thread(cfg, sh, t0))
    };
    let flush = {
        let (cfg, sh) = (cfg.clone(), sh.clone());
        std::thread::spawn(move || flusher(cfg, sh, t0))
    };
    let sampler = {
        let sh = sh.clone();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            while !sh.appender_done.load(Ordering::Acquire) {
                let t = t0.elapsed().as_nanos() as u64;
                let unsynced = sh.written_lsn.load(Ordering::Acquire).saturating_sub(sh.durable_lsn.load(Ordering::Acquire));
                let queued = sh.submitted.load(Ordering::Relaxed).saturating_sub(sh.acked.load(Ordering::Relaxed));
                out.push((t, unsynced, queued));
                std::thread::sleep(Duration::from_millis(2));
            }
            out
        })
    };
    let mut prods = Vec::new();
    for (i, arx) in ack_rxs.into_iter().enumerate() {
        let (cfg, sh, tx) = (cfg.clone(), sh.clone(), tx.clone());
        prods.push(std::thread::spawn(move || producer(cfg, i, tx, arx, sh, t0, win, end)));
    }
    drop(tx);

    std::thread::sleep(Duration::from_nanos(win.0));
    let ru0 = rusage();
    let acked0 = sh.acked.load(Ordering::Relaxed);
    let dev0 = diskstat(&cfg.diskstat);
    let sync_calls0 = SYNC_CALLS.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_nanos(win.1 - win.0));
    let ru1 = rusage();
    let acked1 = sh.acked.load(Ordering::Relaxed);
    let dev1 = diskstat(&cfg.diskstat);
    let sync_calls1 = SYNC_CALLS.load(Ordering::Relaxed);
    // Throughput counts completions inside the window; latency samples are appends due
    // (open loop) or submitted (closed loop) inside it.
    let completed = (acked1 - acked0) as f64;

    let mut samples = Vec::new();
    let (mut blocked, mut max_lag, mut late) = (0, 0, 0);
    let mut unsent = Vec::new();
    let mut unfinished = Vec::new();
    for p in prods {
        let o = p.join().unwrap();
        samples.extend(o.samples);
        blocked += o.blocked;
        max_lag = max_lag.max(o.max_lag);
        late += o.late;
        unsent.extend(o.unsent);
        unfinished.extend(o.unfinished);
    }
    let stopped_at = t0.elapsed().as_nanos() as u64;
    sh.stop.store(true, Ordering::Release);
    let AppOut { mut syncs, batch_ev, adapt, bytes_written, record_bytes, payload, batches, segments } = app.join().unwrap();
    let (roots, root_syncs) = roots.join().unwrap();
    let (flushes, flush_syncs) = flush.join().unwrap();
    let series = sampler.join().unwrap();
    syncs.extend(root_syncs);
    syncs.extend(flush_syncs);
    let acked_batches = sh.batches.lock().unwrap().clone();
    let failed_ns = sh.failed_at.lock().unwrap().map_or(u64::MAX, |t| t.saturating_duration_since(t0).as_nanos() as u64);
    let acks_before_durable = if cfg.contract == Contract::AB { "null".to_string() } else { uncovered_acks(&acked_batches, &syncs, failed_ns).to_string() };
    let pins = sh.pins.lock().unwrap().clone();
    let pins_changed = pins.iter().filter(|(p, hash)| file_hash(p) != *hash).count();
    let failure = sh.failure.lock().unwrap().clone();
    // A record is durable at the end of the first root or flush whose snapshot covers it.
    let mut points: Vec<(u64, u64)> = roots.iter().chain(flushes.iter()).map(|r| (r.snap, r.end)).collect();
    points.sort_unstable();
    let mut suffix_min = vec![u64::MAX; points.len() + 1];
    for i in (0..points.len()).rev() {
        suffix_min[i] = suffix_min[i + 1].min(points[i].1);
    }

    let inwin = |t: u64| t >= win.0 && t < win.1;
    let mut ack_lat: Vec<u64> = samples.iter().map(|s| s.ack - s.submit).collect();
    ack_lat.extend(unsent.iter().chain(unfinished.iter()).map(|d| stopped_at - d));
    let mut durable_lat: Vec<u64> = unsent.iter().chain(unfinished.iter()).map(|d| stopped_at - d).collect();
    let mut not_durable = 0u64;
    let mut during_root = Vec::new();
    let mut outside_root = Vec::new();
    for s in &samples {
        let d = if cfg.contract == Contract::AB {
            let i = points.partition_point(|p| p.0 < s.lsn);
            Some(suffix_min[i]).filter(|t| *t != u64::MAX)
        } else {
            Some(s.ack)
        };
        match d {
            Some(t) => durable_lat.push(t.saturating_sub(s.submit)),
            None => not_durable += 1,
        }
        if roots.iter().any(|r| s.submit >= r.start && s.submit <= r.end) {
            during_root.push(s.ack - s.submit);
        } else {
            outside_root.push(s.ack - s.submit);
        }
    }
    let wsyncs: Vec<&SyncEv> = syncs.iter().filter(|e| inwin(e.start)).collect();
    let wroots: Vec<&RootEv> = roots.iter().filter(|r| inwin(r.start)).collect();
    let wseries: Vec<&(u64, u64, u64)> = series.iter().filter(|x| inwin(x.0)).collect();
    let mean = |v: &[u64]| if v.is_empty() { 0.0 } else { v.iter().sum::<u64>() as f64 / v.len() as f64 };
    let unsynced: Vec<u64> = wseries.iter().map(|x| x.1).collect();
    let queued: Vec<u64> = wseries.iter().map(|x| x.2).collect();
    let cpu = (cpu_us(&ru1) - cpu_us(&ru0)) / 1e6;
    let (resident_frac, resident_checked) = segment_residency(&sh);
    let wadapt: Vec<&(u64, bool, u64)> = adapt.iter().filter(|a| inwin(a.0)).collect();
    let adaptive = |v: String| if cfg.contract == Contract::BAdapt { v } else { "null".to_string() };
    let dev_delta = |f: fn(&DiskStat) -> Option<u64>| match (dev0.as_ref().and_then(f), dev1.as_ref().and_then(f)) {
        (Some(a), Some(b)) => (b - a).to_string(),
        _ => "null".to_string(),
    };

    let json = format!(
        concat!(
            "{{\"label\":\"{}\",\"contract\":\"{}\",\"value\":{},\"producers\":{},\"depth\":{},\"group\":{},\"queue\":{},",
            "\"root_ms\":{},\"io\":\"{}\",\"align\":{},\"prealloc\":{},\"recycle\":{},\"warmup_s\":{},\"duration_s\":{},\"truncated\":{},",
            "\"offered_appends_per_s\":{},\"overloaded\":{},\"unsent_in_window\":{},\"unfinished_at_end\":{},\"schedule_max_lag_ns\":{},\"late_submits\":{},",
            "\"appends\":{},\"appends_per_s\":{:.1},\"payload_mb_per_s\":{:.2},\"write_amplification\":{:.3},\"records_per_write\":{:.2},",
            "\"wa_record_overhead\":{:.3},\"wa_batch_padding\":{:.3},\"segment_header_bytes\":{},\"checkpoint_file_bytes\":{},\"device_write_bytes_in_window\":{},\"device_bytes_per_payload_byte\":{},",
            "\"ack_ns\":{},\"durable_ns\":{},\"not_durable_at_end\":{},\"ack_ns_during_root\":{},\"ack_ns_outside_root\":{},",
            "\"syncs\":{},\"syncs_per_s\":{:.1},\"sync_ns\":{},\"mean_bytes_per_sync\":{:.0},",
            "\"roots\":{},\"root_ns\":{},\"mean_bytes_per_root\":{:.0},",
            "\"unsynced_bytes_max\":{},\"unsynced_bytes_mean\":{:.0},\"queued_max\":{},\"queued_mean\":{:.1},\"queued_bytes_max\":{},",
            "\"batch_records\":{},\"acks_before_durable\":{},\"bg_flush_mib\":{},\"bg_flush_ms\":{},\"flushes\":{},\"age_flushes\":{},\"producer_blocked_fraction\":{:.4},\"segment_pages_resident_fraction\":{},\"segment_pages_checked\":{},\"cpu_cores\":{:.3},\"cpu_us_per_append\":{:.2},\"fault\":\"{:?}\",\"failure\":\"{}\",\"acks_checked_batches\":{},\"pipe_max_bytes\":{},\"preseed_bytes\":{},\"recycle_skipped_links\":{},\"recycle_misses\":{},\"grow\":{},\"pins_checked\":{},\"pins_changed\":{},\"sync_calls_in_window\":{},\"device_write_ios_in_window\":{},\"device_flushes_in_window\":{},\"device_flush_ms_in_window\":{},\"adaptive_plain_batches\":{},\"adaptive_pipelined_batches\":{},\"adaptive_switches\":{},\"adaptive_wait_ns\":{},\"depth_schedule\":\"{}\",\"maxrss\":{}}}"
        ),
        cfg.label,
        cfg.contract.name(),
        cfg.value,
        cfg.producers,
        cfg.depth,
        if cfg.contract == Contract::BSync1 { 1 } else { cfg.group },
        cfg.queue,
        cfg.root_ms,
        if cfg.direct { "direct" } else { "buffered" },
        cfg.align,
        cfg.prealloc,
        cfg.recycle,
        cfg.warmup,
        cfg.duration,
        sh.truncated.load(Ordering::Acquire),
        if cfg.rate > 0.0 { format!("{:.0}", cfg.rate) } else { "\"closed\"".to_string() },
        cfg.rate > 0.0 && completed / cfg.duration < 0.95 * cfg.rate,
        unsent.len(),
        unfinished.len(),
        max_lag,
        late,
        samples.len(),
        completed / cfg.duration,
        completed * cfg.value as f64 / cfg.duration / 1e6,
        if payload == 0 { 0.0 } else { bytes_written as f64 / payload as f64 },
        if batches == 0 { 0.0 } else { (sh.acked.load(Ordering::Relaxed)) as f64 / batches as f64 },
        if payload == 0 { 0.0 } else { (record_bytes - payload) as f64 / payload as f64 },
        if payload == 0 { 0.0 } else { (bytes_written - record_bytes) as f64 / payload as f64 },
        segments * cfg.align as u64,
        roots.len() as u64 * 4096,
        dev_delta(|d| Some(d.write_bytes)),
        match (dev0, dev1) {
            (Some(a), Some(b)) if completed > 0.0 => format!("{:.3}", (b.write_bytes - a.write_bytes) as f64 / (completed * cfg.value as f64)),
            _ => "null".to_string(),
        },
        dist(ack_lat),
        dist(durable_lat),
        not_durable,
        dist(during_root),
        dist(outside_root),
        wsyncs.len(),
        wsyncs.len() as f64 / cfg.duration,
        dist(wsyncs.iter().map(|e| e.end - e.start).collect()),
        mean(&wsyncs.iter().map(|e| e.bytes).collect::<Vec<_>>()),
        wroots.len(),
        dist(wroots.iter().map(|r| r.end - r.start).collect()),
        mean(&wroots.iter().map(|r| r.bytes).collect::<Vec<_>>()),
        unsynced.iter().max().copied().unwrap_or(0),
        mean(&unsynced),
        queued.iter().max().copied().unwrap_or(0),
        mean(&queued),
        queued.iter().max().copied().unwrap_or(0) * (cfg.value as u64 + 20),
        dist(batch_ev.iter().filter(|b| inwin(b.0)).map(|b| b.1).collect()),
        acks_before_durable,
        cfg.bg_flush >> 20,
        cfg.bg_flush_ms,
        flushes.iter().filter(|r| inwin(r.start)).count(),
        sh.age_flushes.load(Ordering::Relaxed),
        blocked as f64 / 1e9 / (cfg.producers as f64 * cfg.duration),
        resident_frac,
        resident_checked,
        cpu / cfg.duration,
        if completed == 0.0 { 0.0 } else { cpu * 1e6 / completed },
        cfg.fault,
        failure.replace('"', "'"),
        acked_batches.len(),
        if matches!(cfg.contract, Contract::BPipe | Contract::BAdapt) { cfg.pipe_max_bytes } else { 0 },
        preseed_bytes,
        sh.recycle_skipped.load(Ordering::Relaxed),
        sh.recycle_misses.load(Ordering::Relaxed),
        cfg.grow,
        pins.len(),
        pins_changed,
        sync_calls1 - sync_calls0,
        dev_delta(|d| Some(d.write_ios)),
        dev_delta(|d| d.flushes),
        dev_delta(|d| d.flush_ms),
        adaptive(wadapt.iter().filter(|a| a.1).count().to_string()),
        adaptive(wadapt.iter().filter(|a| !a.1).count().to_string()),
        adaptive(wadapt.windows(2).filter(|w| w[0].1 != w[1].1).count().to_string()),
        adaptive(dist(wadapt.iter().filter(|a| a.1).map(|a| a.2).collect())),
        cfg.schedule.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(":"),
        ru1.maxrss
    );
    println!("{json}");

    if let Some(raw) = &cfg.raw {
        fs::create_dir_all(raw).unwrap();
        let step = (samples.len() / 200_000).max(1);
        let mut f = File::create(raw.join("appends.csv")).unwrap();
        writeln!(f, "submit_ns,ack_ns,lsn").unwrap();
        for s in samples.iter().step_by(step) {
            writeln!(f, "{},{},{}", s.submit, s.ack, s.lsn).unwrap();
        }
        let mut f = File::create(raw.join("roots.csv")).unwrap();
        writeln!(f, "start_ns,end_ns,snapshot_lsn,bytes_synced").unwrap();
        for r in &roots {
            writeln!(f, "{},{},{},{}", r.start, r.end, r.snap, r.bytes).unwrap();
        }
        let mut f = File::create(raw.join("syncs.csv")).unwrap();
        writeln!(f, "start_ns,end_ns,bytes,seg").unwrap();
        for s in &syncs {
            writeln!(f, "{},{},{},{}", s.start, s.end, s.bytes, s.seg).unwrap();
        }
        let mut f = File::create(raw.join("series.csv")).unwrap();
        writeln!(f, "t_ns,unsynced_bytes,queued").unwrap();
        for x in &series {
            writeln!(f, "{},{},{}", x.0, x.1, x.2).unwrap();
        }
    }

    if cfg.ack_log.is_none() {
        for p in sh.created.lock().unwrap().iter() {
            let _ = fs::remove_file(p);
        }
        for n in ["ckpt", "ckpt.tmp"] {
            let _ = fs::remove_file(cfg.dir.join(n));
        }
    }
    if !failure.is_empty() {
        std::process::exit(4);
    }
}

/// Page-cache residency of the segment files still on disk: near 0 for working direct I/O,
/// high for buffered I/O. "null" where it can't be measured.
fn segment_residency(sh: &Shared) -> (String, u64) {
    let (mut res, mut total, mut known) = (0u64, 0u64, true);
    for p in sh.created.lock().unwrap().iter() {
        if !p.exists() {
            continue;
        }
        match resident_pages(p) {
            Some((r, t)) => {
                res += r;
                total += t;
            }
            None => known = false,
        }
    }
    let frac = if known && total > 0 { format!("{:.4}", res as f64 / total as f64) } else { "null".to_string() };
    (frac, total)
}

/// Checks direct I/O on this filesystem and prints `direct_io_verdict: confirmed` only when it is
/// shown to bypass the page cache with the alignment the benchmark uses (4096).
fn probe(dir: &Path) {
    assert!(dir.join(MARKER).exists(), "refusing to probe {}: no {MARKER} marker", dir.display());
    let path = dir.join("probe.dat");
    let _ = fs::remove_file(&path);
    if O_DIRECT == 0 {
        println!("direct_io_verdict: NOT_CONFIRMED (O_DIRECT is not implemented for this platform in the bench)");
        return;
    }
    let mut problems = Vec::new();
    for align in [512usize, 4096] {
        let res = (|| -> std::io::Result<()> {
            let mut o = OpenOptions::new();
            o.read(true).write(true).create(true).custom_flags(O_DIRECT);
            let f = o.open(&path)?;
            let mut b = ABuf::new(align, align);
            b.slice(align).fill(0xA5);
            f.write_all_at(b.slice(align), 0)?;
            f.sync_data()?;
            let mut r = ABuf::new(align, align);
            f.read_exact_at(r.slice(align), 0)?;
            if r.slice(align).iter().any(|&x| x != 0xA5) {
                return Err(std::io::Error::other("read back differs"));
            }
            Ok(())
        })();
        println!("direct_io align={align}: {}", match &res {
            Ok(()) => "ok".to_string(),
            Err(e) => format!("FAILED ({e})"),
        });
        if align == 4096 && res.is_err() {
            problems.push("O_DIRECT at 4096 bytes failed".to_string());
        }
        let _ = fs::remove_file(&path);
    }

    // 8 MiB through O_DIRECT, then count the file's pages left in the page cache.
    let written = (|| -> std::io::Result<()> {
        let mut o = OpenOptions::new();
        o.read(true).write(true).create(true).custom_flags(O_DIRECT);
        let f = o.open(&path)?;
        let mut b = ABuf::new(1 << 20, 4096);
        b.slice(1 << 20).fill(0x5A);
        for i in 0..8u64 {
            f.write_all_at(b.slice(1 << 20), i << 20)?;
        }
        f.sync_data()
    })();
    match dio_align(&path) {
        Some((mem, off)) => {
            println!("statx_dioalign: memory={mem} offset={off}");
            if mem == 0 || off == 0 {
                problems.push("statx reports no direct-I/O support for this file".to_string());
            } else if mem > 4096 || off > 4096 {
                problems.push(format!("needs alignment memory {mem} / offset {off}, more than 4096"));
            }
        }
        None => println!("statx_dioalign: unknown (the kernel or filesystem doesn't report STATX_DIOALIGN)"),
    }
    match (&written, resident_pages(&path)) {
        (Err(e), _) => problems.push(format!("8 MiB direct write failed ({e})")),
        (Ok(()), Some((r, t))) => {
            println!("page_cache_after_direct_write: {r} of {t} pages resident");
            if t == 0 || r * 100 > t {
                problems.push(format!("{r} of {t} pages stayed in the page cache: the writes look buffered"));
            }
        }
        (Ok(()), None) => problems.push("page-cache residency could not be measured".to_string()),
    }
    let _ = fs::remove_file(&path);
    if problems.is_empty() {
        println!("direct_io_verdict: confirmed");
    } else {
        println!("direct_io_verdict: NOT_CONFIRMED ({})", problems.join("; "));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = std::collections::BTreeMap::new();
    let mut i = 2;
    while i < a.len() {
        m.insert(a[i].trim_start_matches("--").to_string(), a.get(i + 1).cloned().unwrap_or_default());
        i += 2;
    }
    let get = |k: &str, d: &str| m.get(k).cloned().unwrap_or_else(|| d.to_string());
    let dir = PathBuf::from(get("dir", ""));
    match a.get(1).map(|s| s.as_str()) {
        Some("probe") => probe(&dir),
        Some("verify") => verify(&dir, Path::new(&get("ack-log", ""))),
        Some("run") => {
            let contract = match get("contract", "ab").as_str() {
                "bsync1" => Contract::BSync1,
                "bgroup" => Contract::BGroup,
                "bpipe" => Contract::BPipe,
                "badapt" => Contract::BAdapt,
                "ab" => Contract::AB,
                c => panic!("unknown --contract {c}"),
            };
            let producers: usize = get("producers", "1").parse().unwrap();
            let schedule: Vec<usize> = get("depth", "1").split(':').map(|d| d.parse().unwrap()).collect();
            assert!(schedule.iter().all(|&d| d > 0), "--depth must be at least 1 in every phase");
            let depth = *schedule.iter().max().unwrap();
            let cfg = Cfg {
                dir,
                contract,
                value: get("value", "1024").parse().unwrap(),
                producers,
                depth,
                schedule: if schedule.len() > 1 { schedule } else { Vec::new() },
                group: get("group", "64").parse().unwrap(),
                queue: get("queue", &(producers * depth).max(1).to_string()).parse().unwrap(),
                root_ms: get("root-ms", "1000").parse().unwrap(),
                warmup: get("warmup", "2").parse().unwrap(),
                duration: get("duration", "10").parse().unwrap(),
                direct: get("io", "buffered") == "direct",
                align: get("align", "4096").parse().unwrap(),
                seg_bytes: get("segment-mib", "64").parse::<u64>().unwrap() << 20,
                max_bytes: get("max-gib", "4").parse::<f64>().map(|g| (g * (1u64 << 30) as f64) as u64).unwrap(),
                keep: get("keep", "4").parse().unwrap(),
                prealloc: matches!(get("prealloc", "no").as_str(), "yes" | "grow"),
                grow: get("prealloc", "no") == "grow",
                recycle: get("prealloc", "no") == "recycle",
                fault: match get("fault", "none").as_str() {
                    "none" => Fault::None,
                    "ackearly" => Fault::AckEarly,
                    "skipfile" => Fault::SkipFile,
                    "acknosync" => Fault::AckNoSync,
                    "retrysync" => Fault::RetrySync,
                    "nosync" => Fault::NoSync,
                    "reusepinned" => Fault::ReusePinned,
                    f => panic!("unknown --fault {f}"),
                },
                pipe_max_bytes: get("pipe-max-mib", "64").parse::<u64>().unwrap() << 20,
                ack_log: m.get("ack-log").map(PathBuf::from),
                pin_every: get("pin-every", "0").parse().unwrap(),
                fault_stop: get("fault-stop", "no") == "yes",
                raw: m.get("raw").map(PathBuf::from),
                label: get("label", ""),
                bg_flush: get("bg-flush-mib", "0").parse::<u64>().unwrap() << 20,
                bg_flush_ms: get("bg-flush-ms", "0").parse().unwrap(),
                rate: get("rate", "0").parse().unwrap(),
                diskstat: m.get("diskstat").filter(|d| !d.is_empty()).cloned(),
            };
            // A fault breaks a run on purpose: refuse it unless labelled a negative control.
            assert!(cfg.fault == Fault::None || cfg.label.contains("neg-"), "--fault {:?} needs a label containing \"neg-\"", cfg.fault);
            run(cfg);
        }
        _ => eprintln!("usage: bench probe --dir D | bench verify --dir D --ack-log L | bench run --dir D --contract bsync1|bgroup|bpipe|badapt|ab [--value N --producers N --depth N|N:N... --group N --queue N --root-ms N --warmup S --duration S --io buffered|direct --align N --segment-mib N --max-gib N --keep N --prealloc yes|no|grow|recycle --pipe-max-mib N --raw DIR --label L --bg-flush-mib N --bg-flush-ms N --rate APPENDS_PER_S --diskstat DEV --ack-log FILE --pin-every N --fault none|ackearly|skipfile|acknosync|retrysync|nosync|reusepinned --fault-stop yes|no]"),
    }
}
