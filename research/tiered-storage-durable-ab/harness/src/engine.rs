use crate::check::{Mark, State};
use crate::crc::crc32c;
use crate::disk::Disk;
use crate::rng::Rng;
use crate::store::{Locator, Mode, ReadErr, Store};
use crate::Mutants;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AofMode {
    Always,
    /// Synced every n writes; stands in for `everysec`.
    Everysec(u32),
    Off,
}

/// What the engine does with extents a failed root sync covered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Policy {
    /// Promote within the memory headroom and leave the rest cold (the rule proposed on #1225).
    HoldCold,
    /// Read each one back and append a fresh copy to a new segment.
    Reappend,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LOp {
    Set(u32, Vec<u8>),
    Del(u32),
}

#[derive(Clone, Debug)]
pub enum Val {
    Hot(Vec<u8>),
    Cold(u64),
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub checkpoints_ok: u32,
    pub checkpoints_failed: u32,
    pub demotions: u32,
    pub demote_failed: u32,
    pub refused_writes: u32,
    pub live_read_errors: u32,
    /// Corrupt reads of extents a failed, lost sync covered: an error, never other bytes.
    pub live_expected_errors: u32,
    /// Corrupt reads nothing explains: a violation.
    pub live_corrupt: u32,
}

const AOF: &str = "aof";
const AOF_NEW: &str = "aof.new";
const AOF_PREV: &str = "aof.prev";
const CKPT: &str = "ckpt";
const CKPT_TMP: &str = "ckpt.tmp";
const AOF_HDR: u64 = 16;

fn aof_header(gen: u64) -> Vec<u8> {
    let mut h = b"KAOF".to_vec();
    h.extend_from_slice(&gen.to_le_bytes());
    let crc = crc32c(&h);
    h.extend_from_slice(&crc.to_le_bytes());
    h
}

fn aof_gen(b: &[u8]) -> Option<u64> {
    if b.len() < AOF_HDR as usize || &b[0..4] != b"KAOF" || u32::from_le_bytes(b[12..16].try_into().unwrap()) != crc32c(&b[..12]) {
        return None;
    }
    Some(u64::from_le_bytes(b[4..12].try_into().unwrap()))
}

fn encode_op(op: &LOp) -> Vec<u8> {
    let mut p = Vec::new();
    match op {
        LOp::Set(k, v) => {
            p.push(1);
            p.extend_from_slice(&k.to_le_bytes());
            p.extend_from_slice(&(v.len() as u32).to_le_bytes());
            p.extend_from_slice(v);
        }
        LOp::Del(k) => {
            p.push(2);
            p.extend_from_slice(&k.to_le_bytes());
        }
    }
    let mut r = (p.len() as u32).to_le_bytes().to_vec();
    r.extend_from_slice(&crc32c(&p).to_le_bytes());
    r.extend_from_slice(&p);
    r
}

/// Whole records up to the first one that is cut short or damaged.
pub fn parse_ops(b: &[u8]) -> Vec<LOp> {
    let mut ops = Vec::new();
    let mut i = 0;
    while i + 8 <= b.len() {
        let n = u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let crc = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap());
        if n < 5 || i + 8 + n > b.len() || crc32c(&b[i + 8..i + 8 + n]) != crc {
            break;
        }
        let p = &b[i + 8..i + 8 + n];
        let k = u32::from_le_bytes(p[1..5].try_into().unwrap());
        match p[0] {
            1 if n >= 9 => ops.push(LOp::Set(k, p[9..].to_vec())),
            2 => ops.push(LOp::Del(k)),
            _ => break,
        }
        i += 8 + n;
    }
    ops
}

struct Ckpt {
    gen: u64,
    hw: u64,
    segs: Vec<(u64, u64)>,
    hot: Vec<(u32, Vec<u8>)>,
    cold: Vec<(u32, Locator)>,
}

