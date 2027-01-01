use crate::crc::crc32c;
use crate::disk::Disk;
use crate::rng::Rng;
use crate::Mutants;
use std::collections::{BTreeMap, BTreeSet};

pub const ALIGN: u64 = 512;
pub const SEG_SIZE: u64 = 8192;
const SEG_MAGIC: &[u8; 4] = b"KSEG";
const REC_MAGIC: &[u8; 4] = b"KVR1";
const REC_HDR: usize = 16;

/// The two append contracts under comparison. Format, workload and recovery are shared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// B only: an append completes after its data and, for a new segment, its directory entry are synced.
    BOnly,
    /// A+B: an append completes once written; `finish` makes durable what a root names.
    AB,
}

#[derive(Clone, Debug)]
pub struct Seg {
    pub nonce: u64,
    pub len: u64,
    pub synced_upto: u64,
    pub dir_synced: bool,
    pub failed: bool,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub seg: u64,
    pub off: u64,
    pub len: u64,
    pub crc: u32,
    pub refs: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Locator {
    pub extent: u64,
    pub seg: u64,
    pub nonce: u64,
    pub off: u64,
    pub len: u64,
    pub crc: u32,
}

#[derive(Debug, PartialEq)]
pub enum AppendErr {
    Io,
    Degraded,
}

#[derive(Debug, PartialEq)]
pub enum ReadErr {
    Missing,
    Io,
    Corrupt,
}

#[derive(Default, Debug, Clone)]
pub struct StoreStats {
    pub write_failures: u32,
    pub append_sync_failures: u32,
    pub root_sync_failures: u32,
    pub segments_created: u32,
    pub segments_unlinked: u32,
    pub relocations: u32,
}

pub fn seg_name(id: u64) -> String {
    format!("store/seg-{id:08}")
}

fn round_up(n: u64) -> u64 {
    n.div_ceil(ALIGN) * ALIGN
}

pub fn record_crc(extent: u64, value: &[u8]) -> u32 {
    encode_record(extent, value).2
}

pub fn encode_record(extent: u64, value: &[u8]) -> (Vec<u8>, u64, u32) {
    let mut b = Vec::with_capacity(REC_HDR + value.len() + 4);
    b.extend_from_slice(REC_MAGIC);
    b.extend_from_slice(&extent.to_le_bytes());
    b.extend_from_slice(&(value.len() as u32).to_le_bytes());
    b.extend_from_slice(value);
    let crc = crc32c(&b);
    b.extend_from_slice(&crc.to_le_bytes());
    let len = b.len() as u64;
    b.resize(round_up(len) as usize, 0);
    (b, len, crc)
}

fn decode_record(b: &[u8], extent: u64, crc: u32) -> Option<Vec<u8>> {
    if b.len() < REC_HDR + 4 || &b[0..4] != REC_MAGIC {
        return None;
    }
    let id = u64::from_le_bytes(b[4..12].try_into().unwrap());
    let vlen = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    if id != extent || b.len() != REC_HDR + vlen + 4 {
        return None;
    }
    let stored = u32::from_le_bytes(b[REC_HDR + vlen..].try_into().unwrap());
    if stored != crc32c(&b[..REC_HDR + vlen]) || stored != crc {
        return None;
    }
    Some(b[REC_HDR..REC_HDR + vlen].to_vec())
}

fn seg_header(id: u64, nonce: u64) -> Vec<u8> {
    let mut h = vec![0u8; ALIGN as usize];
    h[0..4].copy_from_slice(SEG_MAGIC);
    h[4..12].copy_from_slice(&id.to_le_bytes());
    h[12..20].copy_from_slice(&nonce.to_le_bytes());
    let crc = crc32c(&h[..20]);
    h[20..24].copy_from_slice(&crc.to_le_bytes());
    h
}

fn parse_seg_header(h: &[u8]) -> Option<(u64, u64)> {
    if h.len() < 24 || &h[0..4] != SEG_MAGIC || u32::from_le_bytes(h[20..24].try_into().unwrap()) != crc32c(&h[..20]) {
        return None;
    }
    Some((u64::from_le_bytes(h[4..12].try_into().unwrap()), u64::from_le_bytes(h[12..20].try_into().unwrap())))
}

pub struct Store {
    pub mode: Mode,
    pub m: Mutants,
    pub segs: BTreeMap<u64, Seg>,
    pub slots: BTreeMap<u64, Slot>,
    next_extent: u64,
    pub next_seg: u64,
    active: Option<u64>,
    roots: BTreeMap<u64, BTreeSet<u64>>,
    pub degraded: bool,
    rng: Rng,
    pub stats: StoreStats,
}

impl Store {
    pub fn new(mode: Mode, m: Mutants, seed: u64) -> Self {
        Store {
            mode,
            m,
            segs: BTreeMap::new(),
            slots: BTreeMap::new(),
            next_extent: 1,
            next_seg: 1,
            active: None,
            roots: BTreeMap::new(),
            degraded: false,
            rng: Rng::new(seed ^ 0x5E6),
            stats: StoreStats::default(),
        }
    }

