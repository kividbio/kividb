use crate::check::Mark;
use crate::disk::Disk;
use crate::rng::Rng;
use std::collections::BTreeMap;
use std::io;

pub const SECTOR: u64 = 512;

#[derive(Clone, Debug)]
pub enum Op {
    Create { name: String, ino: usize },
    Write { ino: usize, off: u64, data: Vec<u8> },
    // A failed sync leaves its writes "in limbo": they may or may not reach the media, and a
    // later successful sync does not prove them. With `lost`, the device dropped them.
    Sync { ino: usize, ok: bool, lost: bool },
    SyncDir { dir: String },
    // The directory sync failed: its pending operations may or may not survive, and later
    // directory syncs don't cover them.
    SyncDirFailed { dir: String },
    Rename { from: String, to: String },
    Unlink { name: String },
    Mark(Mark),
}

#[derive(Clone, Default)]
pub struct Faults {
    pub enabled: bool,
    pub seg_write_fault_pct: u32,
    pub seg_sync_fail_pct: u32,
    pub store_dir_sync_fail_pct: u32,
    pub lose_on_failed_sync: bool,
    /// (name prefix, n): the n-th sync of a file with that prefix fails.
    pub fail_sync_at: Vec<(String, u64)>,
    pub sync_counts: BTreeMap<String, u64>,
}

pub struct ModelDisk {
    files: Vec<Vec<u8>>,
    dir: BTreeMap<String, usize>,
    unsynced: Vec<(usize, u64, u64)>,
    pub log: Vec<Op>,
    /// Operations before this index only rebuild a starting state; they are not crash points.
    pub base_len: usize,
    pub faults: Faults,
    rng: Rng,
}

fn eio() -> io::Error {
    io::Error::new(io::ErrorKind::Other, "EIO (injected)")
}

impl ModelDisk {
    pub fn new(seed: u64) -> Self {
        ModelDisk {
            files: Vec::new(),
            dir: BTreeMap::new(),
            unsynced: Vec::new(),
            log: Vec::new(),
            base_len: 0,
            faults: Faults::default(),
            rng: Rng::new(seed ^ 0xD15C),
        }
    }

    /// A disk whose files are all durable. The log replays them, so crashes during whatever runs
    /// next (recovery, say) can be enumerated from this starting point.
    fn from_parts(dir: BTreeMap<String, Vec<u8>>, seed: u64) -> Self {
        let mut d = ModelDisk::new(seed);
        for (name, content) in dir {
            let ino = d.files.len();
            d.dir.insert(name.clone(), ino);
            d.log.push(Op::Create { name, ino });
            if !content.is_empty() {
                d.log.push(Op::Write { ino, off: 0, data: content.clone() });
            }
            d.log.push(Op::Sync { ino, ok: true, lost: false });
            d.files.push(content);
        }
        d.log.push(Op::SyncDir { dir: String::new() });
        d.log.push(Op::SyncDir { dir: "store".into() });
        d.base_len = d.log.len();
        d
    }

    /// The files as the running process sees them: a restart without a crash.
    pub fn clean_copy(&self) -> ModelDisk {
        let dir = self.dir.iter().map(|(n, &i)| (n.clone(), self.files[i].clone())).collect();
        ModelDisk::from_parts(dir, 1)
    }

    fn ino(&self, name: &str) -> io::Result<usize> {
        self.dir.get(name).copied().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, name.to_string()))
    }

    fn should_fail_sync(&mut self, name: &str) -> bool {
        let mut prefixes: Vec<String> = ["store/", "aof", "ckpt", "f"].iter().map(|p| p.to_string()).collect();
        prefixes.extend(self.faults.fail_sync_at.iter().map(|(p, _)| p.clone()));
        prefixes.sort();
        prefixes.dedup();
        for p in prefixes.iter().filter(|p| name.starts_with(p.as_str())) {
            *self.faults.sync_counts.entry(p.clone()).or_insert(0) += 1;
        }
        let mut fail = false;
        for (prefix, nth) in &self.faults.fail_sync_at {
            if name.starts_with(prefix.as_str()) && self.faults.sync_counts.get(prefix) == Some(nth) {
                fail = true;
            }
        }
        if self.faults.enabled && name.starts_with("store/") && self.rng.chance(self.faults.seg_sync_fail_pct) {
            fail = true;
        }
        fail
    }

    pub fn count_syncs(&self, prefix: &str) -> u64 {
        self.faults.sync_counts.get(prefix).copied().unwrap_or(0)
    }
}

