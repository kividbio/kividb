//! One immutable list version per checkpoint. A version owns its own ordered
//! directory and references to the chunks visible at the AOF cut. It has no
//! reference to the live list, its lock, or its keyspace entry.

use super::{Buf, Chunk, Chunks, PackedList, SHARED_HEADER, frame_len, hdr};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use crate::config::CowBudget;

static POLICY: OnceLock<CowBudget> = OnceLock::new();
static LAST_LIMIT: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn configure(policy: CowBudget) {
    let _ = POLICY.set(policy);
}

fn policy() -> CowBudget {
    POLICY.get().copied().unwrap_or(CowBudget::Auto)
}

// No filesystem access with writes held. Unknown Linux headroom is a
// reason to keep using the ordinary encoder for this generation.
pub(crate) fn sample_headroom() -> usize {
    if policy() == CowBudget::Fixed(0) {
        return 0;
    }
    #[cfg(target_os = "linux")]
    {
        available().unwrap_or(0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        usize::MAX
    }
}

fn limit(policy: CowBudget, max: usize, used: usize, available: usize) -> usize {
    let target = match policy {
        CowBudget::Auto if max == 0 => 64 << 20,
        CowBudget::Auto => max / 16,
        CowBudget::Fixed(bytes) => bytes,
    };
    // Leave at least three quarters of known spare room for live writes,
    // the new log, the other snapshot pieces and allocator overhead.
    let spare = if max == 0 {
        available
    } else {
        available.min(max.saturating_sub(used))
    };
    target.min(spare / 4)
}

pub(crate) fn budget(available: usize) -> usize {
    let max = crate::RUNTIME_MAXMEMORY.load(Relaxed);
    let bytes = limit(policy(), max, crate::memory_use::allocated(), available);
    LAST_LIMIT.store(bytes, Relaxed);
    bytes
}

pub(crate) fn reserved() -> usize {
    RESERVED.load(Relaxed)
}

#[cfg(any(target_os = "linux", test))]
fn headroom(meminfo: &str, groups: &str, root: &std::path::Path) -> Option<usize> {
    use std::fs::read_to_string as read;
    use std::path::{Component, Path};
    let kb: u64 = meminfo
        .lines()
        .find_map(|s| s.strip_prefix("MemAvailable:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let mut left = kb.checked_mul(1024)?;
    for line in groups.lines() {
        let mut parts = line.splitn(3, ':');
        let hierarchy = parts.next()?;
        let controllers = parts.next()?;
        let path = parts.next()?;
        let unified = hierarchy == "0" && controllers.is_empty();
        let (base, limits, current): (_, &[&str], _) = if unified {
            (
                root.to_owned(),
                &["memory.max", "memory.high"],
                "memory.current",
            )
        } else if controllers.split(',').any(|s| s == "memory") {
            (
                root.join("memory"),
                &["memory.limit_in_bytes"],
                "memory.usage_in_bytes",
            )
        } else {
            continue;
        };
        let rel = Path::new(path.trim_start_matches('/'));
        let mut dir = base.clone();
        if rel.components().all(|p| matches!(p, Component::Normal(_))) {
            dir.push(rel);
        } else {
            return None;
        }
        if !dir.is_dir() {
            return None;
        }
        loop {
            for name in limits {
                let s = match read(dir.join(name)) {
                    Ok(s) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) => return None,
                };
                if s.trim() == "max" {
                    continue;
                }
                let cap: u64 = s.trim().parse().ok()?;
                let bytes: u64 = read(dir.join(current)).ok()?.trim().parse().ok()?;
                left = left.min(cap.saturating_sub(bytes));
            }
            if dir == base || !dir.pop() {
                break;
            }
        }
    }
    Some(usize::try_from(left).unwrap_or(usize::MAX))
}

#[cfg(target_os = "linux")]
fn available() -> Option<usize> {
    use std::fs::read_to_string as read;
    headroom(
        &read("/proc/meminfo").ok()?,
        &read("/proc/self/cgroup").ok()?,
        std::path::Path::new("/sys/fs/cgroup"),
    )
}

pub(crate) const MIN_CHUNKS: usize = 64;
static RETAINED: AtomicUsize = AtomicUsize::new(0);
static RESERVED: AtomicUsize = AtomicUsize::new(0);
static PINNED: AtomicUsize = AtomicUsize::new(0);
static FALLBACKS: AtomicUsize = AtomicUsize::new(0);
static LAST_GENERATION: AtomicU64 = AtomicU64::new(0);
static DETACHED: AtomicUsize = AtomicUsize::new(0);
static COPIED: AtomicUsize = AtomicUsize::new(0);

/// The ends change on every queue operation. Count them directly at the
/// cut and keep only the interior allocation sizes here. Structural edits
/// can invalidate the sum. The next admission rebuilds it under the list
/// read lock, even if the budget is too small to admit that version.
#[derive(Default)]
pub(super) struct Middle(OnceLock<usize>);

impl Clone for Middle {
    fn clone(&self) -> Self {
        // COPY compacts the buffers. Their capacities need not match.
        Self::default()
    }
}

impl Middle {
    pub(super) fn new(chunks: &VecDeque<Slot>) -> Self {
        Self(OnceLock::from(Self::sum(chunks)))
    }

    fn sum(chunks: &VecDeque<Slot>) -> usize {
        chunks
            .iter()
            .skip(1)
            .take(chunks.len().saturating_sub(2))
            .map(|c| c.buf.capacity())
            .sum()
    }

    #[inline]
    pub(super) fn change(&mut self, old: usize, new: usize) {
        if let Some(total) = self.0.get_mut() {
            *total = *total - old + new;
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.0.take();
    }

    pub(super) fn bytes(&self, chunks: &VecDeque<Slot>) -> usize {
        let bytes = *self.0.get_or_init(|| Self::sum(chunks));
        debug_assert_eq!(bytes, Self::sum(chunks));
        bytes
    }
}

pub(crate) fn retained() -> usize {
    RETAINED.load(Relaxed)
}

// Actual snapshot-only allocations. Count them in used_memory but, like
// encoded spill buffers, never evict live keys to make room for them.
#[derive(Default)]
struct Retained(AtomicUsize);

impl Retained {
    fn new(bytes: usize) -> Self {
        let count = Self::default();
        count.charge(bytes);
        count
    }

    // Only the sole live Slot can retire this allocation. Its Arc keeps
    // the counter alive until the charge has been recorded.
    fn charge(&self, bytes: usize) {
        debug_assert_eq!(self.0.load(Relaxed), 0);
        crate::memory_use::not_counted_add(bytes);
        RETAINED.fetch_add(bytes, Relaxed);
        self.0.store(bytes, Relaxed);
    }
}

impl Drop for Retained {
    fn drop(&mut self) {
        let bytes = *self.0.get_mut();
        if bytes != 0 {
            crate::memory_use::counted_again(bytes);
            RETAINED.fetch_sub(bytes, Relaxed);
        }
    }
}

pub(crate) fn info(out: &mut String) {
    for (name, value) in [
        ("auto", u64::from(policy() == CowBudget::Auto)),
        ("budget_bytes", LAST_LIMIT.load(Relaxed) as u64),
        ("reserved_bytes", reserved() as u64),
        ("retained_bytes", retained() as u64),
        ("lists_pinned", PINNED.load(Relaxed) as u64),
        ("budget_fallbacks", FALLBACKS.load(Relaxed) as u64),
        ("last_pinned_generation", LAST_GENERATION.load(Relaxed)),
        ("chunks_detached", DETACHED.load(Relaxed) as u64),
        ("frame_bytes_copied", COPIED.load(Relaxed) as u64),
    ] {
        let _ = write!(out, "checkpoint_cow_{name}:{value}\r\n");
    }
}

#[derive(Default)]
pub(super) struct Shared {
    chunk: Chunk,
    retired: Retained,
}

/// Only the live directory can retire a chunk. The snapshot never holds
/// a reference to a key or its lock, including after DEL or FLUSHALL.
#[derive(Default)]
pub(super) struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        // A live chunk still belongs to the eviction set while shared.
        // Once only snapshots need it, exclude its bytes until final drop.
        if self.is_shared() {
            self.0.retired.charge(SHARED_HEADER + self.buf.capacity());
        }
    }
}

impl Slot {
    pub(super) fn new(chunk: Chunk) -> Self {
        Self(Arc::new(Shared {
            chunk,
            retired: Retained::default(),
        }))
    }

    pub(super) fn reclaim(mut self) -> Chunk {
        if let Some(frame) = Arc::get_mut(&mut self.0) {
            return std::mem::take(&mut frame.chunk);
        }
        note_copy(self.live());
        self.0.chunk.clone()
    }

    /// Never copy the overwritten frame. Build the replacement at its
    /// final size, including when a short length becomes a long one.
    pub(super) fn set_item(&mut self, index: usize, value: &[u8]) {
        if let Some(chunk) = Arc::get_mut(&mut self.0) {
            chunk.chunk.set(index, value);
            return;
        }
        let old = &self.0.chunk;
        let (at, len) = old.at(index);
        let payload = at + hdr(len);
        if len == value.len() && &old.buf[payload..payload + len] == value {
            return;
        }
        let before = &old.buf[old.start as usize..at];
        let after = &old.buf[at + frame_len(len)..];
        let copied = before.len() + after.len();
        let mut next = Chunk {
            buf: Buf::with_capacity(copied + frame_len(value.len())),
            count: old.count - 1,
            start: 0,
            mixed: old.mixed,
        };
        next.buf.extend_from_slice(before);
        next.push_back(value);
        next.buf.extend_from_slice(after);
        *self = Self::new(next);
        note_copy(copied);
    }

    pub(super) fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

// Ordinary list copies stay independent. Only pin() shares handles.
impl Clone for Slot {
    fn clone(&self) -> Self {
        Self::new(self.0.chunk.clone())
    }
}

impl Deref for Slot {
    type Target = Chunk;
    fn deref(&self) -> &Chunk {
        &self.0.chunk
    }
}

fn note_copy(bytes: usize) {
    DETACHED.fetch_add(1, Relaxed);
    COPIED.fetch_add(bytes, Relaxed);
}

impl DerefMut for Slot {
    fn deref_mut(&mut self) -> &mut Chunk {
        // The only owners besides this slot are immutable checkpoint
        // handles. Never lend mutable access to those frames.
        if self.is_shared() {
            note_copy(self.live());
            *self = Self::new(self.0.chunk.clone());
        }
        &mut Arc::get_mut(&mut self.0).expect("private live chunk").chunk
    }
}

struct Reservation(usize);

impl Reservation {
    fn acquire(bytes: usize, limit: usize) -> Option<Self> {
        let mut used = RESERVED.load(Relaxed);
        loop {
            let next = used.checked_add(bytes).filter(|&n| n <= limit)?;
            match RESERVED.compare_exchange_weak(used, next, Relaxed, Relaxed) {
                Ok(_) => return Some(Self(bytes)),
                Err(current) => used = current,
            }
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        RESERVED.fetch_sub(self.0, Relaxed);
    }
}

pub(crate) struct View {
    pub(crate) key: Box<[u8]>,
    pub(crate) len: usize,
    chunks: Vec<Arc<Shared>>,
    // Release the reservation last, after the directory and its chunks.
    _metadata: Retained,
    _charge: Reservation,
}

impl View {
    pub(crate) fn pin(
        list: &PackedList,
        key: &[u8],
        generation: u64,
        limit: usize,
    ) -> Option<Box<Self>> {
        let Chunks::Many(m) = &list.chunks else {
            return None;
        };
        let n = m.chunks.len();
        if n < MIN_CHUNKS || key.len() >= u32::MAX as usize {
            return None;
        }
        // Reserve the entire old allocation, including slack, even if all
        // the chunks are replaced or the live key disappears immediately.
        // This is a bound on retained list allocations, not on process RSS.
        let meta = size_of::<Self>().checked_add(key.len())?;
        let amount = meta
            .checked_add(n.checked_mul(SHARED_HEADER + size_of::<Slot>())?)?
            .checked_add(m.middle.bytes(&m.chunks))?
            .checked_add(m.chunks[0].buf.capacity())?
            .checked_add(m.chunks[n - 1].buf.capacity())?;
        let Some(charge) = Reservation::acquire(amount, limit) else {
            FALLBACKS.fetch_add(1, Relaxed);
            return None;
        };
        let mut chunks = Vec::new();
        chunks.try_reserve_exact(n).ok()?;
        if chunks.capacity() > n {
            return None;
        }
        chunks.extend(m.chunks.iter().map(|slot| Arc::clone(&slot.0)));
        LAST_GENERATION.store(generation, Relaxed);
        PINNED.fetch_add(1, Relaxed);
        Some(Box::new(Self {
            key: key.into(),
            len: list.len(),
            chunks,
            _metadata: Retained::new(meta + n * size_of::<Slot>()),
            _charge: charge,
        }))
    }

    // Only the in-memory image size hint asks for the exact payload size.
    pub(crate) fn encoded_len(&self) -> usize {
        let mut size = 9 + self.key.len() + self.len * 4;
        for frame in &self.chunks {
            let chunk = &frame.chunk;
            chunk.each_from(0, chunk.count(), &mut |bytes| {
                size += bytes.len();
                true
            });
        }
        size
    }

    #[cfg(test)]
    fn items(&self) -> impl Iterator<Item = &[u8]> {
        self.chunks
            .iter()
            .flat_map(|frame| (0..frame.chunk.count()).map(|i| frame.chunk.get(i)))
    }

    /// Release each reference as soon as the writer owns its bytes.
    /// Keep the entire reservation through the last write or any error.
    pub(crate) fn drain_items(
        mut self,
        mut write: impl FnMut(&[u8]) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        for frame in self.chunks.drain(..) {
            let slot = &frame.chunk;
            let mut result = Ok(());
            slot.each_from(0, slot.count(), &mut |bytes| {
                result = write(bytes);
                result.is_ok()
            });
            result?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn test_budget() -> std::sync::MutexGuard<'static, ()> {
    static TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TEST.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn has_shared_chunk(list: &PackedList) -> bool {
    matches!(&list.chunks, Chunks::Many(m) if m.chunks.iter().any(|slot| Arc::strong_count(&slot.0) > 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_constrains_both_auto_and_explicit_limits() {
        use CowBudget::*;
        const M: usize = 1 << 20;
        assert_eq!(limit(Auto, 0, 0, usize::MAX), 64 * M);
        assert_eq!(limit(Auto, 512 * M, 0, usize::MAX), 32 * M);
        assert_eq!(limit(Auto, 512 * M, 500 * M, usize::MAX), 3 * M);
        assert_eq!(limit(Fixed(64 * M), 512 * M, 0, usize::MAX), 64 * M);
        assert_eq!(limit(Fixed(64 * M), 512 * M, 0, 40 * M), 10 * M);
        assert_eq!(limit(Fixed(64 * M), 512 * M, 513 * M, usize::MAX), 0);
        assert_eq!(limit(Fixed(0), 0, 0, usize::MAX), 0);
    }

    #[test]
    fn sample_uses_enclosing_limits_and_fails_closed_on_missing_usage() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let info = "MemAvailable: 1024 kB";
        let child = root.join("child");
        std::fs::create_dir(&child).unwrap();
        std::fs::write(child.join("memory.max"), "max").unwrap();
        std::fs::write(root.join("memory.high"), "900000").unwrap();
        assert_eq!(headroom(info, "0::/child", root), None);
        std::fs::write(root.join("memory.current"), "600000").unwrap();
        assert_eq!(headroom(info, "0::/child", root), Some(300000));
        assert_eq!(headroom(info, "0::/../other", root), None);
        let v1 = root.join("memory");
        std::fs::create_dir(&v1).unwrap();
        std::fs::write(v1.join("memory.limit_in_bytes"), "900000").unwrap();
        std::fs::write(v1.join("memory.usage_in_bytes"), "950000").unwrap();
        assert_eq!(headroom(info, "1:memory:/", root), Some(0));
    }

    #[test]
    fn admission_is_shared_and_only_retired_blocks_are_excluded() {
        let _budget = test_budget();
        let mut live = sample(8192);
        let old = View::pin(&live, b"k", 7, LIMIT_TEST).unwrap();
        let amount = old._charge.0;
        assert_eq!(reserved(), amount);
        assert!(retained() > 0 && retained() < amount);
        assert!(View::pin(&live, b"z", 7, amount * 2 - 1).is_none());
        let slot = &old.chunks[0];
        assert_eq!(slot.retired.0.load(Relaxed), 0);
        assert!(live.set(0, b"new"));
        assert_eq!(
            slot.retired.0.load(Relaxed),
            SHARED_HEADER + slot.chunk.buf.capacity()
        );
        assert_eq!(old.chunks[1].retired.0.load(Relaxed), 0);
        drop(live);
        assert_eq!(retained(), amount);
        drop(old);
        assert_eq!(reserved(), 0);
        assert_eq!(retained(), 0);
    }

    fn sample(n: usize) -> PackedList {
        let mut x = PackedList::new();
        for i in 0..n {
            assert!(x.push_back(&i.to_be_bytes()));
        }
        x
    }

    fn references(list: &PackedList) -> Vec<usize> {
        let Chunks::Many(m) = &list.chunks else {
            panic!("expected multiple chunks")
        };
        m.chunks
            .iter()
            .map(|x| Arc::as_ptr(&x.0) as usize)
            .collect()
    }

    #[test]
    fn only_the_first_write_to_a_pinned_chunk_detaches_it() {
        let _budget = test_budget();
        let mut live = sample(8192);
        let before = references(&live);
        let old = View::pin(&live, b"old", 7, LIMIT_TEST).unwrap();
        assert_eq!(
            before,
            old.chunks
                .iter()
                .map(|x| Arc::as_ptr(x) as usize)
                .collect::<Vec<_>>()
        );
        assert!(live.set(137, b"one"));
        let next = references(&live);
        assert_eq!(before.iter().zip(&next).filter(|(a, b)| a != b).count(), 1);
        assert!(live.set(138, b"two"));
        assert_eq!(next, references(&live));
        let later = View::pin(&live, b"renamed", 8, LIMIT_TEST).unwrap();
        assert!(live.set(137, b"new"));
        assert_eq!(later.items().nth(137), Some(&b"one"[..]));
        assert_eq!(old.items().nth(137), Some(&137usize.to_be_bytes()[..]));
        assert_eq!(live.get(137), Some(&b"new"[..]));
        drop((old, later));
        let free = references(&live);
        assert!(live.set(0, b"free"));
        assert_eq!(free, references(&live));
    }

    const LIMIT_TEST: usize = 64 << 20;

    fn check_charge(live: &PackedList) {
        let Chunks::Many(m) = &live.chunks else {
            unreachable!()
        };
        let bytes = m.chunks.iter().map(|c| c.buf.capacity()).sum::<usize>();
        let expected =
            size_of::<View>() + 1 + m.chunks.len() * (size_of::<Slot>() + SHARED_HEADER) + bytes;
        assert!(View::pin(live, b"k", 1, expected - 1).is_none());
        let pinned = View::pin(live, b"k", 1, LIMIT_TEST).unwrap();
        assert_eq!(pinned._charge.0, expected);
        assert!(pinned.items().eq(live.iter()));
    }

    #[test]
    fn charges_follow_both_ends_copies_splits_and_rebuilt_directories() {
        let _budget = test_budget();
        let mut live = sample(8192);
        check_charge(&live);
        for i in 0..160 {
            live.push_back(&[0; 128]);
            live.push_front(&[1; 127]);
            if i % 32 == 0 {
                check_charge(&live);
            }
        }
        for _ in 0..130 {
            live.drop_back();
            live.drop_front();
        }
        let pin = View::pin(&live, b"a", 7, LIMIT_TEST).unwrap();
        for (i, n) in [(1, 127), (205, 1024), (400, 0), (500, 128), (8188, 7)] {
            assert!(live.set(i, &vec![3; n]));
            check_charge(&live);
        }
        drop(pin);
        check_charge(&live.clone());
        assert!(live.insert(222, b"insert"));
        check_charge(&live);
        live.remove_matching(b"insert", -1);
        check_charge(&live);
        live.keep_range(240, 7397);
        check_charge(&live);
        for _ in 0..100 {
            live.rotate(false, |_| ()).unwrap();
        }
        check_charge(&live);
    }

    #[test]
    fn a_pinned_miss_or_identical_write_keeps_the_same_buffers() {
        let _budget = test_budget();
        let mut live = sample(8192);
        let old = View::pin(&live, b"k", 9, LIMIT_TEST).unwrap();
        let ids = references(&live);
        assert_eq!(live.remove_matching(b"absent", -1), 0);
        assert_eq!(live.remove_matching(b"absent", 0), 0);
        assert!(live.set(110, &110usize.to_be_bytes()));
        assert_eq!(ids, references(&live));
        assert!(live.set(110, &[4; 1024]));
        assert_eq!(old.items().nth(110), Some(&110usize.to_be_bytes()[..]));
        assert_eq!(live.get(110), Some(&[4; 1024][..]));
        assert!(
            live.iter()
                .enumerate()
                .all(|(i, v)| i == 110 || v == i.to_be_bytes())
        );
    }

    #[test]
    fn a_written_chunk_is_released_before_the_next_and_errors_release_the_rest() {
        let _budget = test_budget();
        let live = sample(8192);
        let pin = View::pin(&live, b"k", 3, LIMIT_TEST).unwrap();
        let Chunks::Many(m) = &live.chunks else {
            unreachable!()
        };
        let mut n = 0usize;
        let error = pin
            .drain_items(|item| {
                assert_eq!(item, n.to_be_bytes());
                if n == super::super::CHUNK_ENTRIES {
                    assert!(!m.chunks[0].is_shared());
                    assert!(m.chunks[1].is_shared());
                    return Err(std::io::Error::other("cancel"));
                }
                n += 1;
                Ok(())
            })
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::Other);
        assert!(!has_shared_chunk(&live));
    }

    #[test]
    fn rejected_values_hold_no_pins_and_cancelling_a_view_releases_them() {
        let _budget = test_budget();
        let mut live = sample(8192);
        let before = references(&live);
        assert!(View::pin(&live, b"short budget", 1, 1).is_none());
        assert!(View::pin(&sample(128), b"small", 1, LIMIT_TEST).is_none());
        let old = View::pin(&live, b"accepted", 1, LIMIT_TEST).unwrap();
        let weak = Arc::downgrade(&old.chunks[0]);
        drop(old);
        assert_eq!(weak.strong_count(), 1);
        drop(weak);
        assert!(live.set(0, b"after"));
        assert_eq!(before, references(&live));
    }

    #[test]
    fn edits_that_split_merge_and_drain_chunks_do_not_change_the_old_order() {
        let _budget = test_budget();
        let mut live = sample(16384);
        live.drop_front();
        live.drop_back();
        let old = View::pin(&live, b"v", 11, LIMIT_TEST).unwrap();
        for i in 0..130 {
            assert!(live.insert(200 + i, b"insert"));
        }
        assert_eq!(live.remove_matching(b"insert", 0), 130);
        live.rotate(true, |_| ()).unwrap();
        live.keep_range(32, 80);
        live.clear();
        drop(live);
        assert!(old.items().eq((1..16383usize).map(|i| i.to_be_bytes())));
    }
}
