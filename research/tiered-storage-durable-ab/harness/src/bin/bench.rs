//! X06: append contracts compared on one storage path.
//!
//! bsync1  B only, one record per write, fdatasync before the append completes.
//! bgroup  B only, up to --group records per write, one fdatasync before any of them completes.
//! ab      A+B, up to --group records per write, completes once written; a root thread
//!         fdatasyncs what was written at each publication (--root-ms).
//!
//! Every contract runs the same root/checkpoint thread (a small checkpoint file written, synced
//! and renamed into place); only under `ab` does it also sync segments. "Append completion" is
//! what a demotion waits for; "durable completion" is when a crash can no longer lose the record.

use ab_harness::store::encode_record;
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MARKER: &str = ".ab-bench-run";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Contract {
    BSync1,
    BGroup,
    AB,
}

impl Contract {
    fn name(self) -> &'static str {
        match self {
            Contract::BSync1 => "bsync1",
            Contract::BGroup => "bgroup",
            Contract::AB => "ab",
        }
    }
}

#[derive(Clone)]
struct Cfg {
    dir: PathBuf,
    contract: Contract,
    value: usize,
    producers: usize,
    depth: usize,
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
    raw: Option<PathBuf>,
    label: String,
    /// A+B only: a flusher syncs segments whenever this much is unsynced (0 = never).
    bg_flush: u64,
    /// A+B only: also flush once the oldest unsynced append is this old (0 = never).
    bg_flush_ms: u64,
    /// Offered load in appends/s across all producers; 0 = closed loop (each producer keeps
    /// `depth` appends outstanding and submits as soon as one completes).
    rate: f64,
    /// Block device whose /sys/class/block/<dev>/stat write counter is read over the window.
    diskstat: Option<String>,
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
    /// Completion time of the oldest unsynced append, or 0; written under `segs`.
    oldest_unsynced_ns: AtomicU64,
    age_flushes: AtomicU64,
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
}

#[derive(Clone, Copy)]
struct RootEv {
    start: u64,
    end: u64,
    snap: u64,
    bytes: u64,
}

fn open_seg(cfg: &Cfg, path: &Path) -> std::io::Result<File> {
    let mut o = OpenOptions::new();
    o.read(true).write(true).create_new(true);
    if cfg.direct {
        o.custom_flags(O_DIRECT);
    }
    o.open(path)
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    File::open(dir)?.sync_all()
}

fn new_segment(cfg: &Cfg, sh: &Shared, id: u64) -> std::io::Result<Seg> {
    let path = cfg.dir.join(format!("seg-{id:08}.dat"));
    let file = open_seg(cfg, &path)?;
    sh.created.lock().unwrap().push(path);
    #[cfg(target_os = "linux")]
    if cfg.prealloc {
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
        seg.file.sync_data()?;
        sync_dir(&cfg.dir)?;
        seg.synced = seg.written;
        seg.dir_synced = true;
    }
    Ok(seg)
}

/// Deletes the oldest closed segments that are fully durable, keeping `keep` of them.
fn reclaim(cfg: &Cfg, sh: &Shared) {
    let mut segs = sh.segs.lock().unwrap();
    let closed_durable: Vec<u64> = segs.iter().filter(|s| s.closed && s.synced >= s.written && s.dir_synced).map(|s| s.id).collect();
    if closed_durable.len() <= cfg.keep {
        return;
    }
    let victims: Vec<u64> = closed_durable[..closed_durable.len() - cfg.keep].to_vec();
    segs.retain(|s| !victims.contains(&s.id));
    drop(segs);
    for id in victims {
        let _ = fs::remove_file(cfg.dir.join(format!("seg-{id:08}.dat")));
    }
}

