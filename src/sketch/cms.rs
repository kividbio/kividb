//! Count-min sketches (`CMS.*`), laid out as Redis 8 lays them out.
//!
//! A sketch is `depth` rows of `width` counters, of 4 bytes unless
//! `CELL_SIZE` says 1, 2 or 8. An item adds to one
//! counter in each row, the one at `murmur2(item, row) mod width`, and its
//! count is the least of them: never below what was added, and above it by
//! at most what other items that share its counters added.
//!
//! The placement is Redis's: established by checking a model against the
//! counts Redis 8.10.2 gives when items share counters (thousands of
//! queries over sketches 7 to 50 counters wide, every count equal), and
//! against the counters its `DUMP` holds. MurmurHash2 is Austin Appleby's
//! public-domain algorithm; using the row as the seed came from general
//! knowledge of how RedisBloom works. No Redis or RedisBloom source code was
//! opened or copied. So a sketch counts exactly as Redis's does, collisions
//! included, and one moved from Redis (an RDB file, `RESTORE`) or to it
//! (`DUMP`) answers the same on either side.
//!
//! What Redis 8.12 does at the edges, observed with `redis-cli`:
//!
//! * An addition that would take one of the item's counters past what it
//!   holds (2^32 − 1 for 4 bytes), or below 0, is refused and changes
//!   nothing; the other items of the command are added. So is one that
//!   takes the total count past 2^63 − 1.
//! * `CMS.MERGE` replaces the destination with the weighted sum of the
//!   sources (the destination is one of them only if it is named), and is
//!   refused, changing nothing, if a sum is below 0 or past what a counter
//!   holds.
//!
//! Size limits, which Redis does not have, checked before anything is
//! allocated whether a sketch is made or loaded: at most [`MAX_COUNTERS`]
//! counters, and at most [`MAX_DEPTH`] rows. A command is held to a
//! per-command amount of work ([`ITEM_BUDGET`] and [`MERGE_BUDGET`]),
//! checked before it starts.
//!
//! The counters are shared between copies of a sketch (a snapshot being
//! written, `COPY`, `DUMP`) until one of them is written to, which then
//! copies them: see [`Counters`].

use std::io;
use std::sync::Arc;

use super::murmur::murmur2_32;

/// The most counters a sketch may have (`width × depth`): 2^27, 512 MiB;
/// half of them when they are of 8 bytes.
pub const MAX_COUNTERS: u64 = 1 << 27;
/// The most rows a sketch may have: what one item costs is one hash and
/// one counter for each.
pub const MAX_DEPTH: u64 = 1 << 16;
/// The most counters one `CMS.INCRBY` or `CMS.QUERY` may visit (items ×
/// depth). A command over it is refused before it starts: some 35,000
/// items in a sketch of depth 7.
pub const ITEM_BUDGET: u64 = 250_000;
/// The most counters one `CMS.MERGE` may read (sources × counters):
/// 2^23, some 17 ms of work (two sources of 4,194,304 counters, or a
/// thousand of 8,192). A larger merge is refused before it starts.
pub const MERGE_BUDGET: u64 = 1 << 23;

/// Why a sketch could not be made, grown or merged into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmsError {
    /// Over [`MAX_COUNTERS`] or [`MAX_DEPTH`].
    TooLarge,
    /// The system would not allocate it.
    NoMemory,
}

/// A sketch's counters, each of `cell` bytes (`CELL_SIZE`: 1, 2, 4 or 8),
/// little-endian and end to end, as they are saved. Copies of a sketch
/// share them, so that copying one takes no time and no memory; the first
/// write to shared counters copies them then ([`Counters::make_mut`]), with
/// an allocation that may fail rather than abort.
#[derive(Clone, Debug, PartialEq)]
pub struct Counters {
    cell: u8,
    bytes: Arc<Box<[u8]>>,
}

/// The highest count a counter of `cell` bytes holds; one of 8 bytes, what
/// a reply can say.
fn top(cell: u8) -> u64 {
    match cell {
        1 => u64::from(u8::MAX),
        2 => u64::from(u16::MAX),
        4 => u64::from(u32::MAX),
        _ => i64::MAX as u64,
    }
}