fn put64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn encode_ckpt(c: &Ckpt) -> Vec<u8> {
    let mut b = b"KCKP".to_vec();
    put64(&mut b, c.gen);
    put64(&mut b, c.hw);
    put64(&mut b, c.segs.len() as u64);
    for (id, nonce) in &c.segs {
        put64(&mut b, *id);
        put64(&mut b, *nonce);
    }
    put64(&mut b, c.hot.len() as u64);
    for (k, v) in &c.hot {
        put64(&mut b, *k as u64);
        put64(&mut b, v.len() as u64);
        b.extend_from_slice(v);
    }
    put64(&mut b, c.cold.len() as u64);
    for (k, l) in &c.cold {
        for v in [*k as u64, l.extent, l.seg, l.nonce, l.off, l.len, l.crc as u64] {
            put64(&mut b, v);
        }
    }
    let crc = crc32c(&b);
    b.extend_from_slice(&crc.to_le_bytes());
    b
}

fn decode_ckpt(b: &[u8]) -> Option<Ckpt> {
    if b.len() < 8 || &b[0..4] != b"KCKP" {
        return None;
    }
    let body = &b[..b.len() - 4];
    if u32::from_le_bytes(b[b.len() - 4..].try_into().unwrap()) != crc32c(body) {
        return None;
    }
    let mut c = Cursor { b: body, i: 4 };
    let gen = c.u64()?;
    let hw = c.u64()?;
    let mut segs = Vec::new();
    for _ in 0..c.u64()? {
        segs.push((c.u64()?, c.u64()?));
    }
    let mut hot = Vec::new();
    for _ in 0..c.u64()? {
        let k = c.u64()? as u32;
        let n = c.u64()? as usize;
        hot.push((k, c.bytes(n)?));
    }
    let mut cold = Vec::new();
    for _ in 0..c.u64()? {
        let k = c.u64()? as u32;
        let l = Locator { extent: c.u64()?, seg: c.u64()?, nonce: c.u64()?, off: c.u64()?, len: c.u64()?, crc: c.u64()? as u32 };
        cold.push((k, l));
    }
    Some(Ckpt { gen, hw, segs, hot, cold })
}

struct Cursor<'a> {
    b: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn bytes(&mut self, n: usize) -> Option<Vec<u8>> {
        let v = self.b.get(self.i..self.i.checked_add(n)?)?.to_vec();
        self.i += n;
        Some(v)
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(8)?.try_into().ok()?))
    }
}

pub struct Engine<D: Disk> {
    pub disk: D,
    pub store: Store,
    pub keys: BTreeMap<u32, Val>,
    pub aof: AofMode,
    pub m: Mutants,
    pub policy: Policy,
    /// How many affected extents the memory headroom lets the engine promote.
    pub promote_budget: usize,
    pub applied: Vec<LOp>,
    pub stats: Stats,
    pub misconf: bool,
    pub stopped: bool,
    aof_len: u64,
    gen: u64,
    issued: usize,
    synced_ops: usize,
    durable_cut: usize,
    pending_cuts: Vec<usize>,
    since_tick: u32,
    root: u64,
    /// Not in KiviDB: a directory sync between the turn-over's two renames (AB_TURNOVER_DIRSYNC=1).
    turnover_dir_sync: bool,
}

impl<D: Disk> Engine<D> {
    pub fn new(mut disk: D, mode: Mode, aof: AofMode, m: Mutants, policy: Policy, seed: u64) -> Self {
        if aof != AofMode::Off {
            disk.create(AOF_NEW).unwrap();
            disk.write_at(AOF_NEW, 0, &aof_header(0)).unwrap();
            disk.sync_data(AOF_NEW).unwrap();
            disk.rename(AOF_NEW, AOF).unwrap();
            disk.sync_dir("").unwrap();
        }
        let mut e = Engine {
            disk,
            store: Store::new(mode, m, seed),
            keys: BTreeMap::new(),
            aof,
            m,
            policy,
            promote_budget: usize::MAX,
            applied: Vec::new(),
            stats: Stats::default(),
            misconf: false,
            stopped: false,
            aof_len: AOF_HDR,
            gen: 0,
            issued: 0,
            synced_ops: 0,
            durable_cut: 0,
            pending_cuts: Vec::new(),
            since_tick: 0,
            root: 0,
            turnover_dir_sync: std::env::var("AB_TURNOVER_DIRSYNC").is_ok_and(|v| v == "1"),
        };
        e.mark();
        e
    }

