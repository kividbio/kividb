//! Reads of the disk store (`tier::disk`) from a device, on Linux: for the
//! limits in `tier::reads::ReadLimits`, which are provisional.
//!
//! ```text
//! cargo build --release --example tier_read_bench
//! target/release/examples/tier_read_bench suite dir=/mnt/nvme/bench gib=32 repeats=3 > reads.csv
//! target/release/examples/tier_read_bench dir=/mnt/nvme/bench threads=16 commands=256 sizes=1024
//! ```
//!
//! `dir` is an empty directory on the device; each run fills one of its own in
//! it and removes that again. `suite` runs every configuration of [`suite`], a
//! process each. The machine and the device have to be idle.
//!
//! The reads are to come from the device: the files are dropped from the page
//! cache once they are written, and a page of the system's is asked for once at
//! most. For that, the records right after one that is read are passed over: of
//! long ones, every second is read, and with pages of 64 KiB one of 1 KiB in
//! some sixty. The kernel can still keep or read more than it is asked for, in
//! longer folios or ahead. `device_kib_per_read` says what came from the device:
//! where it is well below the records' size, the run measured the cache. A run
//! ends early, for all that read, when the records for commands or those for
//! snapshots were all asked for (`seconds`): then more `gib` are needed. Reads
//! that fail, refused ones among them, are in `failed` only. `peak_rss_mib` is
//! of the whole process, with the list of the records that are to be read.
//!
//! - `threads`, `admitted`, `budget_mib`, `waiting`: the store's limits. A
//!   record can be nearly as long as a segment (`segment_mib`), and the budget
//!   has to be enough for one.
//! - `commands`: tasks that read one record after another, `pause_us` after
//!   each, with 5 s to be admitted. `now`: threads that do so in place
//!   (`read_now`).
//! - `snapshots`: tasks that read without a pause, with 60 s to be admitted.
//! - `sizes`, `snapshot_sizes`: of the payloads, as `1024:90,65536:10` for nine
//!   in ten of 1 KiB. Each has to fit in a segment.
//! - `direct=1`: `threads` threads that read from the files with nothing in
//!   between, all of one size: what the device gives. They read as the store
//!   does, through the page cache and not with `O_DIRECT`. Not beside
//!   `commands`, `now` or `snapshots`, which read the same files.
#![allow(clippy::disallowed_methods)]

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("the page cache is dropped and counted as Linux does it: run this there");
}

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "suite") {
        bench::suite(&args[1..]);
    } else {
        bench::run(&bench::Run::of(&args));
    }
}

#[cfg(target_os = "linux")]
mod bench {
    use kividb::tier::disk::{DiskStore, Options};
    use kividb::tier::identity::TierDir;
    use kividb::tier::{Expect, ExtentId, Record, SegmentStore};
    use rand::rngs::StdRng;
    use rand::seq::SliceRandom;
    use rand::{Rng, RngCore, SeedableRng};
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::FileExt;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use std::time::{Duration, Instant};

    /// Then [`TIMES`] of the commands (or of `direct`), of the reads in place
    /// and of the snapshots.
    const COLUMNS: &str = "name,direct,threads,admitted,budget_mib,sizes,commands,pause_us,now,\
        snapshots,snapshot_sizes,seconds,cpu_us_per_read,device_kib_per_read,peak_rss_mib,\
        process_threads,filesystem";
    const TIMES: [&str; 6] = ["reads_s", "p50_us", "p95_us", "p99_us", "max_us", "failed"];

    #[derive(Clone)]
    pub struct Run {
        name: String,
        dir: PathBuf,
        gib: f64,
        seconds: f64,
        direct: bool,
        threads: usize,
        admitted: usize,
        budget_mib: u64,
        segment_mib: u32,
        waiting: usize,
        commands: usize,
        pause_us: u64,
        now: usize,
        snapshots: usize,
        sizes: String,
        snapshot_sizes: String,
    }