fn read_cell(bytes: &[u8], cell: u8, at: usize) -> u64 {
    let from = at * usize::from(cell);
    match cell {
        1 => u64::from(bytes[from]),
        2 => u64::from(u16::from_le_bytes([bytes[from], bytes[from + 1]])),
        4 => {
            let word = bytes[from..from + 4].try_into().expect("four bytes");
            u64::from(u32::from_le_bytes(word))
        }
        _ => u64::from_le_bytes(bytes[from..from + 8].try_into().expect("eight bytes")),
    }
}

fn write_cell(bytes: &mut [u8], cell: u8, at: usize, value: u64) {
    let size = usize::from(cell);
    let from = at * size;
    bytes[from..from + size].copy_from_slice(&value.to_le_bytes()[..size]);
}

impl Counters {
    /// `n` zeroed counters, or why not. The allocation is asked for, not
    /// assumed. The limits are the caller's to check first.
    pub fn zeroed(n: u64, cell: u8) -> Result<Counters, CmsError> {
        if n == 0 || n > MAX_COUNTERS {
            return Err(CmsError::TooLarge);
        }
        let size = n as usize * usize::from(cell);
        let v = super::zeroed::<u8>(size).ok_or(CmsError::NoMemory)?;
        Ok(Counters::from_bytes(v, cell))
    }

    /// Counters as they are saved.
    pub fn from_bytes(v: Vec<u8>, cell: u8) -> Counters {
        Counters {
            cell,
            bytes: Arc::new(v.into_boxed_slice()),
        }
    }

    /// The bytes of one counter.
    pub fn cell(&self) -> u8 {
        self.cell
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.bytes.len() / usize::from(self.cell)
    }

    pub fn get(&self, at: usize) -> u64 {
        read_cell(&self.bytes, self.cell, at)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bytes to write to: this sketch's own, copied first if another
    /// copy shares them.
    fn make_mut(&mut self) -> Result<&mut [u8], CmsError> {
        if Arc::get_mut(&mut self.bytes).is_none() {
            let mut copy: Vec<u8> = Vec::new();
            copy.try_reserve_exact(self.bytes.len())
                .map_err(|_| CmsError::NoMemory)?;
            copy.extend_from_slice(&self.bytes);
            self.bytes = Arc::new(copy.into_boxed_slice());
        }
        Ok(Arc::get_mut(&mut self.bytes).expect("the counters are this copy's alone"))
    }

    /// Whether another copy shares them.
    pub fn is_shared(&self) -> bool {
        Arc::strong_count(&self.bytes) > 1
    }
}

/// A count-min sketch.
#[derive(Clone, Debug, PartialEq)]
pub struct CountMin {
    pub width: u64,
    pub depth: u64,
    /// What was added in all, less what was taken away (`CMS.INFO`'s `count`).
    pub count: u64,
    /// Row by row: row `r`'s counters are `[r · width, (r + 1) · width)`.
    pub counters: Counters,
}

/// The size of a counter unless `CELL_SIZE` gives another, as in Redis.
pub const DEFAULT_CELL: u8 = 4;

/// A `CELL_SIZE`: 1, 2, 4 or 8.
pub fn cell_size(n: u64) -> Option<u8> {
    matches!(n, 1 | 2 | 4 | 8).then_some(n as u8)
}

/// Whether a sketch of `width × depth` counters of `cell` bytes is within
/// the limits: in bytes, [`MAX_COUNTERS`] of the default size.
pub fn fits(width: u64, depth: u64, cell: u8) -> bool {
    let most = MAX_COUNTERS * u64::from(DEFAULT_CELL) / u64::from(cell.max(DEFAULT_CELL));
    width >= 1
        && (1..=MAX_DEPTH).contains(&depth)
        && width.checked_mul(depth).is_some_and(|n| n <= most)
}

/// The width and depth `CMS.INITBYPROB` makes for `error` (the share of
/// the total count an answer may be over by) and `probability` (that it is
/// over by more), as Redis computes them: `ceil(2 / error)` and
/// `ceil(log10(p) / log10(0.5))`, the probability being taken as a 32-bit
/// float first. `None` where Redis says `invalid init arguments`: a width
/// that does not fit 64 bits, or a probability that is 0 as a float.
pub fn dims_for(error: f64, probability: f64) -> Option<(u64, u64)> {
    let width = (2.0 / error).ceil();
    if !(1.0..18_446_744_073_709_551_616.0).contains(&width) {
        return None;
    }
    let p = f64::from(probability as f32);
    if p <= 0.0 {
        return None;
    }
    let depth = (p.log10() / 0.5f64.log10()).ceil();
    if !(depth >= 1.0 && depth.is_finite()) {
        return None;
    }
    Some((width as u64, depth as u64))
}

/// The counter an item takes in `row` of a sketch `width` wide.
#[inline]
fn column(item: &[u8], row: u64, width: u64) -> u64 {
    u64::from(murmur2_32(item, row as u32)) % width
}

/// What `CMS.INCRBY` did to one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// Its count now.
    Count(u64),
    /// A counter, or the total, would have gone past what it holds.
    Overflow,
    /// A counter would have gone below 0.
    Underflow,
}