    fn mark(&mut self) {
        let m = match self.aof {
            AofMode::Off => {
                let mut cuts = vec![self.durable_cut];
                cuts.extend(&self.pending_cuts);
                Mark { lo: 0, hi: 0, only: Some(cuts) }
            }
            _ => Mark { lo: self.synced_ops.max(self.durable_cut), hi: self.issued.max(self.applied.len()), only: None },
        };
        self.disk.mark(&m);
    }

    pub fn write(&mut self, op: LOp) -> bool {
        if self.misconf || self.stopped {
            self.stats.refused_writes += 1;
            return false;
        }
        if self.aof != AofMode::Off {
            self.issued = self.applied.len() + 1;
            self.mark();
            let rec = encode_op(&op);
            if self.disk.write_at(AOF, self.aof_len, &rec).ok() != Some(rec.len()) {
                self.stopped = true;
                return false;
            }
            self.aof_len += rec.len() as u64;
            if self.aof == AofMode::Always {
                if self.disk.sync_data(AOF).is_err() {
                    // KiviDB stops the server here (PERSISTENCE.md, appendfsync always).
                    self.stopped = true;
                } else {
                    self.synced_ops = self.issued;
                }
            }
        }
        apply(&mut self.keys, &mut self.store, &op);
        self.applied.push(op);
        if let AofMode::Everysec(n) = self.aof {
            self.since_tick += 1;
            if self.since_tick >= n {
                self.tick();
            }
        }
        self.mark();
        true
    }

    pub fn tick(&mut self) {
        if !matches!(self.aof, AofMode::Everysec(_)) {
            return;
        }
        self.since_tick = 0;
        match self.disk.sync_data(AOF) {
            Ok(()) => self.synced_ops = self.applied.len(),
            // As `note_sync_error`: writes are refused until a checkpoint saves the dataset.
            Err(_) => self.misconf = true,
        }
        self.mark();
    }

    pub fn demote(&mut self, k: u32) {
        let Some(Val::Hot(v)) = self.keys.get(&k) else { return };
        let v = v.clone();
        match self.store.append(&mut self.disk, &v) {
            Ok(id) => {
                self.keys.insert(k, Val::Cold(id));
                self.stats.demotions += 1;
            }
            Err(_) => self.stats.demote_failed += 1,
        }
    }

    /// Group demotion: one batch, one completion for all of it.
    pub fn demote_batch(&mut self, keys: &[u32]) {
        let picked: Vec<(u32, Vec<u8>)> = keys
            .iter()
            .filter_map(|k| match self.keys.get(k) {
                Some(Val::Hot(v)) => Some((*k, v.clone())),
                _ => None,
            })
            .collect();
        if picked.is_empty() {
            return;
        }
        let values: Vec<Vec<u8>> = picked.iter().map(|(_, v)| v.clone()).collect();
        match self.store.append_batch(&mut self.disk, &values) {
            Ok(ids) => {
                for ((k, _), id) in picked.iter().zip(ids) {
                    self.keys.insert(*k, Val::Cold(id));
                    self.stats.demotions += 1;
                }
            }
            Err(_) => self.stats.demote_failed += picked.len() as u32,
        }
    }

    pub fn promote(&mut self, k: u32) {
        let Some(Val::Cold(id)) = self.keys.get(&k) else { return };
        let id = *id;
        match self.store.read(&mut self.disk, id) {
            Ok(v) => {
                self.keys.insert(k, Val::Hot(v));
                self.store.release(id);
            }
            Err(ReadErr::Corrupt) if self.store.affected().contains(&id) => self.stats.live_expected_errors += 1,
            Err(ReadErr::Corrupt) => self.stats.live_corrupt += 1,
            Err(_) => self.stats.live_read_errors += 1,
        }
    }

