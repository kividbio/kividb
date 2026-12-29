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
//! process each. The machine has to be idle.
//!
//! What is read is not in the page cache: the files are dropped from it once
//! they are written, and a page is asked for once at most. `device_kib_per_read`
//! says what came from the device: where it is well below the records' size, the
//! run measured the cache. A run ends early when every page was asked for
//! (`seconds`): then more `gib` are needed.
//!
//! - `threads`, `admitted`, `budget_mib`, `waiting`: the store's limits. A
//!   record can be nearly as long as a segment (`segment_mib`), and the budget
//!   has to be enough for one.
//! - `commands`: tasks that read one record after another, `pause_us` after
//!   each, with 5 s to be admitted. `now`: threads that do so in place
//!   (`read_now`).
//! - `snapshots`: tasks that read without a pause, with 60 s to be admitted.
//! - `sizes`, `snapshot_sizes`: of the payloads, as `1024:90,65536:10` for nine
//!   in ten of 1 KiB.
//! - `direct=1`: `threads` threads that read from the files with nothing in
//!   between: what the device gives.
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
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use std::time::{Duration, Instant};

    const PAGE: u32 = 4096;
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

    /// Records in an order of their own, each handed out once.
    struct Records {
        all: Vec<(ExtentId, u32, u64)>,
        next: AtomicUsize,
    }

    impl Records {
        fn next(&self) -> Option<(ExtentId, Expect)> {
            let &(id, len, key_hash) = self.all.get(self.next.fetch_add(1, Relaxed))?;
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

    fn fill(store: &DiskStore, sizes: &str, bytes: u64, rng: &mut StdRng) -> Records {
        let sizes = Sizes::of(sizes);
        let mut noise = vec![0u8; 2 * store.max_payload() as usize];
        rng.fill_bytes(&mut noise);
        let (mut all, mut ids) = (Vec::new(), Vec::new());
        let (mut written, mut page) = (0u64, u64::MAX);
        while written < bytes {
            let len = sizes.pick(rng).min(store.max_payload());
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
            // Of the records in one page, the first is read.
            let its = written / u64::from(PAGE);
            if its != page || len >= PAGE {
                all.push((id, len, key_hash));
                page = its;
            }
            written += u64::from(len) + 32;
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
        until: Instant,
        pause: Duration,
        timeout: Duration,
    ) -> Took {
        let mut took = Took::default();
        while Instant::now() < until
            && let Some((id, expect)) = records.next()
        {
            let start = Instant::now();
            let read = store.read(store.pin(id, expect), start + timeout).await;
            took.add(start, read.is_ok());
            if !pause.is_zero() {
                tokio::time::sleep(pause).await;
            }
        }
        took
    }

    fn read_in_place(store: &DiskStore, records: &Records, until: Instant) -> Took {
        let mut took = Took::default();
        while Instant::now() < until
            && let Some((id, expect)) = records.next()
        {
            let start = Instant::now();
            let read = store.read_now(store.pin(id, expect), start + Duration::from_secs(5));
            took.add(start, read.is_ok());
        }
        took
    }

    fn read_directly(files: &[(File, u64)], len: u32, next: &AtomicUsize, until: Instant) -> Took {
        let mut took = Took::default();
        let step = u64::from(len.next_multiple_of(PAGE));
        let slots: u64 = files.iter().map(|(_, size)| size / step).sum();
        // Every slot once: an odd step, and a power of two of them.
        let slots = 1u64 << slots.max(1).ilog2();
        while Instant::now() < until {
            let at = next.fetch_add(1, Relaxed) as u64;
            if at >= slots {
                break;
            }
            let mut slot = at.wrapping_mul(0x9E37_79B9_7F4A_7C15) % slots;
            let file = files.iter().find(|(_, size)| {
                let here = size / step;
                let found = slot < here;
                if !found {
                    slot -= here;
                }
                found
            });
            let mut buffer = vec![0u8; len as usize];
            let start = Instant::now();
            let read = file.unwrap().0.read_exact_at(&mut buffer, slot * step);
            took.add(start, read.is_ok());
            std::hint::black_box(buffer);
        }
        took
    }

    pub fn run(run: &Run) {
        let dir = run
            .dir
            .join(format!("tier-read-bench-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut options = Options::new(u64::MAX);
        options.segment_len = run.segment_mib << 20;
        options.reads.threads = run.threads;
        options.reads.admitted = run.admitted;
        options.reads.bytes = run.budget_mib << 20;
        options.reads.waiting = run.waiting;
        let store = DiskStore::new(TierDir::create(&dir).unwrap(), options, |_| true);
        let store = Arc::new(store.unwrap());
        let mut rng = StdRng::seed_from_u64(7);
        let bytes = (run.gib * f64::from(1 << 30)) as u64 / if run.snapshots > 0 { 2 } else { 1 };
        let records = Arc::new(fill(&store, &run.sizes, bytes, &mut rng));
        let others = Arc::new(match run.snapshots {
            0 => Records {
                all: Vec::new(),
                next: AtomicUsize::new(0),
            },
            _ => fill(&store, &run.snapshot_sizes, bytes, &mut rng),
        });
        let files = files(&dir);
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
        let mut threads = 0;
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let len = Sizes::of(&run.sizes).0[0].0;
            let (files, next) = (&files, &next);
            let direct: Vec<_> = (0..if run.direct { run.threads } else { 0 })
                .map(|_| scope.spawn(move || read_directly(files, len, next, until)))
                .collect();
            let (store, records) = (&store, &records);
            let now: Vec<_> = (0..run.now)
                .map(|_| scope.spawn(|| read_in_place(store, records, until)))
                .collect();
            let task = |records: &Arc<Records>, pause, seconds| {
                let timeout = Duration::from_secs(seconds);
                let (store, records) = (store.clone(), records.clone());
                runtime.spawn(read_by_turns(store, records, until, pause, timeout))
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
            filesystem(&dir),
            took.columns(seconds),
            in_place.columns(seconds),
            theirs.columns(seconds),
        );
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