    fn durable_appends(&self) -> bool {
        self.mode == Mode::BOnly && !self.m.skip_append_sync
    }

    fn seal_failed(&mut self, id: u64) {
        if let Some(s) = self.segs.get_mut(&id) {
            s.failed = true;
        }
        if self.active == Some(id) {
            self.active = None;
        }
    }

    fn new_segment(&mut self, disk: &mut dyn Disk) -> Result<u64, AppendErr> {
        let id = self.next_seg;
        self.next_seg += 1;
        let nonce = self.rng.next();
        let name = seg_name(id);
        disk.create(&name).map_err(|_| AppendErr::Io)?;
        self.stats.segments_created += 1;
        let written = disk.write_at(&name, 0, &seg_header(id, nonce));
        self.segs.insert(id, Seg { nonce, len: ALIGN, synced_upto: 0, dir_synced: false, failed: false });
        if written.ok() != Some(ALIGN as usize) {
            self.stats.write_failures += 1;
            self.seal_failed(id);
            return Err(AppendErr::Io);
        }
        if self.durable_appends() {
            if disk.sync_data(&name).is_err() || disk.sync_dir("store").is_err() {
                self.stats.append_sync_failures += 1;
                self.seal_failed(id);
                return Err(AppendErr::Io);
            }
            self.mark_all_dir_synced();
            self.segs.get_mut(&id).unwrap().synced_upto = ALIGN;
        }
        self.active = Some(id);
        Ok(id)
    }

    fn mark_all_dir_synced(&mut self) {
        for s in self.segs.values_mut() {
            s.dir_synced = true;
        }
    }

    pub fn append(&mut self, disk: &mut dyn Disk, value: &[u8]) -> Result<u64, AppendErr> {
        if self.degraded {
            return Err(AppendErr::Degraded);
        }
        let extent = self.next_extent;
        self.next_extent += 1;
        let slot = self.write_record(disk, extent, value)?;
        self.slots.insert(extent, slot);
        Ok(extent)
    }

    /// Re-append policy for the degraded state: a fresh copy under a new extent ID.
    pub fn append_forced(&mut self, disk: &mut dyn Disk, value: &[u8]) -> Result<u64, AppendErr> {
        let extent = self.next_extent;
        self.next_extent += 1;
        let slot = self.write_record(disk, extent, value)?;
        self.slots.insert(extent, slot);
        Ok(extent)
    }

    fn write_record(&mut self, disk: &mut dyn Disk, extent: u64, value: &[u8]) -> Result<Slot, AppendErr> {
        Ok(self.write_records(disk, &[(extent, value)])?.remove(0))
    }

    /// One aligned write for the whole batch, then (B only) one sync. Any failure fails every
    /// record of the batch.
    fn write_records(&mut self, disk: &mut dyn Disk, recs: &[(u64, &[u8])]) -> Result<Vec<Slot>, AppendErr> {
        let mut buf = Vec::new();
        let mut layout = Vec::with_capacity(recs.len());
        for &(extent, value) in recs {
            let (b, len, crc) = encode_record(extent, value);
            layout.push((buf.len() as u64, len, crc));
            buf.extend_from_slice(&b);
        }
        let padded = buf.len() as u64;
        assert!(padded + ALIGN <= SEG_SIZE, "batch too large for a segment");
        let seg = match self.active {
            Some(s) if self.segs[&s].len + padded <= SEG_SIZE => s,
            _ => self.new_segment(disk)?,
        };
        let name = seg_name(seg);
        let off = self.segs[&seg].len;
        let written = disk.write_at(&name, off, &buf);
        // A failed or short write leaves its range unused for good.
        self.segs.get_mut(&seg).unwrap().len = off + padded;
        match written {
            Ok(n) if n == buf.len() => {}
            Ok(_) if self.m.short_write_installs => {}
            _ => {
                self.stats.write_failures += 1;
                return Err(AppendErr::Io);
            }
        }
        if self.durable_appends() {
            if disk.sync_data(&name).is_err() {
                self.stats.append_sync_failures += 1;
                self.seal_failed(seg);
                return Err(AppendErr::Io);
            }
            self.segs.get_mut(&seg).unwrap().synced_upto = off + padded;
        }
        Ok(layout.into_iter().map(|(rel, len, crc)| Slot { seg, off: off + rel, len, crc, refs: 1 }).collect())
    }