impl CountMin {
    /// An empty sketch, if it is within the limits and can be had.
    pub fn new(width: u64, depth: u64, cell: u8) -> Result<CountMin, CmsError> {
        if !fits(width, depth, cell) {
            return Err(CmsError::TooLarge);
        }
        Ok(CountMin {
            width,
            depth,
            count: 0,
            counters: Counters::zeroed(width * depth, cell)?,
        })
    }

    /// The bytes a sketch of `width × depth` takes.
    pub fn bytes_for(width: u64, depth: u64, cell: u8) -> u64 {
        width.saturating_mul(depth).saturating_mul(u64::from(cell))
    }

    /// What writing to it may allocate: a copy of its counters, if another
    /// copy shares them.
    pub fn copy_bytes(&self) -> u64 {
        if self.counters.is_shared() {
            self.data_bytes()
        } else {
            0
        }
    }

    /// The item's count: the least of its counters.
    pub fn query(&self, item: &[u8]) -> u64 {
        let mut least = u64::MAX;
        for row in 0..self.depth {
            let at = (row * self.width + column(item, row, self.width)) as usize;
            least = least.min(self.counters.get(at));
        }
        least
    }

    /// Add `value`, which may be negative, to the item's counters, as Redis
    /// 8.12 does: all of them and the total count, or nothing when one
    /// would go below 0 or past what it holds.
    pub fn incr_by(&mut self, item: &[u8], value: i64) -> Result<Added, CmsError> {
        let (width, depth) = (self.width, self.depth);
        let top = i128::from(top(self.counters.cell));
        let sum = |count: u64| i128::from(count) + i128::from(value);
        let total = i128::from(self.count as i64) + i128::from(value);
        let mut least = top;
        for row in 0..depth {
            let at = (row * width + column(item, row, width)) as usize;
            let sum = sum(self.counters.get(at));
            if sum < 0 {
                return Ok(Added::Underflow);
            }
            if sum > top {
                return Ok(Added::Overflow);
            }
            least = least.min(sum);
        }
        // A total a stream of 1.3.x made wrap is any number: only one that
        // leaves the range by this is refused.
        if total > i128::from(i64::MAX) {
            return Ok(Added::Overflow);
        }
        if value != 0 {
            let cell = self.counters.cell;
            let bytes = self.counters.make_mut()?;
            for row in 0..depth {
                let at = (row * width + column(item, row, width)) as usize;
                let sum = sum(read_cell(bytes, cell, at));
                write_cell(bytes, cell, at, sum as u64);
            }
            self.count = self.count.wrapping_add_signed(value);
        }
        Ok(Added::Count(least as u64))
    }

    /// Add `value` as 1.3.x did, for a record of its AOF or its stream: each
    /// counter held at what it holds at most, and the total count taking
    /// `value` whatever happens. This version sends no item that it
    /// refused, so for its own records the two are the same.
    pub fn incr_held(&mut self, item: &[u8], value: i64) -> Result<(), CmsError> {
        let (width, depth) = (self.width, self.depth);
        let cell = self.counters.cell;
        let bytes = self.counters.make_mut()?;
        for row in 0..depth {
            let at = (row * width + column(item, row, width)) as usize;
            let sum = read_cell(bytes, cell, at).saturating_add_signed(value);
            write_cell(bytes, cell, at, sum.min(top(cell)));
        }
        self.count = self.count.wrapping_add_signed(value);
        Ok(())
    }