    impl Run {
        pub fn of(args: &[String]) -> Run {
            let mut run = Run {
                name: "one".into(),
                dir: ".".into(),
                gib: 8.0,
                seconds: 10.0,
                direct: false,
                threads: 64,
                admitted: usize::MAX,
                budget_mib: 64,
                segment_mib: 64,
                waiting: Options::new(0).reads.waiting,
                commands: 0,
                pause_us: 0,
                now: 0,
                snapshots: 0,
                sizes: "1024".into(),
                snapshot_sizes: "1024".into(),
            };
            for arg in args {
                let (name, value) = arg.split_once('=').expect("name=value");
                match name {
                    "name" => run.name = value.into(),
                    "dir" => run.dir = value.into(),
                    "gib" => run.gib = value.parse().unwrap(),
                    "seconds" => run.seconds = value.parse().unwrap(),
                    "direct" => run.direct = value == "1",
                    "threads" => run.threads = value.parse().unwrap(),
                    "admitted" => run.admitted = value.parse().unwrap(),
                    "budget_mib" => run.budget_mib = value.parse().unwrap(),
                    "segment_mib" => run.segment_mib = value.parse().unwrap(),
                    "waiting" => run.waiting = value.parse().unwrap(),
                    "commands" => run.commands = value.parse().unwrap(),
                    "pause_us" => run.pause_us = value.parse().unwrap(),
                    "now" => run.now = value.parse().unwrap(),
                    "snapshots" => run.snapshots = value.parse().unwrap(),
                    "sizes" => run.sizes = value.into(),
                    "snapshot_sizes" => run.snapshot_sizes = value.into(),
                    _ => panic!("no setting is named {name}"),
                }
            }
            run.admitted = run.admitted.min(run.threads);
            run
        }
    }

    /// Every configuration, in an order that changes with each repeat.
    pub fn suite(args: &[String]) {
        let (repeats, args): (Vec<&String>, Vec<&String>) =
            args.iter().partition(|arg| arg.starts_with("repeats="));
        let repeats = repeats.first().map_or(1, |arg| arg[8..].parse().unwrap());
        let mut runs: Vec<String> = Vec::new();
        for threads in [1, 4, 8, 16, 32, 64, 128] {
            for size in [1024, 65536] {
                runs.push(format!(
                    "name=device direct=1 threads={threads} sizes={size}"
                ));
            }
            runs.push(format!("name=workers threads={threads} commands=256"));
        }
        for admitted in [8, 16, 32, 64] {
            runs.push(format!("name=depth admitted={admitted} commands=256"));
        }
        let mixed = "sizes=256:50,1024:30,16384:15,262144:5";
        for threads in [16, 32, 64] {
            runs.push(format!("name=mixed threads={threads} commands=256 {mixed}"));
        }
        for now in [1, 4, 16] {
            runs.push(format!("name=in-place now={now}"));
            runs.push(format!("name=in-place now={now} commands=256"));
        }
        let few = "commands=8 pause_us=2000";
        runs.push(format!("name=snapshot {few}"));
        for threads in [16, 32, 64] {
            runs.push(format!(
                "name=snapshot threads={threads} {few} snapshots=32"
            ));
            runs.push(format!(
                "name=snapshot threads={threads} commands=256 snapshots=32"
            ));
        }
        for budget in [8, 32, 64, 256] {
            runs.push(format!(
                "name=budget segment_mib=8 budget_mib={budget} {few} snapshots=32 snapshot_sizes=4000000"
            ));
        }
        let mut rng = StdRng::seed_from_u64(1);
        println!("repeat,{}", header());
        for repeat in 1..=repeats {
            runs.shuffle(&mut rng);
            for run in &runs {
                let out = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(run.split(' '))
                    .args(&args)
                    .output()
                    .unwrap();
                let errors = String::from_utf8_lossy(&out.stderr);
                assert!(out.status.success(), "{run}: {errors}");
                let out = String::from_utf8(out.stdout).unwrap();
                println!("{repeat},{}", out.lines().last().unwrap());
            }
        }
    }