    pub fn append_batch(&mut self, disk: &mut dyn Disk, values: &[Vec<u8>]) -> Result<Vec<u64>, AppendErr> {
        if self.degraded {
            return Err(AppendErr::Degraded);
        }
        let ids: Vec<u64> = values.iter().map(|_| {
            self.next_extent += 1;
            self.next_extent - 1
        }).collect();
        let recs: Vec<(u64, &[u8])> = ids.iter().copied().zip(values.iter().map(|v| v.as_slice())).collect();
        let slots = self.write_records(disk, &recs)?;
        for (id, slot) in ids.iter().zip(slots) {
            self.slots.insert(*id, slot);
        }
        Ok(ids)
    }

    pub fn read(&self, disk: &mut dyn Disk, extent: u64) -> Result<Vec<u8>, ReadErr> {
        let slot = self.slots.get(&extent).ok_or(ReadErr::Missing)?;
        let buf = disk.read_at(&seg_name(slot.seg), slot.off, slot.len as usize).map_err(|_| ReadErr::Io)?;
        decode_record(&buf, extent, slot.crc).ok_or(ReadErr::Corrupt)
    }

    pub fn retain(&mut self, extent: u64) {
        self.slots.get_mut(&extent).expect("retain of a free extent").refs += 1;
    }

    pub fn release(&mut self, extent: u64) {
        let slot = self.slots.get_mut(&extent).expect("release of a free extent");
        slot.refs -= 1;
        if slot.refs == 0 {
            self.slots.remove(&extent);
        }
    }

    pub fn capture(&self, extent: u64) -> Locator {
        let s = &self.slots[&extent];
        Locator { extent, seg: s.seg, nonce: self.segs[&s.seg].nonce, off: s.off, len: s.len, crc: s.crc }
    }

    /// A root's segments are protected from the moment its locators are captured.
    pub fn protect(&mut self, root: u64, segs: BTreeSet<u64>) {
        self.roots.insert(root, segs);
    }

    pub fn unprotect(&mut self, root: u64) {
        self.roots.remove(&root);
    }

    pub fn keep_only_root(&mut self, root: u64) {
        self.roots.retain(|r, _| *r == root);
    }

    /// Extents a failed sync may not have made durable.
    pub fn affected(&self) -> BTreeSet<u64> {
        self.slots
            .iter()
            .filter(|(_, s)| {
                let seg = &self.segs[&s.seg];
                seg.failed && s.off + round_up(s.len) > seg.synced_upto
            })
            .map(|(e, _)| *e)
            .collect()
    }

    /// Makes durable what `locs` name. Extents below a segment's last good sync need nothing,
    /// even in a failed segment.
    pub fn finish(&mut self, disk: &mut dyn Disk, locs: &[Locator]) -> Result<(), ()> {
        if self.mode == Mode::BOnly {
            return Ok(());
        }
        let mut need: BTreeMap<u64, u64> = BTreeMap::new();
        for l in locs {
            let end = l.off + round_up(l.len);
            let e = need.entry(l.seg).or_insert(0);
            *e = (*e).max(end);
        }
        for (&id, &end) in &need {
            let seg = &self.segs[&id];
            if end <= seg.synced_upto {
                continue;
            }
            if seg.failed {
                if self.m.ignore_failed_segment || (self.m.extent_rule_too_permissive && end <= seg.synced_upto + 4 * ALIGN) {
                    continue;
                }
                return Err(());
            }
            if self.m.skip_root_data_sync {
                continue;
            }
            let upto = seg.len;
            let name = seg_name(id);
            if disk.sync_data(&name).is_err() {
                if self.m.retry_sync_as_proof && disk.sync_data(&name).is_ok() {
                    self.segs.get_mut(&id).unwrap().synced_upto = upto;
                    continue;
                }
                self.stats.root_sync_failures += 1;
                self.seal_failed(id);
                self.degraded = true;
                return Err(());
            }
            self.segs.get_mut(&id).unwrap().synced_upto = upto;
        }
        let new_files = need.keys().any(|id| !self.segs[id].dir_synced);
        if new_files && !self.m.skip_root_dir_sync {
            if disk.sync_dir("store").is_err() {
                // A new segment whose directory entry may not be durable proves nothing about its data.
                let pending: Vec<u64> = self.segs.iter().filter(|(_, s)| !s.dir_synced).map(|(id, _)| *id).collect();
                for id in pending {
                    self.seal_failed(id);
                    self.segs.get_mut(&id).unwrap().synced_upto = 0;
                }
                self.stats.root_sync_failures += 1;
                self.degraded = true;
                return Err(());
            }
            self.mark_all_dir_synced();
        }
        if self.degraded && self.affected().is_empty() {
            self.degraded = false;
        }
        Ok(())
    }

