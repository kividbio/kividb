//! What an `append` to the disk store (`tier::disk`) waits for when it goes on
//! in another segment, and what a round of appends and their sync takes.
//!
//! To compare with the last revision where an `append` made every segment:
//!
//! ```text
//! git worktree add ../before afe60fe788609214a2c47ea3a34466c3c4824c4f
//! cp examples/tier_append_bench.rs ../before/examples/
//! (cd ../before && cargo build --release --example tier_append_bench)
//! cargo build --release --example tier_append_bench
//! mkdir /mnt/disk/bench
//! for repeat in 1 2 3 4 5; do
//!   for at in ../before . . ../before; do
//!     $at/target/release/examples/tier_append_bench suite dir=/mnt/disk/bench \
//!       label=$(basename $(realpath $at)) repeat=$repeat
//!   done
//! done > appends.csv
//! ```
//!
//! The order alternates, since a run finds the disk as the one before left it.
//! A suite takes about a minute, and nothing else may use the disk. One run:
//!
//! ```text
//! tier_append_bench dir=/mnt/disk/bench segments=100 mib_s=80 noise_mib=512
//! ```
//!
//! A `round` appends `round_kib` and waits until that is `durable`. Its time has
//! neither the releases after it, of what is beyond `keep_mib`, nor the engine's
//! own work.
//!
//! - `mib_s`: the rate at which rounds begin, or 0 for no pause. In the output,
//!   what was appended over the whole run, with releases and pauses.
//! - `noise_mib`: the length of a file that is written and synced meanwhile.
//! - `disk_mib`: `maxdisk`. Appends `refused` at it are tried again.
//! - `spares`: how many files of empty segments are kept for the next ones. With 0
//!   every segment has a new file, which grows as it is written. With more there is
//!   no `append_next`, `durable_next` or `round_next`: a file that was used before
//!   does not show when it comes into use.
//! - `files`: how many files to `create`, and a tenth as many to fill and
//!   `remove`, in place of rounds.
//!
//! `append_next` is the longest `append` of each round that went on in another
//! segment. `durable_next` and `round_next` are of the same rounds.
#![allow(clippy::disallowed_methods)]

#[cfg(not(unix))]
fn main() {
    eprintln!("the disk store is for Unix");
}

#[cfg(unix)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "suite") {
        bench::suite(&args[1..]);
    } else {
        println!("{}", bench::COLUMNS);
        bench::run(&bench::Run::of(&args));
    }
}

#[cfg(unix)]
mod bench {
    use kividb::tier::disk::{DiskStore, Options};
    use kividb::tier::identity::TierDir;
    use kividb::tier::{ExtentId, Record, SegmentStore};
    use std::collections::VecDeque;
    use std::fs::File;
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::FileExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::time::{Duration, Instant};

    pub const COLUMNS: &str = "label,repeat,name,what,count,mean_us,p50_us,p90_us,p99_us,max_us,\
        mib_s,refused,segment_mib,len,round_kib,system,cpus,filesystem";

    const SUITE: [&str; 4] = [
        "name=full",
        "name=paced mib_s=64 segments=12",
        "name=busy mib_s=64 segments=12 noise_mib=512",
        "name=files files=100",
    ];

    /// How long a refused append is tried again.
    const REFUSED: Duration = Duration::from_secs(60);

    pub struct Run {
        label: String,
        repeat: String,
        name: String,
        dir: PathBuf,
        segments: u64,
        segment_mib: u32,
        len: u32,
        round_kib: u64,
        keep_mib: u64,
        disk_mib: u64,
        spares: usize,
        mib_s: f64,
        noise_mib: usize,
        files: usize,
    }

    impl Run {
        pub fn of(args: &[String]) -> Run {
            let mut run = Run {
                label: "-".into(),
                repeat: "1".into(),
                name: "one".into(),
                dir: ".".into(),
                segments: 40,
                segment_mib: 64,
                len: 1024,
                round_kib: 4096,
                keep_mib: 512,
                disk_mib: 1 << 20,
                spares: 0,
                mib_s: 0.0,
                noise_mib: 0,
                files: 0,
            };
            for arg in args {
                let (name, value) = arg.split_once('=').expect("name=value");
                match name {
                    "label" => run.label = value.into(),
                    "repeat" => run.repeat = value.into(),
                    "name" => run.name = value.into(),
                    "dir" => run.dir = value.into(),
                    "segments" => run.segments = value.parse().unwrap(),
                    "segment_mib" => run.segment_mib = value.parse().unwrap(),
                    "len" => run.len = value.parse().unwrap(),
                    "round_kib" => run.round_kib = value.parse().unwrap(),
                    "keep_mib" => run.keep_mib = value.parse().unwrap(),
                    "disk_mib" => run.disk_mib = value.parse().unwrap(),
                    "spares" => run.spares = value.parse().unwrap(),
                    "mib_s" => run.mib_s = value.parse().unwrap(),
                    "noise_mib" => run.noise_mib = value.parse().unwrap(),
                    "files" => run.files = value.parse().unwrap(),
                    _ => panic!("no setting is named {name}"),
                }
            }
            assert!(
                run.files != 0 || (run.len != 0 && run.round_kib != 0),
                "a round needs len and round_kib above 0",
            );
            run
        }
    }