    fn header() -> String {
        let times = ["", "now_", "snapshot_"].map(|who| TIMES.map(|time| format!(",{who}{time}")));
        format!("{COLUMNS}{}", times.concat().concat())
    }

    struct Sizes(Vec<(u32, u32)>);

    impl Sizes {
        fn of(sizes: &str) -> Sizes {
            let one = |size: &str| match size.split_once(':') {
                Some((size, share)) => (size.parse().unwrap(), share.parse().unwrap()),
                None => (size.parse().unwrap(), 1),
            };
            Sizes(sizes.split(',').map(one).collect())
        }

        fn longest(&self) -> u32 {
            self.0.iter().map(|&(size, _)| size).max().unwrap()
        }

        fn pick(&self, rng: &mut StdRng) -> u32 {
            let mut at = rng.gen_range(0..self.0.iter().map(|(_, share)| share).sum::<u32>());
            for &(size, share) in &self.0 {
                if at < share {
                    return size;
                }
                at -= share;
            }
            unreachable!()
        }
    }

    /// The system's page: the page cache holds no less of a file. The store's
    /// alignment does not follow it.
    fn host_page() -> u32 {
        // SAFETY: no preconditions.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page = u32::try_from(page).ok().filter(|p| p.is_power_of_two());
        page.expect("the system does not say how long its pages are")
    }

    /// The end of a run, for all that read: the others would go on alone, and
    /// every rate is over the whole run.
    struct End {
        until: Instant,
        /// Some records were all asked for.
        out: AtomicBool,
    }

    /// Records in an order of their own, each handed out once.
    struct Records {
        all: Vec<(ExtentId, u32, u64)>,
        next: AtomicUsize,
    }

    impl Records {
        fn next(&self, end: &End) -> Option<(ExtentId, Expect)> {
            if end.out.load(Relaxed) || Instant::now() >= end.until {
                return None;
            }
            let next = self.all.get(self.next.fetch_add(1, Relaxed));
            if next.is_none() {
                end.out.store(true, Relaxed);
            }
            let &(id, len, key_hash) = next?;
            Some((
                id,
                Expect {
                    key_hash,
                    db: 0,
                    len,
                },
            ))
        }
    }

    /// For a store that is to hold this many bytes of records. A segment can be left
    /// half empty by a long record that does not fit. The store keeps an open file for
    /// each segment that its bound has room for, so it is no larger than that.
    fn options_for(bytes: u64, segment_len: u32) -> Options {
        let mut options = Options::new(2 * bytes + 8 * u64::from(segment_len));
        options.segment_len = segment_len;
        options
    }

    fn fill(store: &DiskStore, sizes: &Sizes, bytes: u64, page: u32, rng: &mut StdRng) -> Records {
        let mut noise = vec![0u8; 2 * store.max_payload() as usize];
        rng.fill_bytes(&mut noise);
        let (mut all, mut ids) = (Vec::new(), Vec::new());
        // What was written before may end in the page that this begins in.
        let (mut written, mut next) = (0u64, u64::from(page));
        while written < bytes {
            let len = sizes.pick(rng);
            let from = rng.gen_range(0..noise.len() - len as usize);
            let key_hash = rng.next_u64();
            let id = store
                .append(Record {
                    key_hash,
                    db: 0,
                    kind: 1,
                    payload: &noise[from..from + len as usize],
                })
                .unwrap();
            ids.push(id);
            let end = written + u64::from(len) + 32;
            // A page or more lies between those that are read, wherever they
            // are: what the store adds between records only parts them further.
            // The record's own length does not count, or long ones would be read
            // more often than `sizes` says.
            if written >= next {
                all.push((id, len, key_hash));
                next = end + u64::from(page);
            }
            written = end;
            if ids.len() == 4096 {
                store.durable(&ids).wait().unwrap();
                ids.clear();
            }
        }
        store.durable(&ids).wait().unwrap();
        all.shuffle(rng);
        Records {
            all,
            next: AtomicUsize::new(0),
        }
    }