    /// What its counters take in memory beyond the struct.
    pub fn memory_bytes(&self) -> usize {
        std::mem::size_of::<Box<[u8]>>() + 16 + self.counters.bytes.len()
    }

    pub fn data_bytes(&self) -> u64 {
        self.counters.bytes.len() as u64
    }
}

/// `CMS.MERGE`'s sums: each counter the weighted sum of the sources' (all
/// of `width × depth` counters of `cell` bytes, checked by the caller), and
/// the total count the weighted sum of theirs, each count taken as a signed
/// 64-bit number. `None` if a counter's sum is below 0 or above what it
/// holds, or the count's below 0 or above 2^63 − 1, as Redis refuses them.
/// Each product, and each sum on the way, is to be a signed 64-bit number too,
/// as in Redis; unless the merge was `applied` by another node or came from
/// an AOF: 1.3.x took any whose end was in range.
pub fn merged(
    sources: &[(&CountMin, i64)],
    cell: u8,
    applied: bool,
) -> Result<Option<(Counters, u64)>, CmsError> {
    let fits = |n: &i128| applied || i64::try_from(*n).is_ok();
    let add = |sum: Option<i128>, (n, weight): (i128, i64)| {
        let product = n.checked_mul(i128::from(weight)).filter(fits)?;
        sum?.checked_add(product).filter(fits)
    };
    let count = sources
        .iter()
        .map(|(s, w)| (i128::from(s.count as i64), *w))
        .fold(Some(0), add)
        .filter(|count| (0..=i128::from(i64::MAX)).contains(count));
    let Some(count) = count else {
        return Ok(None);
    };
    let n = sources.first().map_or(0, |(s, _)| s.counters.count());
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(n * usize::from(cell))
        .map_err(|_| CmsError::NoMemory)?;
    for at in 0..n {
        let sum = sources
            .iter()
            .map(|(s, w)| (i128::from(s.counters.get(at)), *w))
            .fold(Some(0), add)
            .filter(|sum| (0..=i128::from(top(cell))).contains(sum));
        let Some(sum) = sum else {
            return Ok(None);
        };
        out.extend_from_slice(&(sum as u64).to_le_bytes()[..usize::from(cell)]);
    }
    Ok(Some((Counters::from_bytes(out, cell), count as u64)))
}

// ── KDB encoding ─────────────────────────────────────────────────────────

/// `width`, `depth` and `count` as u64s, then the counters, all
/// little-endian. With counters of another size than the default, that size
/// first: version 2 of the encoding (`sketch::write_kdb`), which 1.3.x
/// does not read.
pub fn write_kdb(w: &mut impl io::Write, cms: &CountMin) -> io::Result<()> {
    if cms.counters.cell != DEFAULT_CELL {
        w.write_all(&[cms.counters.cell])?;
    }
    w.write_all(&cms.width.to_le_bytes())?;
    w.write_all(&cms.depth.to_le_bytes())?;
    w.write_all(&cms.count.to_le_bytes())?;
    w.write_all(&cms.counters.bytes)
}

pub fn kdb_len(cms: &CountMin) -> u64 {
    24 + u64::from(cms.counters.cell != DEFAULT_CELL) + cms.data_bytes()
}

/// A sketch [`write_kdb`] wrote, whose counters are `sized` when their size
/// comes first. The shape is checked against the limits before any counter
/// is read, and the counters are read as they arrive, so that a corrupt
/// length allocates no more than the stream holds.
pub fn read_kdb(r: &mut impl io::Read, sized: bool) -> io::Result<CountMin> {
    let mut cell = [DEFAULT_CELL];
    if sized {
        r.read_exact(&mut cell)?;
    }
    let Some(cell) = cell_size(u64::from(cell[0])) else {
        return Err(super::invalid("a count-min sketch's counters of no size"));
    };
    let width = super::read_u64(r)?;
    let depth = super::read_u64(r)?;
    let count = super::read_u64(r)?;
    if !fits(width, depth, cell) {
        return Err(super::invalid(
            "a count-min sketch over the size limits is not supported",
        ));
    }
    let bytes = CountMin::bytes_for(width, depth, cell);
    super::room::declared(bytes)?;
    Ok(CountMin {
        width,
        depth,
        count,
        counters: counters_from_reader(r, bytes as usize, cell)?,
    })
}