    pub fn suite(args: &[String]) {
        println!("{COLUMNS}");
        for run in SUITE {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(run.split(' '))
                .args(args)
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{run}: {errors}");
            let out = String::from_utf8(out.stdout).unwrap();
            out.lines().skip(1).for_each(|line| println!("{line}"));
        }
    }

    pub fn run(run: &Run) {
        let dir = tempfile::Builder::new().prefix("run-").tempdir_in(&run.dir);
        let dir = dir.unwrap();
        let tier = dir.path().join("tier");
        std::fs::create_dir(&tier).unwrap();
        let done = &AtomicBool::new(false);
        std::thread::scope(|scope| {
            let _done = Done(done);
            if run.noise_mib != 0 {
                let noise = File::create(dir.path().join("noise")).unwrap();
                scope.spawn(move || write_until(done, noise, run.noise_mib));
                std::thread::sleep(Duration::from_secs(1));
            }
            match run.files {
                0 => rounds(run, &tier),
                files => make_files(run, &tier, files),
            }
        });
        dir.close().unwrap();
    }

    /// Ends the writer, also when a run panics.
    struct Done<'a>(&'a AtomicBool);

    impl Drop for Done<'_> {
        fn drop(&mut self) {
            self.0.store(true, Relaxed);
        }
    }

    fn write_until(done: &AtomicBool, file: File, mib: usize) {
        let bytes = noise(1 << 20);
        while !done.load(Relaxed) {
            for at in 0..mib {
                file.write_all_at(&bytes, (at as u64) << 20).unwrap();
                if done.load(Relaxed) {
                    return;
                }
            }
            file.sync_all().unwrap();
        }
    }

    /// Bytes that a disk cannot compress.
    fn noise(len: usize) -> Vec<u8> {
        use rand::{RngCore, SeedableRng};
        let mut bytes = vec![0; len];
        rand::rngs::StdRng::seed_from_u64(1).fill_bytes(&mut bytes);
        bytes
    }

    fn rounds(run: &Run, dir: &Path) {
        let mut options = Options::new(run.disk_mib << 20);
        options.spare_files = run.spares;
        options.segment_len = run.segment_mib << 20;
        let store = DiskStore::new(TierDir::create(dir).unwrap(), options, |_| true).unwrap();
        let payload = noise(run.len as usize);
        let mut refused = 0;
        let mut append = |key_hash| {
            let mut until = None;
            loop {
                let record = Record {
                    key_hash,
                    db: 0,
                    kind: 1,
                    payload: &payload,
                };
                let error = match store.append(record) {
                    Ok(id) => return id,
                    Err(e) if e.kind() == ErrorKind::StorageFull => e,
                    Err(e) => panic!("{e}"),
                };
                refused += 1;
                let until = *until.get_or_insert_with(|| Instant::now() + REFUSED);
                assert!(
                    Instant::now() < until,
                    "an append was refused for {REFUSED:?} ({error}): disk_mib={} has to hold \
                     keep_mib={} and some segments of segment_mib={}, and the disk all of that",
                    run.disk_mib,
                    run.keep_mib,
                    run.segment_mib,
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let in_round = (run.round_kib << 10).div_ceil(run.len.into());
        let round_bytes = in_round * u64::from(run.len);
        let most_kept = (run.keep_mib << 20) / u64::from(run.len);
        let in_all = run.segments * u64::from(options.segment_len);
        let mut kept: VecDeque<ExtentId> = VecDeque::new();
        // Not measured: the first append makes its segment on either revision.
        kept.push_back(append(0));
        store.durable(&[kept[0]]).wait().unwrap();
        std::thread::sleep(Duration::from_millis(200));

        // Not grown in a round, which would be part of its time.
        let mut appends = Vec::with_capacity((in_all / u64::from(run.len) + in_round) as usize);
        let (mut durables, mut whole) = (vec![], vec![]);
        let (mut append_next, mut durable_next, mut round_next) = (vec![], vec![], vec![]);
        let (mut segment, mut bytes) = (last_used(dir, options.align), 0);
        let began = Instant::now();
        while bytes < in_all {
            if run.mib_s > 0.0 {
                let due = Duration::from_secs_f64(bytes as f64 / run.mib_s / (1 << 20) as f64);
                std::thread::sleep(due.saturating_sub(began.elapsed()));
            }
            let round = Instant::now();
            let mut ids = Vec::with_capacity(in_round as usize);
            let mut longest = Duration::ZERO;
            for key in 0..in_round {
                let at = Instant::now();
                ids.push(append(key));
                let took = at.elapsed();
                longest = longest.max(took);
                appends.push(took);
            }
            let at = Instant::now();
            store.durable(&ids).wait().unwrap();
            durables.push(at.elapsed());
            whole.push(round.elapsed());
            bytes += round_bytes;

            let last = last_used(dir, options.align);
            if last != segment {
                segment = last;
                append_next.push(longest);
                durable_next.push(*durables.last().unwrap());
                round_next.push(*whole.last().unwrap());
            }
            kept.extend(ids);
            while kept.len() as u64 > most_kept.max(1) {
                store.release(kept.pop_front().unwrap(), run.len);
            }
        }
        let mib_s = bytes as f64 / (1 << 20) as f64 / began.elapsed().as_secs_f64();
        let print = |what, took| line(run, what, took, mib_s, refused);
        print("append", appends);
        let next = run.spares == 0;
        if next {
            print("append_next", append_next);
        }
        print("durable", durables);
        if next {
            print("durable_next", durable_next);
        }
        print("round", whole);
        if next {
            print("round_next", round_next);
        }
    }

    /// The segment in use: the highest number of a file with more than a header.
    /// Numbers can be passed over.
    fn last_used(dir: &Path, align: u32) -> Option<u64> {
        let number = |entry: std::io::Result<std::fs::DirEntry>| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let number = name.strip_prefix("seg-")?.strip_suffix(".dat")?;
            // It may be removed meanwhile.
            let len = entry.metadata().ok()?.len();
            (len > u64::from(align)).then(|| number.parse().unwrap())
        };
        std::fs::read_dir(dir).unwrap().filter_map(number).max()
    }

    fn make_files(run: &Run, dir: &Path, files: usize) {
        let tier = TierDir::create(dir).unwrap();
        let align = Options::new(0).align;
        let bytes = noise(1 << 20);
        let make = || tier.create_segment(align, align).map_err(|e| e.cause);
        let (mut create, mut remove) = (vec![], vec![]);
        // The first one also raises the limit of the numbers, with two syncs more.
        let (first, _) = make().unwrap();
        tier.unlink_segment(first.number).unwrap();
        for _ in 0..files {
            let at = Instant::now();
            let (header, _file) = make().unwrap();
            create.push(at.elapsed());
            tier.unlink_segment(header.number).unwrap();
        }
        for _ in 0..files.div_ceil(10) {
            let (header, mut file) = make().unwrap();
            for _ in 0..run.segment_mib {
                file.write_all(&bytes).unwrap();
            }
            file.sync_all().unwrap();
            let at = Instant::now();
            tier.unlink_segment(header.number).unwrap();
            drop(file);
            remove.push(at.elapsed());
        }
        line(run, "create", create, 0.0, 0);
        line(run, "remove", remove, 0.0, 0);
    }

    fn line(run: &Run, what: &str, mut took: Vec<Duration>, mib_s: f64, refused: u64) {
        took.sort_unstable();
        let us = |took: Duration| took.as_nanos() as f64 / 1000.0;
        let at = |part: f64| {
            let last = took.len().saturating_sub(1);
            let nth = (took.len() as f64 * part) as usize;
            took.get(nth.min(last)).map_or(0.0, |&took| us(took))
        };
        let mean = us(took.iter().sum()) / took.len().max(1) as f64;
        println!(
            "{},{},{},{what},{},{mean:.1},{:.1},{:.1},{:.1},{:.1},{mib_s:.1},{refused},{},{},{},{}-{},{},{}",
            run.label,
            run.repeat,
            run.name,
            took.len(),
            at(0.5),
            at(0.9),
            at(0.99),
            at(1.0),
            run.segment_mib,
            run.len,
            run.round_kib,
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::thread::available_parallelism().map_or(0, |cpus| cpus.get()),
            filesystem(&run.dir),
        );
    }

    /// `?` where there is no `/proc`.
    fn filesystem(dir: &Path) -> String {
        let dir = dir.canonicalize().unwrap();
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mount = mounts
            .lines()
            .map(|line| line.split(' ').collect::<Vec<_>>())
            .filter(|mount| dir.starts_with(mount[1]))
            .max_by_key(|mount| mount[1].len());
        mount.map_or("?".into(), |mount| format!("{} on {}", mount[2], mount[0]))
    }
}