    fn files(dir: &Path) -> Vec<(File, u64)> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let file = File::open(entry.unwrap().path()).unwrap();
            let len = file.metadata().unwrap().len();
            files.push((file, len));
        }
        files
    }

    fn number_after(path: &str, name: &str) -> u64 {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let line = text.lines().find_map(|line| line.strip_prefix(name));
        let number = line.and_then(|rest| rest.split_whitespace().next());
        number.map_or(0, |number| number.parse().unwrap())
    }

    fn cpu() -> Duration {
        // SAFETY: a struct of numbers, which the call fills in.
        let usage = unsafe {
            let mut usage: libc::rusage = std::mem::zeroed();
            libc::getrusage(libc::RUSAGE_SELF, &mut usage);
            usage
        };
        let of = |t: libc::timeval| {
            Duration::from_secs(t.tv_sec as u64) + Duration::from_micros(t.tv_usec as u64)
        };
        of(usage.ru_utime) + of(usage.ru_stime)
    }

    /// Of the mount that `dir` is in.
    fn filesystem(dir: &Path) -> String {
        let dir = dir.canonicalize().unwrap();
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap();
        let mount = mounts
            .lines()
            .map(|line| line.split(' ').collect::<Vec<_>>())
            .filter(|mount| dir.starts_with(mount[1]))
            .max_by_key(|mount| mount[1].len());
        mount.map_or("?".into(), |mount| format!("{} on {}", mount[2], mount[0]))
    }

    /// Microseconds each, and how many failed.
    #[derive(Default)]
    struct Took(Vec<u32>, usize);

    impl Took {
        fn add(&mut self, start: Instant, ok: bool) {
            match ok {
                true => self.0.push(start.elapsed().as_micros() as u32),
                false => self.1 += 1,
            }
        }

        fn join(&mut self, other: Took) {
            self.0.extend(other.0);
            self.1 += other.1;
        }

        /// [`TIMES`].
        fn columns(mut self, seconds: f64) -> String {
            let last = self.0.len().saturating_sub(1) as f64;
            self.0.sort_unstable();
            let at = |share| self.0.get((last * share) as usize).copied().unwrap_or(0);
            let (p50, p95, p99, max) = (at(0.5), at(0.95), at(0.99), at(1.0));
            let each = self.0.len() as f64 / seconds;
            format!(",{each:.0},{p50},{p95},{p99},{max},{}", self.1)
        }
    }

    async fn read_by_turns(
        store: Arc<DiskStore>,
        records: Arc<Records>,
        end: Arc<End>,
        pause: Duration,
        timeout: Duration,
    ) -> Took {
        let mut took = Took::default();
        while let Some((id, expect)) = records.next(&end) {
            let start = Instant::now();
            let read = store.read(store.pin(id, expect), start + timeout).await;
            took.add(start, read.is_ok());
            if !pause.is_zero() {
                tokio::time::sleep(pause).await;
            }
        }
        took
    }

    fn read_in_place(store: &DiskStore, records: &Records, end: &End) -> Took {
        let mut took = Took::default();
        while let Some((id, expect)) = records.next(end) {
            let start = Instant::now();
            let read = store.read_now(store.pin(id, expect), start + Duration::from_secs(5));
            took.add(start, read.is_ok());
        }
        took
    }

    /// How many reads of `len` bytes a file of `size` has when no two share a
    /// page.
    fn slots(size: u64, len: u32, page: u32) -> u64 {
        let step = u64::from(len.next_multiple_of(page));
        size.checked_sub(len.into())
            .map_or(0, |last| last / step + 1)
    }

    /// The file and the offset of such a read, counted through all files.
    fn place(files: &[(File, u64)], len: u32, page: u32, mut slot: u64) -> (&File, u64) {
        let file = files.iter().find(|&&(_, size)| {
            let here = slots(size, len, page);
            let found = slot < here;
            if !found {
                slot -= here;
            }
            found
        });
        let step = u64::from(len.next_multiple_of(page));
        (&file.unwrap().0, slot * step)
    }

    fn read_directly(
        files: &[(File, u64)],
        len: u32,
        page: u32,
        next: &AtomicUsize,
        until: Instant,
    ) -> Took {
        let mut took = Took::default();
        let slots: u64 = files.iter().map(|&(_, size)| slots(size, len, page)).sum();
        // Every slot once: an odd step, and a power of two of them.
        let slots = 1u64 << slots.max(1).ilog2();
        while Instant::now() < until {
            let at = next.fetch_add(1, Relaxed) as u64;
            if at >= slots {
                break;
            }
            let slot = at.wrapping_mul(0x9E37_79B9_7F4A_7C15) % slots;
            let (file, offset) = place(files, len, page, slot);
            let mut buffer = vec![0u8; len as usize];
            let start = Instant::now();
            let read = file.read_exact_at(&mut buffer, offset);
            took.add(start, read.is_ok());
            std::hint::black_box(buffer);
        }
        took
    }

    pub fn run(run: &Run) {
        let (sizes, snapshot_sizes) = (Sizes::of(&run.sizes), Sizes::of(&run.snapshot_sizes));
        for (name, value) in [("gib", run.gib), ("seconds", run.seconds)] {
            assert!(
                value.is_finite() && value > 0.0,
                "{name}={value}: a number above 0 is needed"
            );
        }
        assert!(
            run.direct || run.commands + run.now + run.snapshots > 0,
            "nothing would read: commands, now, snapshots or direct=1 is needed"
        );
        assert!(
            !run.direct || (sizes.0.len() == 1 && sizes.longest() > 0),
            "direct=1 takes one size, above 0"
        );
        assert!(
            !run.direct || (run.commands, run.now, run.snapshots) == (0, 0, 0),
            "direct=1 takes no commands, now or snapshots: they read the same files"
        );
        let page = host_page();
        // It is removed on a panic too.
        let made = tempfile::Builder::new()
            .prefix("tier-read-bench-")
            .tempdir_in(&run.dir)
            .unwrap();
        let dir = made.path();
        let all_bytes = (run.gib * f64::from(1 << 30)) as u64;
        let mut options = options_for(all_bytes, run.segment_mib << 20);
        options.reads.threads = run.threads;
        options.reads.admitted = run.admitted;
        options.reads.bytes = run.budget_mib << 20;
        options.reads.waiting = run.waiting;
        let store = DiskStore::new(TierDir::create(dir).unwrap(), options, |_| true);
        let store = Arc::new(store.unwrap());
        let (longest, most) = (
            sizes.longest().max(snapshot_sizes.longest()),
            store.max_payload(),
        );
        assert!(
            longest <= most,
            "a payload of {longest} bytes does not fit: with segment_mib={}, {most} is the most",
            run.segment_mib
        );
        let mut rng = StdRng::seed_from_u64(7);
        let bytes = all_bytes / if run.snapshots > 0 { 2 } else { 1 };
        let records = Arc::new(fill(&store, &sizes, bytes, page, &mut rng));
        let others = Arc::new(match run.snapshots {
            0 => Records {
                all: Vec::new(),
                next: AtomicUsize::new(0),
            },
            _ => fill(&store, &snapshot_sizes, bytes, page, &mut rng),
        });
        assert!(
            !records.all.is_empty() && (run.snapshots == 0 || !others.all.is_empty()),
            "gib={} is too little for a record to read",
            run.gib
        );
        let files = files(dir);
        for (file, _) in &files {
            // SAFETY: a call about an open file.
            unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
        }
        // The highest memory use starts anew.
        let _ = std::fs::write("/proc/self/clear_refs", "5");

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .unwrap();
        let [mut took, mut in_place, mut theirs] = [(); 3].map(|()| Took::default());
        let device = || number_after("/proc/self/io", "read_bytes:");
        let (device_before, cpu_before, start) = (device(), cpu(), Instant::now());
        let until = start + Duration::from_secs_f64(run.seconds);
        let end = Arc::new(End {
            until,
            out: AtomicBool::new(false),
        });
        let mut threads = 0;
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let len = sizes.0[0].0;
            let (files, next) = (&files, &next);
            let direct: Vec<_> = (0..if run.direct { run.threads } else { 0 })
                .map(|_| scope.spawn(move || read_directly(files, len, page, next, until)))
                .collect();
            let (store, records, end) = (&store, &records, &end);
            let now: Vec<_> = (0..run.now)
                .map(|_| scope.spawn(|| read_in_place(store, records, end)))
                .collect();
            let task = |records: &Arc<Records>, pause, seconds| {
                let timeout = Duration::from_secs(seconds);
                let (store, records, end) = (store.clone(), records.clone(), end.clone());
                runtime.spawn(read_by_turns(store, records, end, pause, timeout))
            };
            let pause = Duration::from_micros(run.pause_us);
            let commands: Vec<_> = (0..run.commands).map(|_| task(records, pause, 5)).collect();
            let snapshots: Vec<_> = (0..run.snapshots)
                .map(|_| task(&others, Duration::ZERO, 60))
                .collect();
            threads = number_after("/proc/self/status", "Threads:");
            for thread in direct {
                took.join(thread.join().unwrap());
            }
            for thread in now {
                in_place.join(thread.join().unwrap());
            }
            runtime.block_on(async {
                for task in commands {
                    took.join(task.await.unwrap());
                }
                for task in snapshots {
                    theirs.join(task.await.unwrap());
                }
            });
        });
        let seconds = start.elapsed().as_secs_f64();
        let reads = (took.0.len() + in_place.0.len() + theirs.0.len()).max(1) as f64;
        let cpu = (cpu() - cpu_before).as_secs_f64() * 1e6 / reads;
        let device = (device() - device_before) as f64 / 1024.0 / reads;
        let peak = number_after("/proc/self/status", "VmHWM:") / 1024;
        println!("{}", header());
        println!(
            "{},{},{},{},{},{},{},{},{},{},{},{seconds:.1},{cpu:.1},{device:.1},{peak},{threads},{}{}{}{}",
            run.name,
            run.direct,
            run.threads,
            run.admitted,
            run.budget_mib,
            run.sizes.replace(',', " "),
            run.commands,
            run.pause_us,
            run.now,
            run.snapshots,
            run.snapshot_sizes.replace(',', " "),
            filesystem(dir),
            took.columns(seconds),
            in_place.columns(seconds),
            theirs.columns(seconds),
        );
        drop(store);
        made.close().unwrap();
    }

    /// `cargo test --example tier_read_bench`
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::collections::{HashMap, HashSet};

        const PAGES: [u32; 3] = [4096, 16384, 65536];

        /// Of each record in the files, by the hash of its key: the pages that
        /// it lies in.
        fn pages(dir: &Path, page: u32) -> HashMap<u64, Vec<(usize, usize)>> {
            // Of the header and of batches, whatever `page` is.
            const ALIGN: usize = 4096;
            let page = page as usize;
            let mut pages = HashMap::new();
            for (n, entry) in std::fs::read_dir(dir).unwrap().enumerate() {
                let bytes = std::fs::read(entry.unwrap().path()).unwrap();
                let mut at = ALIGN;
                while let Some(header) = bytes.get(at..at + 28) {
                    // Zeros end a batch.
                    if header[..4] != *b"KVR2" {
                        at = (at + 1).next_multiple_of(ALIGN);
                        continue;
                    }
                    let key_hash = u64::from_le_bytes(header[12..20].try_into().unwrap());
                    let len = u32::from_le_bytes(header[24..28].try_into().unwrap());
                    let end = at + len as usize + 32;
                    let its = (at / page..=(end - 1) / page).map(|page| (n, page));
                    pages.insert(key_hash, its.collect());
                    at = end;
                }
            }
            pages
        }

        fn have_the_sizes_asked_for(records: &Records, asked: &str) {
            let sizes = Sizes::of(asked);
            let shares: u32 = sizes.0.iter().map(|(_, share)| share).sum();
            for (size, share) in sizes.0 {
                let read = records.all.iter().filter(|(_, len, _)| *len == size);
                let (got, share) = (
                    read.count() as f64 / records.all.len() as f64,
                    f64::from(share) / f64::from(shares),
                );
                assert!((got - share).abs() < 0.03, "{asked}: {got} are of {size}");
            }
        }

        #[test]
        fn records_that_are_read_share_no_page_and_have_the_sizes_asked_for() {
            // For commands and for snapshots, one after the other in a store.
            let filled = [
                [(8, "1024"), (16, "65536")],
                [(8, "4064"), (8, "3000")],
                [(64, "256:50,1024:30,16384:15,262144:5"), (16, "1048576")],
            ];
            for (page, filled) in PAGES.iter().flat_map(|&page| filled.map(|f| (page, f))) {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("tier");
                std::fs::create_dir(&path).unwrap();
                let bytes = filled.iter().map(|(mib, _)| mib << 20).sum();
                let options = options_for(bytes, 5 << 20);
                let store =
                    DiskStore::new(TierDir::create(&path).unwrap(), options, |_| true).unwrap();
                let mut rng = StdRng::seed_from_u64(7);
                let records = filled.map(|(mib, asked)| {
                    let records = fill(&store, &Sizes::of(asked), mib << 20, page, &mut rng);
                    have_the_sizes_asked_for(&records, asked);
                    records
                });
                let pages = pages(&path, page);
                let segments: HashSet<_> = pages.values().map(|its| its[0].0).collect();
                assert!(segments.len() > 1, "one segment has no boundary");
                let mut seen = HashSet::new();
                for (_, _, key_hash) in records.iter().flat_map(|records| &records.all) {
                    for its in &pages[key_hash] {
                        assert!(
                            seen.insert(its),
                            "{filled:?}: {its:?}, of {page} bytes, is asked for twice"
                        );
                    }
                }
            }
        }

        #[test]
        fn direct_reads_share_no_page() {
            // The first has one record of a million bytes and no room for more.
            let files =
                [1_007_616, 5 << 20, 73728, 512].map(|size| (tempfile::tempfile().unwrap(), size));
            for (page, len) in PAGES
                .iter()
                .flat_map(|&page| [1024, 4096, 16385, 65536, 1_000_000].map(|len| (page, len)))
            {
                let mut seen = HashSet::new();
                let mut read = [0; 4];
                for slot in 0..files.iter().map(|&(_, size)| slots(size, len, page)).sum() {
                    let (file, offset) = place(&files, len, page, slot);
                    let same = |(f, _): &(File, u64)| std::ptr::eq(f, file);
                    let n = files.iter().position(same).unwrap();
                    let end = offset + u64::from(len);
                    assert!(end <= files[n].1, "{len} at {offset} is past the end");
                    for its in offset / u64::from(page)..=(end - 1) / u64::from(page) {
                        assert!(
                            seen.insert((n, its)),
                            "{len}: {its}, of {page} bytes, is asked for twice"
                        );
                    }
                    read[n] += 1;
                }
                assert!(read[0] > 0 && read[1] > 0, "{len}, {page}: {read:?}");
                assert_eq!(read[3], 0);
            }
        }

        fn refusal(run: impl FnOnce() + std::panic::UnwindSafe) -> Result<(), String> {
            std::panic::catch_unwind(run).map_err(|e| match e.downcast::<String>() {
                Ok(error) => *error,
                Err(e) => e.downcast::<&str>().unwrap().to_string(),
            })
        }

        fn run_with(settings: &str) -> Result<(), String> {
            let dir = tempfile::tempdir().unwrap();
            let mut args: Vec<_> = settings.split(' ').map(String::from).collect();
            args.push(format!("dir={}", dir.path().display()));
            let run = refusal(|| run(&Run::of(&args)));
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "it is removed");
            run
        }

        #[test]
        fn direct_reads_are_the_only_ones() {
            let small = "gib=0.01 seconds=0.1 segment_mib=1 threads=2";
            for runs in [
                "direct=1",
                "direct=1 sizes=65536",
                "commands=1 now=1 snapshots=1",
                "commands=1 sizes=1024:1,2048:1",
            ] {
                run_with(&format!("{small} {runs}")).unwrap();
            }
            for (refused, why) in [
                ("commands=1", "takes no commands"),
                ("now=1", "takes no commands"),
                ("snapshots=1", "takes no commands"),
                ("commands=1 now=1 snapshots=1", "takes no commands"),
                ("sizes=1024:1,2048:1", "takes one size"),
            ] {
                // Nothing can be made in it: they are refused before that.
                let args = format!("{small} direct=1 {refused} dir=/proc/none");
                let args: Vec<_> = args.split(' ').map(String::from).collect();
                let error = refusal(|| run(&Run::of(&args)));
                assert!(error.unwrap_err().contains(why), "{refused}");
            }
        }

        #[test]
        fn all_reads_end_when_records_of_a_kind_run_out() {
            let dir = tempfile::tempdir().unwrap();
            let options = options_for(5 << 20, 5 << 20);
            let store = DiskStore::new(TierDir::create(dir.path()).unwrap(), options, |_| true);
            let (store, sizes) = (store.unwrap(), Sizes::of("1024"));
            let mut rng = StdRng::seed_from_u64(7);
            let [few, many] = [1, 4].map(|mib| fill(&store, &sizes, mib << 20, 4096, &mut rng));
            let until = Instant::now() + Duration::from_secs(600);
            let end = End {
                until,
                out: AtomicBool::new(false),
            };
            assert_eq!(read_in_place(&store, &few, &end).0.len(), few.all.len());
            assert_eq!(read_in_place(&store, &many, &end).0.len(), 0);
        }

        #[test]
        fn a_run_that_cannot_measure_is_refused_and_leaves_nothing() {
            let small = "segment_mib=1 threads=2";
            for (refused, why) in [
                ("commands=1 gib=0", "gib=0: a number"),
                ("commands=1 gib=-1", "gib=-1: a number"),
                ("commands=1 gib=NaN", "gib=NaN: a number"),
                ("commands=1 gib=inf", "gib=inf: a number"),
                ("commands=1 gib=0.01 seconds=0", "seconds=0: a number"),
                ("commands=1 gib=0.01 seconds=NaN", "seconds=NaN: a number"),
                ("commands=1 gib=0.000001", "too little"),
                (
                    "commands=1 gib=0.001 snapshots=1 snapshot_sizes=1000000",
                    "too little",
                ),
                ("gib=0.01", "nothing would read"),
                ("gib=0.01 direct=1 sizes=0", "above 0"),
                // The store refuses this one.
                (
                    "commands=1 gib=0.01 segment_mib=8 budget_mib=1",
                    "InvalidInput",
                ),
            ] {
                let error = run_with(&format!("{small} {refused}")).unwrap_err();
                assert!(error.contains(why), "{refused}: {error}");
            }
        }

        #[test]
        fn sizes_that_do_not_fit_are_refused() {
            const MOST: u32 = (1 << 20) - 4096 - 32;
            let small = "gib=0.01 seconds=0.1 segment_mib=1 threads=2";
            for name in ["sizes", "snapshot_sizes"] {
                let with = |sizes: &str| {
                    run_with(&format!("{small} commands=1 snapshots=1 {name}={sizes}"))
                };
                with(&MOST.to_string()).unwrap();
                with(&format!("1024:9,{MOST}:1")).unwrap();
                for refused in [format!("{}", MOST + 1), format!("1024:9,{}:1", MOST + 1)] {
                    let error = with(&refused).unwrap_err();
                    assert!(error.contains(&format!("{} bytes", MOST + 1)), "{error}");
                }
            }
        }
    }
}