    pub fn compact(&mut self) {
        self.store.compact_one(&mut self.disk);
    }

    /// The checkpoint sequence of `checkpoint_inner` at 213de5f5, with the root finished before
    /// the snapshot is installed.
    pub fn checkpoint(&mut self) -> Result<(), &'static str> {
        let r = self.checkpoint_inner();
        match r {
            Ok(()) => self.stats.checkpoints_ok += 1,
            Err(_) => self.stats.checkpoints_failed += 1,
        }
        self.mark();
        r
    }

    fn checkpoint_inner(&mut self) -> Result<(), &'static str> {
        self.gen += 1;
        let gen = self.gen;
        let aof_on = self.aof != AofMode::Off;
        if aof_on {
            if self.disk.exists(AOF_NEW) {
                let _ = self.disk.unlink(AOF_NEW);
            }
            self.disk.create(AOF_NEW).map_err(|_| "new log")?;
            self.disk.write_at(AOF_NEW, 0, &aof_header(gen)).map_err(|_| "new log")?;
            self.disk.sync_data(AOF_NEW).map_err(|_| "new log")?;
        }

        let cut = self.applied.len();
        let mut hot = Vec::new();
        let mut cold = Vec::new();
        let mut segs = BTreeSet::new();
        let mut held = Vec::new();
        for (k, v) in &self.keys {
            match v {
                Val::Hot(b) => hot.push((*k, b.clone())),
                Val::Cold(id) => {
                    let l = self.store.capture(*id);
                    segs.insert(l.seg);
                    cold.push((*k, l));
                    held.push(*id);
                }
            }
        }
        for id in &held {
            self.store.retain(*id);
        }
        self.store.protect(gen, segs.clone());

        let result = self.publish(gen, cut, hot, &cold, segs, aof_on);
        for id in held {
            self.store.release(id);
        }
        if result.is_err() {
            self.store.unprotect(gen);
        }
        result
    }

    fn turn_over(&mut self) -> Result<(), &'static str> {
        if self.aof != AofMode::Always {
            self.disk.sync_data(AOF).map_err(|_| "old log sync")?;
            self.synced_ops = self.applied.len();
        }
        if self.disk.exists(AOF_PREV) {
            let records = self.disk.read_at(AOF, AOF_HDR, (self.aof_len - AOF_HDR) as usize).map_err(|_| "turn-over")?;
            let end = self.disk.len(AOF_PREV).map_err(|_| "turn-over")?;
            self.disk.write_at(AOF_PREV, end, &records).map_err(|_| "turn-over")?;
            self.disk.sync_data(AOF_PREV).map_err(|_| "turn-over")?;
            self.disk.rename(AOF_NEW, AOF).map_err(|_| "turn-over")?;
        } else {
            self.disk.rename(AOF, AOF_PREV).map_err(|_| "turn-over")?;
            if self.turnover_dir_sync {
                self.disk.sync_dir("").map_err(|_| "turn-over")?;
            }
            self.disk.rename(AOF_NEW, AOF).map_err(|_| "turn-over")?;
        }
        self.disk.sync_dir("").map_err(|_| "turn-over")?;
        self.aof_len = AOF_HDR;
        Ok(())
    }

    fn publish(
        &mut self,
        gen: u64,
        cut: usize,
        hot: Vec<(u32, Vec<u8>)>,
        cold: &[(u32, Locator)],
        segs: BTreeSet<u64>,
        aof_on: bool,
    ) -> Result<(), &'static str> {
        if aof_on {
            self.turn_over()?;
        }
        let locs: Vec<Locator> = cold.iter().map(|(_, l)| *l).collect();
        if self.store.finish(&mut self.disk, &locs).is_err() {
            if self.m.root_failure_drops_prev && self.disk.exists(AOF_PREV) {
                let _ = self.disk.unlink(AOF_PREV);
                let _ = self.disk.sync_dir("");
            }
            return Err("root");
        }
        let named: Vec<(u64, u64)> = segs.iter().map(|id| (*id, self.store.segs[id].nonce)).collect();
        let image = encode_ckpt(&Ckpt { gen, hw: self.store.next_seg, segs: named, hot, cold: cold.to_vec() });
        if self.disk.exists(CKPT_TMP) {
            let _ = self.disk.unlink(CKPT_TMP);
        }
        self.disk.create(CKPT_TMP).map_err(|_| "snapshot")?;
        if self.disk.write_at(CKPT_TMP, 0, &image).ok() != Some(image.len()) || self.disk.sync_data(CKPT_TMP).is_err() {
            let _ = self.disk.unlink(CKPT_TMP);
            return Err("snapshot");
        }
        self.disk.rename(CKPT_TMP, CKPT).map_err(|_| "install")?;
        self.pending_cuts.push(cut);
        self.mark();
        if self.m.retire_before_install_sync {
            self.store.keep_only_root(gen);
            self.store.reclaim(&mut self.disk);
        }
        self.disk.sync_dir("").map_err(|_| "install")?;
        self.durable_cut = cut;
        self.pending_cuts.clear();
        self.mark();
        if aof_on && self.disk.exists(AOF_PREV) {
            let _ = self.disk.unlink(AOF_PREV);
        }
        self.misconf = false;
        self.store.keep_only_root(gen);
        self.root = gen;
        self.store.reclaim(&mut self.disk);
        Ok(())
    }

    /// The degraded-state step after a failed root (A+B only).
    pub fn bring_home(&mut self) {
        if !self.store.degraded {
            return;
        }
        let affected = self.store.affected();
        let keys: Vec<(u32, u64)> = self
            .keys
            .iter()
            .filter_map(|(k, v)| match v {
                Val::Cold(id) if affected.contains(id) => Some((*k, *id)),
                _ => None,
            })
            .collect();
        for (k, id) in keys {
            let value = match self.store.read(&mut self.disk, id) {
                Ok(v) => v,
                Err(_) => {
                    self.stats.live_read_errors += 1;
                    continue;
                }
            };
            match self.policy {
                Policy::HoldCold => {
                    if self.promote_budget == 0 {
                        continue;
                    }
                    self.promote_budget -= 1;
                    self.keys.insert(k, Val::Hot(value));
                    self.store.release(id);
                }
                Policy::Reappend => {
                    if let Ok(nid) = self.store.append_forced(&mut self.disk, &value) {
                        self.keys.insert(k, Val::Cold(nid));
                        self.store.release(id);
                    }
                }
            }
        }
    }

    pub fn hot_keys(&self) -> usize {
        self.keys.values().filter(|v| matches!(v, Val::Hot(_))).count()
    }

    /// Keys whose cold value can't be read back right now.
    pub fn unreadable_keys(&mut self) -> usize {
        let ids: Vec<u64> = self.keys.values().filter_map(|v| if let Val::Cold(id) = v { Some(*id) } else { None }).collect();
        ids.into_iter().filter(|id| self.store.read(&mut self.disk, *id).is_err()).count()
    }
}