impl Disk for ModelDisk {
    fn create(&mut self, name: &str) -> io::Result<()> {
        if self.dir.contains_key(name) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, name.to_string()));
        }
        let ino = self.files.len();
        self.files.push(Vec::new());
        self.dir.insert(name.to_string(), ino);
        self.log.push(Op::Create { name: name.to_string(), ino });
        Ok(())
    }

    fn write_at(&mut self, name: &str, off: u64, data: &[u8]) -> io::Result<usize> {
        let ino = self.ino(name)?;
        let mut n = data.len();
        let mut err = None;
        if self.faults.enabled && name.starts_with("store/") && self.rng.chance(self.faults.seg_write_fault_pct) {
            match self.rng.below(3) {
                0 if n > 1 => n = 1 + self.rng.below(n as u64 - 1) as usize,
                1 => {
                    n = self.rng.below(n as u64) as usize;
                    err = Some(eio());
                }
                _ => return Err(io::Error::new(io::ErrorKind::Other, "ENOSPC (injected)")),
            }
        }
        if n > 0 {
            let f = &mut self.files[ino];
            let end = off as usize + n;
            if f.len() < end {
                f.resize(end, 0);
            }
            f[off as usize..end].copy_from_slice(&data[..n]);
            self.log.push(Op::Write { ino, off, data: data[..n].to_vec() });
            self.unsynced.push((ino, off, n as u64));
        }
        match err {
            Some(e) => Err(e),
            None => Ok(n),
        }
    }

    fn read_at(&mut self, name: &str, off: u64, len: usize) -> io::Result<Vec<u8>> {
        let f = &self.files[self.ino(name)?];
        let start = (off as usize).min(f.len());
        let end = (off as usize + len).min(f.len());
        Ok(f[start..end].to_vec())
    }

    fn len(&mut self, name: &str) -> io::Result<u64> {
        Ok(self.files[self.ino(name)?].len() as u64)
    }

    fn sync_data(&mut self, name: &str) -> io::Result<()> {
        let ino = self.ino(name)?;
        let fail = self.should_fail_sync(name);
        let lost = fail && self.faults.lose_on_failed_sync;
        if lost {
            for &(i, off, n) in &self.unsynced {
                if i == ino {
                    self.files[ino][off as usize..(off + n) as usize].fill(0);
                }
            }
        }
        self.unsynced.retain(|&(i, _, _)| i != ino);
        self.log.push(Op::Sync { ino, ok: !fail, lost });
        if fail {
            Err(eio())
        } else {
            Ok(())
        }
    }

    fn sync_dir(&mut self, dir: &str) -> io::Result<()> {
        if self.faults.enabled && dir == "store" && self.rng.chance(self.faults.store_dir_sync_fail_pct) {
            self.log.push(Op::SyncDirFailed { dir: dir.to_string() });
            return Err(eio());
        }
        self.log.push(Op::SyncDir { dir: dir.to_string() });
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let ino = self.ino(from)?;
        self.dir.remove(from);
        self.dir.insert(to.to_string(), ino);
        self.log.push(Op::Rename { from: from.to_string(), to: to.to_string() });
        Ok(())
    }

    fn unlink(&mut self, name: &str) -> io::Result<()> {
        self.ino(name)?;
        self.dir.remove(name);
        self.log.push(Op::Unlink { name: name.to_string() });
        Ok(())
    }

    fn list(&mut self, dir: &str) -> Vec<String> {
        self.dir.keys().filter(|n| dir_of(n) == dir).cloned().collect()
    }

    fn exists(&mut self, name: &str) -> bool {
        self.dir.contains_key(name)
    }

    fn mark(&mut self, m: &Mark) {
        self.log.push(Op::Mark(m.clone()));
    }
}

/// How directory operations not yet covered by a directory sync may survive a crash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DirOrder {
    /// Per directory, in issue order (a prefix): what a journaling filesystem usually gives
    /// within one filesystem. Separate directories are independent, as on separate filesystems.
    Ordered,
    /// Any subset: all POSIX promises without a directory sync.
    Weak,
}