/// The `len` bytes of counters of `cell` bytes, from `r`.
pub fn counters_from_reader(r: &mut impl io::Read, len: usize, cell: u8) -> io::Result<Counters> {
    Ok(Counters::from_bytes(super::read_vec(r, len)?, cell))
}

/// The same from `bytes` (a whole number of them), into an allocation that
/// is asked for.
pub fn counters_from_bytes(bytes: &[u8], cell: u8) -> io::Result<Counters> {
    let mut v: Vec<u8> = Vec::new();
    v.try_reserve_exact(bytes.len()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::OutOfMemory,
            "no memory for a count-min sketch",
        )
    })?;
    v.extend_from_slice(bytes);
    Ok(Counters::from_bytes(v, cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged4(sources: &[(&CountMin, i64)]) -> Result<Option<(Counters, u64)>, CmsError> {
        merged(sources, 4, false)
    }

    fn rng(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// Never under what was added; with ample width, exact.
    #[test]
    fn never_undercounts() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut cms = CountMin::new(50, 4, 4).unwrap();
        let mut truth = std::collections::HashMap::new();
        for _ in 0..5_000 {
            let item = format!("i{}", rng(&mut seed) % 300);
            let v = rng(&mut seed) % 10;
            cms.incr_by(item.as_bytes(), v as i64).unwrap();
            *truth.entry(item).or_insert(0u64) += v;
        }
        for (item, n) in &truth {
            assert!(cms.query(item.as_bytes()) >= *n, "{item}");
        }
        let mut wide = CountMin::new(100_000, 5, 4).unwrap();
        for (item, n) in &truth {
            wide.incr_by(item.as_bytes(), *n as i64).unwrap();
        }
        for (item, n) in &truth {
            assert_eq!(wide.query(item.as_bytes()), *n, "{item}");
        }
    }

    /// The error bound: with width `ceil(e / ε)`, an answer is over by
    /// more than `ε · total` for well under `δ` of the items.
    #[test]
    fn within_the_error_bound() {
        let (width, depth) = dims_for(0.01, 0.01).unwrap();
        assert_eq!((width, depth), (200, 7));
        let mut cms = CountMin::new(width, depth, 4).unwrap();
        let mut seed = 42u64;
        let mut truth = std::collections::HashMap::new();
        let mut total = 0u64;
        for _ in 0..50_000 {
            // Zipf-ish: small ids far more often.
            let r = rng(&mut seed) % 1_000_000;
            let id = 1_000_000 / (r + 1);
            let item = format!("z{id}");
            cms.incr_by(item.as_bytes(), 1).unwrap();
            *truth.entry(item).or_insert(0u64) += 1;
            total += 1;
        }
        let over = truth
            .iter()
            .filter(|(item, n)| cms.query(item.as_bytes()) > **n + (0.01 * total as f64) as u64)
            .count();
        assert!((over as f64) < 0.01 * truth.len() as f64, "{over}");
    }

    /// An item whose counter another item shares is refused when that one
    /// would go past the top, and nothing of it is added.
    #[test]
    fn a_shared_counter_refuses_at_the_top() {
        let width = 4;
        let col = |item: &[u8], row: u64| column(item, row, width);
        let names: Vec<String> = (0..200).map(|i| format!("i{i}")).collect();
        let (a, b) = names
            .iter()
            .flat_map(|x| names.iter().map(move |y| (x, y)))
            .find(|(x, y)| {
                x != y
                    && col(x.as_bytes(), 0) == col(y.as_bytes(), 0)
                    && col(x.as_bytes(), 1) != col(y.as_bytes(), 1)
            })
            .unwrap();
        let mut cms = CountMin::new(width, 2, 4).unwrap();
        cms.incr_by(b.as_bytes(), 10).unwrap();
        let (a, b) = (a.as_bytes(), b.as_bytes());
        assert_eq!(cms.incr_by(a, 4_294_967_290).unwrap(), Added::Overflow);
        assert_eq!((cms.query(a), cms.query(b), cms.count), (0, 10, 10));
        assert_eq!(
            cms.incr_by(a, 4_294_967_285).unwrap(),
            Added::Count(4_294_967_285)
        );
        // 1.3.x held the counter at the top, and answered by the least.
        cms.incr_held(a, 5).unwrap();
        assert_eq!((cms.query(a), cms.query(b)), (4_294_967_290, 10));
        assert_eq!(cms.count, 4_294_967_300);
    }

    /// Each size of counter holds what it holds, and no less than 0.
    #[test]
    fn the_ends_of_each_cell_size() {
        for (cell, top) in [(1, 255), (2, 65_535), (4, 4_294_967_295), (8, i64::MAX)] {
            let mut cms = CountMin::new(3, 2, cell).unwrap();
            let count = |n: i64| Added::Count(n as u64);
            assert_eq!(cms.incr_by(b"x", top).unwrap(), count(top));
            assert_eq!(cms.incr_by(b"x", 1).unwrap(), Added::Overflow);
            assert_eq!(cms.incr_by(b"x", 0).unwrap(), count(top));
            assert_eq!(cms.incr_by(b"x", -1).unwrap(), count(top - 1));
            assert_eq!(cms.incr_by(b"x", -top).unwrap(), Added::Underflow);
            assert_eq!(cms.count, top as u64 - 1);
            assert_eq!(cms.incr_by(b"x", 1 - top).unwrap(), count(0));
            assert_eq!((cms.query(b"x"), cms.count), (0, 0));
            assert_eq!(cms.data_bytes(), 6 * u64::from(cell));
            let mut out = Vec::new();
            cms.incr_by(b"y", 9).unwrap();
            write_kdb(&mut out, &cms).unwrap();
            assert_eq!(out.len() as u64, kdb_len(&cms));
            assert_eq!(read_kdb(&mut &out[..], cell != DEFAULT_CELL).unwrap(), cms);
        }
    }

    #[test]
    fn merge_sums_and_refuses_out_of_range() {
        let mut x = CountMin::new(1, 1, 4).unwrap();
        let mut y = CountMin::new(1, 1, 4).unwrap();
        x.incr_by(b"i", 5).unwrap();
        y.incr_by(b"i", 3).unwrap();
        let (c, n) = merged4(&[(&x, 2), (&y, -1)]).unwrap().unwrap();
        assert_eq!((c.get(0), n), (7, 7));
        assert!(merged4(&[(&x, -1), (&y, 1)]).unwrap().is_none());
        assert_eq!(merged4(&[(&y, -1), (&x, 1)]).unwrap().unwrap().0.get(0), 2);
        assert_eq!(
            merged4(&[(&x, 858_993_459)]).unwrap().unwrap().0.get(0),
            u64::from(u32::MAX)
        );
        assert!(merged4(&[(&x, 858_993_460)]).unwrap().is_none());
        // A product that would wrap 64 bits to a small number is refused.
        let mut four = CountMin::new(1, 1, 4).unwrap();
        four.incr_by(b"i", 4).unwrap();
        assert!(
            merged4(&[(&four, 4_611_686_018_427_387_905)])
                .unwrap()
                .is_none()
        );
        // Sums past 128 bits: of counters of 8 bytes, and of the counts.
        let mut wide = CountMin::new(1, 1, 8).unwrap();
        wide.incr_by(b"i", i64::MAX).unwrap();
        for n in [4, 5, 6, 8, 9] {
            let sources = vec![(&wide, i64::MAX); n];
            assert!(merged(&sources, 8, false).unwrap().is_none(), "{n}");
            assert!(merged(&sources, 8, true).unwrap().is_none(), "{n}");
        }
        let least = vec![(&wide, i64::MIN); 5];
        assert!(merged(&least, 8, true).unwrap().is_none());
        // A product past 64 bits that another takes away again: a merge 1.3.x
        // did, and is applied.
        let there_and_back = [(&x, i64::MAX), (&x, -i64::MAX), (&x, 1)];
        assert!(merged(&there_and_back, 4, false).unwrap().is_none());
        let (c, n) = merged(&there_and_back, 4, true).unwrap().unwrap();
        assert_eq!((c.get(0), n), (5, 5));
        // The count: a signed 64-bit number, which must stay in range.
        let mut big = CountMin::new(1, 1, 4).unwrap();
        big.incr_held(b"i", i64::MAX).unwrap();
        assert!(merged4(&[(&big, 1)]).unwrap().is_some());
        assert!(merged4(&[(&big, 2)]).unwrap().is_none());
        big.incr_held(b"j", i64::MAX).unwrap();
        assert!(merged4(&[(&big, 1)]).unwrap().is_none());
    }

    /// The dimensions `CMS.INITBYPROB` gives, as Redis 8.10.2 gave them.
    #[test]
    fn dims_as_redis_gives_them() {
        for (e, p, want) in [
            (0.01, 0.01, (200, 7)),
            (0.001, 0.002, (2000, 9)),
            (0.5, 0.5, (4, 1)),
            (0.0000001, 0.0000001, (20_000_000, 24)),
            (0.3, 0.9999, (7, 1)),
            (0.003, 0.05, (667, 5)),
            (0.0007, 0.123, (2858, 4)),
            (0.0625, 0.5, (32, 1)),
            (0.5, 1e-20, (4, 67)),
            (0.5, 1e-45, (4, 149)),
            (4.6e-10, 0.5, (4_347_826_087, 1)),
        ] {
            assert_eq!(dims_for(e, p), Some(want), "{e} {p}");
        }
        assert_eq!(dims_for(0.5, 1e-46), None);
        assert_eq!(dims_for(1e-19, 0.5), None);
        assert!(dims_for(1e-18, 0.5).is_some());
    }

    #[test]
    fn limits_before_allocating() {
        assert_eq!(
            CountMin::new(MAX_COUNTERS + 1, 1, 4),
            Err(CmsError::TooLarge)
        );
        assert_eq!(CountMin::new(1, MAX_DEPTH + 1, 4), Err(CmsError::TooLarge));
        assert_eq!(
            CountMin::new(u64::MAX, u64::MAX, 4),
            Err(CmsError::TooLarge)
        );
        assert_eq!(CountMin::new(0, 1, 4), Err(CmsError::TooLarge));
        assert!(CountMin::new(1, MAX_DEPTH, 4).is_ok());
    }

    #[test]
    fn copies_share_counters_until_written() {
        let mut a = CountMin::new(10, 2, 4).unwrap();
        a.incr_by(b"x", 3).unwrap();
        let b = a.clone();
        assert!(a.counters.is_shared());
        assert_eq!(a.copy_bytes(), 80);
        a.incr_by(b"x", 1).unwrap();
        assert!(!a.counters.is_shared());
        assert_eq!(b.query(b"x"), 3);
        assert_eq!(a.query(b"x"), 4);
    }

    #[test]
    fn kdb_round_trip() {
        let mut a = CountMin::new(33, 3, 4).unwrap();
        for i in 0..100 {
            a.incr_by(format!("{i}").as_bytes(), i).unwrap();
        }
        let mut out = Vec::new();
        write_kdb(&mut out, &a).unwrap();
        assert_eq!(out.len() as u64, kdb_len(&a));
        assert_eq!(read_kdb(&mut &out[..], false).unwrap(), a);
    }

    /// Corrupted encodings are refused or read as some sketch within the
    /// limits; never a panic, and never an allocation the stream does not
    /// back.
    #[test]
    fn corrupt_kdb_is_refused_cleanly() {
        let mut a = CountMin::new(16, 4, 4).unwrap();
        for i in 0..50 {
            a.incr_by(format!("{i}").as_bytes(), i).unwrap();
        }
        let mut good = Vec::new();
        write_kdb(&mut good, &a).unwrap();
        let mut seed = 7u64;
        for _ in 0..4000 {
            let mut bad = good.clone();
            match rng(&mut seed) % 3 {
                0 => {
                    let at = (rng(&mut seed) as usize) % bad.len();
                    bad[at] = rng(&mut seed) as u8;
                }
                1 => bad.truncate((rng(&mut seed) as usize) % bad.len()),
                _ => {
                    // A huge width or depth.
                    let at = (rng(&mut seed) as usize % 2) * 8;
                    bad[at..at + 8].copy_from_slice(&rng(&mut seed).to_le_bytes());
                }
            }
            if let Ok(read) = read_kdb(&mut &bad[..], false) {
                assert!(fits(read.width, read.depth, 4));
                assert_eq!(read.counters.count() as u64, read.width * read.depth);
            }
        }
    }
}