fn apply(keys: &mut BTreeMap<u32, Val>, store: &mut Store, op: &LOp) {
    let old = match op {
        LOp::Set(k, v) => keys.insert(*k, Val::Hot(v.clone())),
        LOp::Del(k) => keys.remove(k),
    };
    if let Some(Val::Cold(id)) = old {
        store.release(id);
    }
}

#[derive(Debug)]
pub enum RecoverErr {
    MissingSegment(String),
    Unreadable(String),
    Other(String),
}

/// Startup: base checkpoint, then `.prev` if the checkpoint that left it didn't finish, then the log.
/// Segment files the base doesn't name are reclaimed only after everything has loaded (B4).
pub fn recover(disk: &mut dyn Disk, mode: Mode, m: Mutants) -> Result<State, RecoverErr> {
    let other = |e: &str| RecoverErr::Other(e.to_string());
    if disk.exists(CKPT_TMP) {
        disk.unlink(CKPT_TMP).map_err(|_| other("unlink ckpt.tmp"))?;
    }
    if disk.exists(AOF_NEW) {
        let whole = disk.read_all(AOF_NEW).ok().and_then(|b| aof_gen(&b)).is_some();
        if disk.exists(AOF) || !whole {
            disk.unlink(AOF_NEW).map_err(|_| other("unlink aof.new"))?;
        } else {
            disk.rename(AOF_NEW, AOF).map_err(|_| other("rename aof.new"))?;
        }
    }
    let base = if disk.exists(CKPT) {
        let b = disk.read_all(CKPT).map_err(|_| other("read ckpt"))?;
        decode_ckpt(&b).ok_or_else(|| other("checkpoint file is damaged"))?
    } else {
        Ckpt { gen: 0, hw: 0, segs: Vec::new(), hot: Vec::new(), cold: Vec::new() }
    };
    let locs: Vec<Locator> = base.cold.iter().map(|(_, l)| *l).collect();
    let mut store = Store::open(disk, mode, m, base.gen, &base.segs, &locs, base.hw).map_err(RecoverErr::MissingSegment)?;
    let mut keys: BTreeMap<u32, Val> = BTreeMap::new();
    for (k, v) in &base.hot {
        keys.insert(*k, Val::Hot(v.clone()));
    }
    for (k, l) in &base.cold {
        keys.insert(*k, Val::Cold(l.extent));
    }

    if disk.exists(AOF_PREV) {
        let b = disk.read_all(AOF_PREV).map_err(|_| other("read aof.prev"))?;
        if aof_gen(&b) == Some(base.gen) {
            for op in parse_ops(&b[AOF_HDR as usize..]) {
                apply(&mut keys, &mut store, &op);
            }
        }
    }
    if disk.exists(AOF) {
        let b = disk.read_all(AOF).map_err(|_| other("read aof"))?;
        let g = aof_gen(&b).ok_or_else(|| other("aof header is damaged"))?;
        if g < base.gen {
            return Err(other("aof is older than the checkpoint"));
        }
        for op in parse_ops(&b[AOF_HDR as usize..]) {
            apply(&mut keys, &mut store, &op);
        }
    }

    let mut state = State::new();
    for (k, v) in &keys {
        let bytes = match v {
            Val::Hot(b) => b.clone(),
            Val::Cold(id) => store
                .read(disk, *id)
                .map_err(|e| RecoverErr::Unreadable(format!("key {k}: {e:?}")))?,
        };
        state.insert(*k, bytes);
    }
    store.reclaim_unnamed(disk);
    Ok(state)
}