pub struct Crash {
    pub disk: ModelDisk,
    pub mark: Mark,
    pub choice: String,
    /// Whether every state possible at this crash point was generated.
    pub exhaustive: bool,
}

/// Positions after which a crash is worth trying. A marker doesn't change the disk but strengthens
/// the promise, so a point is taken after every run of markers, never just before one.
pub fn crash_points(log: &[Op]) -> Vec<usize> {
    crash_points_from(log, 0)
}

pub fn crash_points_from(log: &[Op], start: usize) -> Vec<usize> {
    (start..=log.len()).filter(|&p| p == log.len() || !matches!(log[p], Op::Mark(_))).collect()
}

pub fn dir_of(name: &str) -> &str {
    name.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn dir_of_op(op: &Op) -> &str {
    match op {
        Op::Create { name, .. } | Op::Unlink { name } => dir_of(name),
        Op::Rename { from, .. } => dir_of(from),
        _ => "",
    }
}

#[derive(Clone)]
struct W {
    seq: usize,
    ino: usize,
    off: u64,
    data: Vec<u8>,
}

fn apply_dir(dir: &mut BTreeMap<String, usize>, op: &Op) {
    match op {
        Op::Create { name, ino } => {
            dir.insert(name.clone(), *ino);
        }
        Op::Rename { from, to } => {
            if let Some(i) = dir.remove(from) {
                dir.insert(to.clone(), i);
            }
        }
        Op::Unlink { name } => {
            dir.remove(name);
        }
        _ => {}
    }
}

/// States the disk may be in after a crash right after `log[..upto]`.
/// Synced data and synced directory entries always survive; each unsynced 512-byte piece of a
/// write, and each unsynced directory operation (per `order`), may or may not.
pub fn crash_states(log: &[Op], upto: usize, order: DirOrder, budget: usize, rng: &mut Rng) -> Vec<Crash> {
    let mut durable: Vec<W> = Vec::new();
    let mut pending: Vec<W> = Vec::new();
    let mut limbo: Vec<W> = Vec::new();
    let mut ddir: BTreeMap<String, usize> = BTreeMap::new();
    let mut pdir: Vec<Op> = Vec::new();
    let mut dir_limbo: Vec<Op> = Vec::new();
    let mut mark = Mark::default();

    for (seq, op) in log[..upto].iter().enumerate() {
        match op {
            Op::Create { .. } | Op::Rename { .. } | Op::Unlink { .. } => pdir.push(op.clone()),
            Op::Write { ino, off, data } => pending.push(W { seq, ino: *ino, off: *off, data: data.clone() }),
            Op::Sync { ino, ok, lost } => {
                let (mine, rest): (Vec<W>, Vec<W>) = pending.drain(..).partition(|w| w.ino == *ino);
                pending = rest;
                if *ok {
                    durable.extend(mine);
                } else if !*lost {
                    limbo.extend(mine);
                }
            }
            Op::SyncDir { dir } => {
                let (mine, rest): (Vec<Op>, Vec<Op>) = pdir.drain(..).partition(|o| dir_of_op(o) == dir);
                pdir = rest;
                for d in mine {
                    apply_dir(&mut ddir, &d);
                }
            }
            Op::SyncDirFailed { dir } => {
                let (mine, rest): (Vec<Op>, Vec<Op>) = pdir.drain(..).partition(|o| dir_of_op(o) == dir);
                pdir = rest;
                dir_limbo.extend(mine);
            }
            Op::Mark(m) => mark = m.clone(),
        }
    }

    let mut pieces: Vec<W> = Vec::new();
    for w in pending.iter().chain(limbo.iter()) {
        let mut pos = 0usize;
        while pos < w.data.len() {
            let abs = w.off + pos as u64;
            let room = (SECTOR - abs % SECTOR) as usize;
            let n = room.min(w.data.len() - pos);
            pieces.push(W { seq: w.seq, ino: w.ino, off: abs, data: w.data[pos..pos + n].to_vec() });
            pos += n;
        }
    }

    // Directory operations left in limbo by a failed directory sync are independent maybes:
    // they become one more group each, in either order model.
    let first_limbo = pdir.len();
    pdir.extend(dir_limbo);
    let u = pieces.len();
    let d = pdir.len();
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, op) in pdir.iter().enumerate() {
        let key = if i >= first_limbo { format!("limbo{i}") } else { dir_of_op(op).to_string() };
        groups.entry(key).or_default().push(i);
    }
    let groups: Vec<Vec<usize>> = groups.into_values().collect();
    let dir_options: u128 = match order {
        DirOrder::Ordered => groups.iter().map(|g| g.len() as u128 + 1).product(),
        DirOrder::Weak => 1u128 << d.min(100),
    };
    let total = dir_options.saturating_mul(1u128 << u.min(100));
    let exhaustive = total <= budget as u128;
    let ordered_mask = |lens: &[usize]| -> Vec<bool> {
        let mut m = vec![false; d];
        for (g, &n) in groups.iter().zip(lens) {
            for &i in &g[..n] {
                m[i] = true;
            }
        }
        m
    };

    let mut choices: Vec<(Vec<bool>, Vec<bool>)> = Vec::new();
    if exhaustive {
        for ds in 0..dir_options {
            let dm = match order {
                DirOrder::Ordered => {
                    let mut rest = ds;
                    let lens: Vec<usize> = groups
                        .iter()
                        .map(|g| {
                            let radix = g.len() as u128 + 1;
                            let n = (rest % radix) as usize;
                            rest /= radix;
                            n
                        })
                        .collect();
                    ordered_mask(&lens)
                }
                DirOrder::Weak => (0..d).map(|i| ds >> i & 1 == 1).collect(),
            };
            for pm in 0..(1u128 << u) {
                choices.push((dm.clone(), (0..u).map(|i| pm >> i & 1 == 1).collect()));
            }
        }
    } else {
        choices.push((vec![true; d], vec![true; u]));
        choices.push((vec![false; d], vec![false; u]));
        // Single deviations from "everything survived" and "nothing unsynced survived" catch
        // bugs that one lost or one stray write exposes; random sampling rarely produces them.
        let mut singles: Vec<(Vec<bool>, Vec<bool>)> = Vec::new();
        for i in 0..u {
            let mut drop_one = vec![true; u];
            drop_one[i] = false;
            singles.push((vec![true; d], drop_one));
            let mut keep_one = vec![false; u];
            keep_one[i] = true;
            singles.push((vec![false; d], keep_one));
        }
        for (gi, g) in groups.iter().enumerate() {
            let lens: Vec<usize> = groups.iter().enumerate().map(|(j, h)| if j == gi { h.len() - 1 } else { h.len() }).collect();
            if !g.is_empty() {
                singles.push((ordered_mask(&lens), vec![true; u]));
            }
        }
        let room = budget.saturating_sub(2) / 2;
        let stride = (singles.len() / room.max(1)).max(1);
        choices.extend(singles.into_iter().step_by(stride).take(room));
        while choices.len() < budget {
            let dm = match order {
                DirOrder::Ordered => {
                    let lens: Vec<usize> = groups.iter().map(|g| rng.below(g.len() as u64 + 1) as usize).collect();
                    ordered_mask(&lens)
                }
                DirOrder::Weak => (0..d).map(|_| rng.chance(50)).collect(),
            };
            choices.push((dm, (0..u).map(|_| rng.chance(50)).collect()));
        }
    }

    let mut out = Vec::with_capacity(choices.len());
    for (dm, pm) in choices {
        let mut dir = ddir.clone();
        for (op, keep) in pdir.iter().zip(&dm) {
            if *keep {
                apply_dir(&mut dir, op);
            }
        }
        let mut writes: Vec<&W> = durable.iter().collect();
        writes.extend(pieces.iter().zip(&pm).filter(|(_, k)| **k).map(|(w, _)| w));
        writes.sort_by_key(|w| w.seq);
        let mut content: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        for w in writes {
            let f = content.entry(w.ino).or_default();
            let end = w.off as usize + w.data.len();
            if f.len() < end {
                f.resize(end, 0);
            }
            f[w.off as usize..end].copy_from_slice(&w.data);
        }
        let files: BTreeMap<String, Vec<u8>> =
            dir.iter().map(|(n, i)| (n.clone(), content.get(i).cloned().unwrap_or_default())).collect();
        let choice = format!(
            "dir {}/{} kept, pieces {}/{} kept",
            dm.iter().filter(|k| **k).count(),
            d,
            pm.iter().filter(|k| **k).count(),
            u
        );
        out.push(Crash { disk: ModelDisk::from_parts(files, 7), mark: mark.clone(), choice, exhaustive });
    }
    out
}
