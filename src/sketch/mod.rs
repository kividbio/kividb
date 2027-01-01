//! Probabilistic data types, compatible with Redis 8's built-in ones
//! (formerly RedisBloom): Bloom filters so far; Cuckoo filters, Count-min
//! sketches, Top-K and t-digests follow (#453).
//!
//! One value variant holds them all (`KiviDBValue::Sketch`), so that code
//! that treats every value alike — snapshots, `COPY`, `MEMORY USAGE`,
//! lazy freeing — has one arm for them, and the type is told apart here.
//!
//! They are stored three ways:
//!
//! * in KiviDB's snapshots, under [`TAG_SKETCH`], as a kind, a version of
//!   that kind's encoding, and the encoding (see each type's `write_kdb`);
//! * in Redis's RDB format for `DUMP` (and so `MIGRATE`), and when read
//!   from Redis: see [`redis_module`];
//! * as `BF.SCANDUMP` chunks, which are Redis's too: see [`bloom`].

pub mod bloom;
pub mod cms;
pub mod cuckoo;
pub mod murmur;
pub mod redis_module;
pub mod room;
pub mod tdigest;
pub mod topk;

use std::io;

/// The snapshot tag of every probabilistic value. Far from the run of the
/// other tags (1 to 15), so that new tags for other types can be numbered
/// on without meeting it.
pub const TAG_SKETCH: u8 = 40;

/// The kinds under [`TAG_SKETCH`], and the version of each one's encoding.
const KIND_BLOOM: u8 = 1;
const BLOOM_VERSION: u8 = 1;
const KIND_CMS: u8 = 2;
const CMS_VERSION: u8 = 1;
/// With counters of another size than 4 bytes. 1.3.x does not read it.
const CMS_VERSION_SIZED: u8 = 2;
const KIND_TOPK: u8 = 3;
const TOPK_VERSION: u8 = 1;
const KIND_CUCKOO: u8 = 4;
const CUCKOO_VERSION: u8 = 1;
const KIND_TDIGEST: u8 = 5;
const TDIGEST_VERSION: u8 = 1;

/// A probabilistic value.
#[derive(Clone, Debug, PartialEq)]
pub enum Sketch {
    Bloom(bloom::BloomChain),
    CountMin(cms::CountMin),
    TopK(topk::TopK),
    Cuckoo(cuckoo::Cuckoo),
    TDigest(tdigest::TDigest),
}

impl Sketch {
    /// What `TYPE` says: Redis's module type name.
    pub fn type_name(&self) -> &'static str {
        match self {
            Sketch::Bloom(_) => redis_module::BLOOM_TYPE,
            Sketch::CountMin(_) => redis_module::CMS_TYPE,
            Sketch::TopK(_) => redis_module::TOPK_TYPE,
            Sketch::Cuckoo(_) => redis_module::CUCKOO_TYPE,
            Sketch::TDigest(_) => redis_module::TDIGEST_TYPE,
        }
    }

    /// What the value takes in memory beyond the `Sketch` itself.
    pub fn memory_bytes(&self) -> usize {
        match self {
            Sketch::Bloom(chain) => chain.memory_bytes(),
            Sketch::CountMin(v) => v.memory_bytes(),
            Sketch::TopK(v) => v.memory_bytes(),
            Sketch::Cuckoo(v) => v.memory_bytes(),
            Sketch::TDigest(v) => v.memory_bytes(),
        }
    }

    /// How much work freeing it is, in `lazyfree`'s terms: one for each
    /// layer and each 64 KiB of its bytes, so that a large filter is freed
    /// in the background (over 64, some 4 MiB) whatever its layers.
    pub fn free_effort(&self) -> u64 {
        match self {
            Sketch::Bloom(chain) => {
                (chain.layers.len() as u64).saturating_add(chain.data_bytes() >> 16)
            }
            Sketch::CountMin(v) => 1 + (v.data_bytes() >> 16),
            Sketch::TopK(v) => 1 + (v.data_bytes() >> 16),
            Sketch::Cuckoo(v) => 1 + (v.data_bytes() >> 16),
            Sketch::TDigest(v) => 1 + (v.memory_bytes() as u64 >> 16),
        }
    }

    /// The bytes [`write_kdb`] writes for it.
    pub fn kdb_len(&self) -> u64 {
        2 + match self {
            Sketch::Bloom(chain) => bloom::kdb_len(chain),
            Sketch::CountMin(v) => cms::kdb_len(v),
            Sketch::TopK(v) => topk::kdb_len(v),
            Sketch::Cuckoo(v) => cuckoo::kdb_len(v),
            Sketch::TDigest(v) => tdigest::kdb_len(v),
        }
    }
}