pub fn value(rng: &mut Rng, step: usize, k: u32) -> Vec<u8> {
    let len = 16 + rng.below(1200) as usize;
    let mut v = Vec::with_capacity(len);
    v.extend_from_slice(&(step as u64).to_le_bytes());
    v.extend_from_slice(&k.to_le_bytes());
    for i in v.len()..len {
        v.push(((i * 31 + step * 7 + k as usize) % 251) as u8);
    }
    v
}

pub const KEYS: u64 = 8;

/// The random workload all correctness runs share.
pub fn run_workload<D: Disk>(e: &mut Engine<D>, rng: &mut Rng, steps: usize) {
    for step in 0..steps {
        if e.stopped {
            break;
        }
        let k = rng.below(KEYS) as u32;
        match rng.below(100) {
            0..=37 => {
                let v = value(rng, step, k);
                e.write(LOp::Set(k, v));
            }
            38..=44 => {
                e.write(LOp::Del(k));
            }
            45..=58 => e.demote(k),
            59..=66 => {
                let mut ks: Vec<u32> = (0..1 + rng.below(4)).map(|_| rng.below(KEYS) as u32).collect();
                ks.sort();
                ks.dedup();
                e.demote_batch(&ks);
            }
            67..=73 => e.promote(k),
            74..=85 => e.compact(),
            _ => {
                let _ = e.checkpoint();
                e.bring_home();
            }
        }
    }
}