    /// Unlinks segments that no extent uses and no root names. Nothing is retired while degraded.
    pub fn reclaim(&mut self, disk: &mut dyn Disk) {
        if self.degraded {
            return;
        }
        let used: BTreeSet<u64> = self.slots.values().map(|s| s.seg).collect();
        let named: BTreeSet<u64> = self.roots.values().flatten().copied().collect();
        let victims: Vec<u64> = self
            .segs
            .keys()
            .copied()
            .filter(|id| Some(*id) != self.active && !used.contains(id))
            .filter(|id| self.m.reclaim_ignores_roots || !named.contains(id))
            .collect();
        for id in victims {
            if disk.unlink(&seg_name(id)).is_ok() {
                self.stats.segments_unlinked += 1;
            }
            self.segs.remove(&id);
        }
    }

    /// Copies the live records out of one sealed segment, keeping their extent IDs.
    pub fn compact_one(&mut self, disk: &mut dyn Disk) {
        if self.degraded {
            return;
        }
        let mut live: BTreeMap<u64, u32> = BTreeMap::new();
        for s in self.slots.values() {
            *live.entry(s.seg).or_default() += 1;
        }
        let victim = self
            .segs
            .iter()
            .filter(|(id, s)| Some(**id) != self.active && !s.failed && live.contains_key(id))
            .min_by_key(|(id, _)| live[id])
            .map(|(id, _)| *id);
        let Some(victim) = victim else { return };
        let extents: Vec<u64> = self.slots.iter().filter(|(_, s)| s.seg == victim).map(|(e, _)| *e).collect();
        for e in extents {
            let Ok(value) = self.read(disk, e) else { continue };
            let Ok(mut slot) = self.write_record(disk, e, &value) else { continue };
            slot.refs = self.slots[&e].refs;
            self.slots.insert(e, slot);
            self.stats.relocations += 1;
        }
        self.reclaim(disk);
    }

    /// Rebuilds the store from a checkpoint's segments and locators. Reads no payload.
    pub fn open(
        disk: &mut dyn Disk,
        mode: Mode,
        m: Mutants,
        root: u64,
        named: &[(u64, u64)],
        locs: &[Locator],
        hw: u64,
    ) -> Result<Store, String> {
        let mut st = Store::new(mode, m, root ^ hw);
        for &(id, nonce) in named {
            let name = seg_name(id);
            if !disk.exists(&name) {
                return Err(format!("named segment {name} is missing"));
            }
            let h = disk.read_at(&name, 0, ALIGN as usize).map_err(|e| e.to_string())?;
            if parse_seg_header(&h) != Some((id, nonce)) {
                return Err(format!("named segment {name} has a bad or foreign header"));
            }
            let len = disk.len(&name).map_err(|e| e.to_string())?;
            st.segs.insert(id, Seg { nonce, len, synced_upto: len, dir_synced: true, failed: false });
        }
        for l in locs {
            if st.segs.get(&l.seg).map(|s| s.nonce) != Some(l.nonce) {
                return Err(format!("locator for extent {} names segment {} outside its root", l.extent, l.seg));
            }
            match st.slots.get_mut(&l.extent) {
                Some(s) if s.crc == l.crc && s.len == l.len => s.refs += 1,
                Some(_) => return Err(format!("extent {} has two different locators", l.extent)),
                None => {
                    st.slots.insert(l.extent, Slot { seg: l.seg, off: l.off, len: l.len, crc: l.crc, refs: 1 });
                }
            }
            st.next_extent = st.next_extent.max(l.extent + 1);
        }
        let on_disk = disk
            .list("store")
            .iter()
            .filter_map(|n| n.strip_prefix("store/seg-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        st.next_seg = hw.max(on_disk + 1).max(st.next_seg);
        st.roots.insert(root, named.iter().map(|(id, _)| *id).collect());
        Ok(st)
    }

    /// After the engine has loaded its base: segment files the base doesn't name are garbage.
    pub fn reclaim_unnamed(&mut self, disk: &mut dyn Disk) {
        for name in disk.list("store") {
            let Some(id) = name.strip_prefix("store/seg-").and_then(|s| s.parse::<u64>().ok()) else { continue };
            if !self.segs.contains_key(&id) {
                let _ = disk.unlink(&name);
            }
        }
    }
}