/// Whether `bytes` more fit under `maxmemory` (always, without one),
/// reckoned as eviction reckons it: what is counted against the limit.
/// Asked before a command from a client that makes or grows a filter runs,
/// and again when it runs ([`room`]); never while loading one, nor for a
/// command from a master or the AOF.
pub fn room_for(bytes: u64) -> bool {
    let limit = crate::RUNTIME_MAXMEMORY.load(std::sync::atomic::Ordering::Relaxed);
    limit == 0 || (crate::memory_use::counted() as u64).saturating_add(bytes) <= limit as u64
}

// ── KDB encoding ─────────────────────────────────────────────────────────

/// `sketch` after its [`TAG_SKETCH`]: kind, version, encoding.
pub fn write_kdb(w: &mut impl io::Write, sketch: &Sketch) -> io::Result<()> {
    match sketch {
        Sketch::Bloom(chain) => {
            w.write_all(&[KIND_BLOOM, BLOOM_VERSION])?;
            bloom::write_kdb(w, chain)
        }
        Sketch::CountMin(v) => {
            let version = match v.counters.cell() {
                cms::DEFAULT_CELL => CMS_VERSION,
                _ => CMS_VERSION_SIZED,
            };
            w.write_all(&[KIND_CMS, version])?;
            cms::write_kdb(w, v)
        }
        Sketch::TopK(v) => {
            w.write_all(&[KIND_TOPK, TOPK_VERSION])?;
            topk::write_kdb(w, v)
        }
        Sketch::Cuckoo(v) => {
            w.write_all(&[KIND_CUCKOO, CUCKOO_VERSION])?;
            cuckoo::write_kdb(w, v)
        }
        Sketch::TDigest(v) => {
            w.write_all(&[KIND_TDIGEST, TDIGEST_VERSION])?;
            tdigest::write_kdb(w, v)
        }
    }
}

/// A value written by [`write_kdb`].
pub fn read_kdb(r: &mut impl io::Read) -> io::Result<Sketch> {
    let mut head = [0u8; 2];
    r.read_exact(&mut head)?;
    match head {
        [KIND_BLOOM, BLOOM_VERSION] => Ok(Sketch::Bloom(bloom::read_kdb(r)?)),
        [KIND_CMS, CMS_VERSION] => Ok(Sketch::CountMin(cms::read_kdb(r, false)?)),
        [KIND_CMS, CMS_VERSION_SIZED] => Ok(Sketch::CountMin(cms::read_kdb(r, true)?)),
        [KIND_TOPK, TOPK_VERSION] => Ok(Sketch::TopK(topk::read_kdb(r)?)),
        [KIND_CUCKOO, CUCKOO_VERSION] => Ok(Sketch::Cuckoo(cuckoo::read_kdb(r)?)),
        [KIND_TDIGEST, TDIGEST_VERSION] => Ok(Sketch::TDigest(tdigest::read_kdb(r)?)),
        [kind, version] => Err(invalid(&format!(
            "probabilistic value of kind {kind}, version {version}, is not known to this \
             version of KiviDB"
        ))),
    }
}

pub(crate) fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