struct AppOut {
    syncs: Vec<SyncEv>,
    /// (completion time, records) per batch.
    batch_ev: Vec<(u64, u64)>,
    /// B contracts: acks sent before a sync covered the record. Must be 0.
    acks_before_durable: u64,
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
    let mut acks_before_durable = 0u64;
    let (mut bytes_written, mut payload, mut batches, mut record_bytes) = (0u64, 0u64, 0u64, 0u64);
    let mut next_id = 1u64;
    let mut active: Option<u64> = None;
    let ns = |t: Instant| t.duration_since(t0).as_nanos() as u64;
    loop {
        let first = match rx.recv_timeout(Duration::from_millis(5)) {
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
            let seg = new_segment(&cfg, &sh, next_id).expect("creating a segment failed");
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
        file.write_all_at(b, off).expect("segment write failed");
        let lsn = {
            let mut segs = sh.segs.lock().unwrap();
            segs.iter_mut().find(|s| s.id == id).unwrap().written += len as u64;
            if cfg.contract == Contract::AB && sh.oldest_unsynced_ns.load(Ordering::Acquire) == 0 {
                sh.oldest_unsynced_ns.store(ns(Instant::now()).max(1), Ordering::Release);
            }
            sh.written_lsn.fetch_add(len as u64, Ordering::AcqRel) + len as u64
        };
        if cfg.contract != Contract::AB {
            let s0 = Instant::now();
            file.sync_data().expect("fdatasync failed");
            let s1 = Instant::now();
            syncs.push(SyncEv { start: ns(s0), end: ns(s1), bytes: len as u64 });
            let mut segs = sh.segs.lock().unwrap();
            let s = segs.iter_mut().find(|s| s.id == id).unwrap();
            s.synced = s.written;
            sh.durable_lsn.store(lsn, Ordering::Release);
        }
        bytes_written += len as u64;
        record_bytes += total as u64;
        batches += 1;
        batch_ev.push((ns(Instant::now()), batch.len() as u64));
        if cfg.contract != Contract::AB && sh.durable_lsn.load(Ordering::Acquire) < lsn {
            acks_before_durable += batch.len() as u64;
        }
        for r in &batch {
            payload += r.payload as u64;
            sh.acked.fetch_add(1, Ordering::Relaxed);
            let _ = acks[r.producer].send(lsn);
        }
        if bytes_written > cfg.max_bytes {
            sh.truncated.store(true, Ordering::Release);
            sh.stop.store(true, Ordering::Release);
        }
    }
    sh.appender_done.store(true, Ordering::Release);
    AppOut { syncs, batch_ev, acks_before_durable, bytes_written, record_bytes, payload, batches, segments: next_id - 1 }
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
    for (_, f, w, s) in &todo {
        let s0 = Instant::now();
        f.sync_data().expect("root fdatasync failed");
        syncs.push(SyncEv { start: ns(s0), end: ns(Instant::now()), bytes: w - s });
        bytes += w - s;
    }
    if !dir_dirty.is_empty() {
        sync_dir(&cfg.dir).expect("directory sync failed");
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
    let tmp = cfg.dir.join("ckpt.tmp");
    {
        let mut f = File::create(&tmp).expect("checkpoint create failed");
        f.write_all(&[7u8; 4096]).unwrap();
        f.sync_data().expect("checkpoint sync failed");
    }
    fs::rename(&tmp, cfg.dir.join("ckpt")).unwrap();
    sync_dir(&cfg.dir).unwrap();
    reclaim(cfg, sh);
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
        if open && inflight.len() < cfg.depth && (interval == 0 || now >= due) {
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
        let wait = if open && interval > 0 && inflight.len() < cfg.depth { due.saturating_sub(now) } else { 30_000_000_000 };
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

fn diskstat_bytes(dev: &Option<String>) -> Option<u64> {
    let d = dev.as_ref()?;
    let s = fs::read_to_string(format!("/sys/class/block/{d}/stat")).ok()?;
    let sectors: u64 = s.split_whitespace().nth(6)?.parse().ok()?;
    Some(sectors * 512)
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
        oldest_unsynced_ns: AtomicU64::new(0),
        age_flushes: AtomicU64::new(0),
    });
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
    let dev0 = diskstat_bytes(&cfg.diskstat);
    std::thread::sleep(Duration::from_nanos(win.1 - win.0));
    let ru1 = rusage();
    let acked1 = sh.acked.load(Ordering::Relaxed);
    let dev1 = diskstat_bytes(&cfg.diskstat);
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
    let AppOut { mut syncs, batch_ev, acks_before_durable, bytes_written, record_bytes, payload, batches, segments } = app.join().unwrap();
    let (roots, root_syncs) = roots.join().unwrap();
    let (flushes, flush_syncs) = flush.join().unwrap();
    let series = sampler.join().unwrap();
    syncs.extend(root_syncs);
    syncs.extend(flush_syncs);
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

    let json = format!(
        concat!(
            "{{\"label\":\"{}\",\"contract\":\"{}\",\"value\":{},\"producers\":{},\"depth\":{},\"group\":{},\"queue\":{},",
            "\"root_ms\":{},\"io\":\"{}\",\"align\":{},\"prealloc\":{},\"warmup_s\":{},\"duration_s\":{},\"truncated\":{},",
            "\"offered_appends_per_s\":{},\"overloaded\":{},\"unsent_in_window\":{},\"unfinished_at_end\":{},\"schedule_max_lag_ns\":{},\"late_submits\":{},",
            "\"appends\":{},\"appends_per_s\":{:.1},\"payload_mb_per_s\":{:.2},\"write_amplification\":{:.3},\"records_per_write\":{:.2},",
            "\"wa_record_overhead\":{:.3},\"wa_batch_padding\":{:.3},\"segment_header_bytes\":{},\"checkpoint_file_bytes\":{},\"device_write_bytes_in_window\":{},\"device_bytes_per_payload_byte\":{},",
            "\"ack_ns\":{},\"durable_ns\":{},\"not_durable_at_end\":{},\"ack_ns_during_root\":{},\"ack_ns_outside_root\":{},",
            "\"syncs\":{},\"syncs_per_s\":{:.1},\"sync_ns\":{},\"mean_bytes_per_sync\":{:.0},",
            "\"roots\":{},\"root_ns\":{},\"mean_bytes_per_root\":{:.0},",
            "\"unsynced_bytes_max\":{},\"unsynced_bytes_mean\":{:.0},\"queued_max\":{},\"queued_mean\":{:.1},\"queued_bytes_max\":{},",
            "\"batch_records\":{},\"acks_before_durable\":{},\"bg_flush_mib\":{},\"bg_flush_ms\":{},\"flushes\":{},\"age_flushes\":{},\"producer_blocked_fraction\":{:.4},\"segment_pages_resident_fraction\":{},\"segment_pages_checked\":{},\"cpu_cores\":{:.3},\"cpu_us_per_append\":{:.2},\"maxrss\":{}}}"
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
        match (dev0, dev1) { (Some(a), Some(b)) => (b - a).to_string(), _ => "null".to_string() },
        match (dev0, dev1) {
            (Some(a), Some(b)) if completed > 0.0 => format!("{:.3}", (b - a) as f64 / (completed * cfg.value as f64)),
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
        writeln!(f, "start_ns,end_ns,bytes").unwrap();
        for s in &syncs {
            writeln!(f, "{},{},{}", s.start, s.end, s.bytes).unwrap();
        }
        let mut f = File::create(raw.join("series.csv")).unwrap();
        writeln!(f, "t_ns,unsynced_bytes,queued").unwrap();
        for x in &series {
            writeln!(f, "{},{},{}", x.0, x.1, x.2).unwrap();
        }
    }

    for p in sh.created.lock().unwrap().iter() {
        let _ = fs::remove_file(p);
    }
    for n in ["ckpt", "ckpt.tmp"] {
        let _ = fs::remove_file(cfg.dir.join(n));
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
        Some("run") => {
            let contract = match get("contract", "ab").as_str() {
                "bsync1" => Contract::BSync1,
                "bgroup" => Contract::BGroup,
                "ab" => Contract::AB,
                c => panic!("unknown --contract {c}"),
            };
            let producers: usize = get("producers", "1").parse().unwrap();
            let depth: usize = get("depth", "1").parse().unwrap();
            run(Cfg {
                dir,
                contract,
                value: get("value", "1024").parse().unwrap(),
                producers,
                depth,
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
                prealloc: get("prealloc", "no") == "yes",
                raw: m.get("raw").map(PathBuf::from),
                label: get("label", ""),
                bg_flush: get("bg-flush-mib", "0").parse::<u64>().unwrap() << 20,
                bg_flush_ms: get("bg-flush-ms", "0").parse().unwrap(),
                rate: get("rate", "0").parse().unwrap(),
                diskstat: m.get("diskstat").filter(|d| !d.is_empty()).cloned(),
            })
        }
        _ => eprintln!("usage: bench probe --dir D | bench run --dir D --contract bsync1|bgroup|ab [--value N --producers N --depth N --group N --queue N --root-ms N --warmup S --duration S --io buffered|direct --align N --segment-mib N --max-gib N --keep N --prealloc yes|no --raw DIR --label L --bg-flush-mib N --bg-flush-ms N --rate APPENDS_PER_S --diskstat DEV]"),
    }
}