pub(crate) fn read_u32(r: &mut impl io::Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

pub(crate) fn read_u64(r: &mut impl io::Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

/// `len` bytes, read a megabyte at a time so that a corrupt length does
/// not allocate more than the stream holds. The memory is asked for, not
/// assumed: if it cannot be had, this is an error, not an abort.
pub(crate) fn read_vec(r: &mut impl io::Read, len: usize) -> io::Result<Vec<u8>> {
    const STEP: usize = 1 << 20;
    let mut out = Vec::new();
    while out.len() < len {
        let start = out.len();
        let n = (len - start).min(STEP);
        // Doubling, as `Vec` grows, but up to `len` and no further.
        let want = (start + n).max(out.capacity().saturating_mul(2)).min(len);
        if want > out.capacity() {
            out.try_reserve_exact(want - start).map_err(|_| {
                io::Error::new(io::ErrorKind::OutOfMemory, "no memory for a filter")
            })?;
        }
        out.resize(start + n, 0);
        r.read_exact(&mut out[start..])?;
    }
    Ok(out)
}

/// `n` values of `T`, each made by `of` from `SIZE` bytes, read from `r` a
/// megabyte at a time: the bytes are never held whole beside the values.
/// The values' memory is asked for (not assumed), and as the stream gives
/// them, doubling as `Vec` grows, so that a corrupt length allocates no
/// more than about twice what the stream holds.
pub(crate) fn read_values<T, const SIZE: usize>(
    r: &mut impl io::Read,
    n: usize,
    of: impl Fn(&[u8; SIZE]) -> T,
) -> io::Result<Vec<T>> {
    // A whole number of values.
    const STEP: usize = 1 << 20;
    let total = n
        .checked_mul(SIZE)
        .ok_or_else(|| invalid("a value longer than memory"))?;
    let mut out: Vec<T> = Vec::new();
    let mut buf = vec![0u8; total.min(STEP)];
    let mut left = total;
    while left > 0 {
        let len = left.min(STEP);
        r.read_exact(&mut buf[..len])?;
        let more = len / SIZE;
        if out.capacity() - out.len() < more {
            let want = (out.len() + more)
                .max(out.capacity().saturating_mul(2))
                .min(n);
            out.try_reserve_exact(want - out.len()).map_err(|_| {
                io::Error::new(io::ErrorKind::OutOfMemory, "no memory for a sketch")
            })?;
        }
        out.extend(buf[..len].as_chunks::<SIZE>().0.iter().map(&of));
        left -= len;
    }
    Ok(out)
}

/// `n` values of `T` from zeroed memory, or `None` if it cannot be had (the
/// memory asked for, not assumed). The pages come zeroed from the system
/// and are not written here: making a large sketch costs nothing of its
/// size until it is used, so a command that makes one holds its key's order
/// and the write gate no longer for its size. `T` is a plain number, or a
/// struct of them, all of whose zero bytes are a value ([`Zeroed`]).
pub(crate) fn zeroed<T: Zeroed>(n: usize) -> Option<Vec<T>> {
    if n == 0 || std::mem::size_of::<T>() == 0 {
        return Some(Vec::new());
    }
    let layout = std::alloc::Layout::array::<T>(n).ok()?;
    // SAFETY: the layout is of n > 0 values of a type of non-zero size; the
    // memory is zeroed, and all-zero bytes are a `T` (`Zeroed`); the vector
    // owns it, with the length and capacity it was asked for.
    unsafe {
        let p = std::alloc::alloc_zeroed(layout).cast::<T>();
        if p.is_null() {
            return None;
        }
        Some(Vec::from_raw_parts(p, n, n))
    }
}

/// A type all of whose zero bytes are a value of it, for [`zeroed`].
///
/// # Safety
///
/// Only for plain numbers and structs of them, without padding that matters.
pub(crate) unsafe trait Zeroed: Copy {}
// SAFETY: plain numbers.
unsafe impl Zeroed for u8 {}
// SAFETY: plain numbers.
unsafe impl Zeroed for u32 {}

#[cfg(test)]
mod tests {
    use super::*;
    use bloom::{BloomChain, Limits, Params};

    fn one_layer(capacity: u64) -> Sketch {
        let params = Params {
            capacity,
            error: 0.01,
            expansion: 2,
            nonscaling: true,
        };
        let limits = Limits::structural();
        Sketch::Bloom(BloomChain::new(params, limits).unwrap())
    }

    /// One layer of 12 MB is freed in the background, as many small
    /// ones are; a small filter is not.
    #[test]
    fn free_effort_goes_by_bytes() {
        let lazily = crate::lazyfree::THRESHOLD;
        assert!(one_layer(10_000_000).free_effort() > lazily);
        assert!(one_layer(100).free_effort() <= lazily);
    }

    #[test]
    fn kdb_len_is_what_is_written() {
        let sketch = one_layer(1000);
        let mut out = Vec::new();
        write_kdb(&mut out, &sketch).unwrap();
        assert_eq!(out.len() as u64, sketch.kdb_len());
    }
}
