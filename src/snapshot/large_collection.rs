//! One worker and spill budget for hashes, lists and sorted sets. With the write
//! gate closed, a shard worker pins the entry and records its place in the
//! image. One read guard covers the header and every range of that entry.

use super::*;
use crate::types::HashFields;
use parking_lot::{RwLock, RwLockReadGuard};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MEMBERS_PER_WORKER: usize = 65_536;
const FIELDS_PER_WORKER: usize = 32_768;

pub(super) struct Pending {
    at: usize,
    entry: store::EntryRef,
    ready: Option<EncodedPart>,
}

fn defer(
    entry: &store::EntryView<'_>,
    out: &mut SpillingBuf<'_>,
    pending: &mut Vec<Pending>,
) -> io::Result<()> {
    out.end_piece()?;
    pending.push(Pending {
        at: out.pieces.len(),
        entry: entry.hold(),
        ready: None,
    });
    Ok(())
}

pub(super) fn sorted_set(
    entry: &store::EntryView<'_>,
    set: &SortedSetInner,
    out: &mut SpillingBuf<'_>,
    pending: &mut Vec<Pending>,
) -> io::Result<()> {
    if set.len() < 2 * MEMBERS_PER_WORKER || set.is_packed() {
        write_key(out, entry.key())?;
        write_blessed(out, entry.blessed())?;
        out.write_all(&[TAG_SORTEDSET])?;
        return write_sorted_set(out, set);
    }
    defer(entry, out, pending)
}

pub(super) fn list(
    entry: &store::EntryView<'_>,
    list: &ListValues,
    out: &mut SpillingBuf<'_>,
    pending: &mut Vec<Pending>,
    slots: usize,
    failed: &AtomicBool,
) -> io::Result<()> {
    let Some(packed) = list.as_packed() else {
        write_key(out, entry.key())?;
        write_blessed(out, entry.blessed())?;
        return write_list(out, list);
    };
    // Admission happens before any bytes of this key are written. Complete
    // a pending spill batch at the same boundary as deferred range jobs.
    // A rejected view falls through to the existing split or inline path.
    #[cfg(feature = "checkpoint-cow")]
    if packed.chunk_count() >= crate::packed_list::checkpoint::MIN_CHUNKS
        && let Some((generation, limit)) = out.spill.as_ref().and_then(|(s, _, _)| s.checkpoint)
        && let Some(view) =
            crate::packed_list::checkpoint::View::pin(packed, entry.key(), generation, limit)
    {
        out.end_piece()?;
        out.pieces.push(Piece::PinnedList {
            view,
            blessed: entry.blessed(),
        });
        return Ok(());
    }
    // A split starts two encoders and can keep two spill writers busy.
    // On smaller teams let the shard worker finish the list in place.
    if slots >= 4 && list.len() >= 2 * MEMBERS_PER_WORKER {
        return defer(entry, out, pending);
    }
    write_key(out, entry.key())?;
    write_blessed(out, entry.blessed())?;
    out.write_all(&[TAG_LIST])?;
    out.write_all(&(list.len() as u32).to_le_bytes())?;
    let n = write_chunks(out, packed, 0..packed.chunk_count(), failed)?;
    debug_assert_eq!(n, list.len());
    Ok(())
}

/// Use the same packed walk for ordinary lists and deferred ranges.
/// Stop the walk on the first spill error or cancellation.
fn write_chunks(
    out: &mut SpillingBuf<'_>,
    list: &crate::packed_list::PackedList,
    range: Range<usize>,
    failed: &AtomicBool,
) -> io::Result<usize> {
    let mut n = 0usize;
    for index in range {
        check(failed)?;
        #[cfg(feature = "checkpoint-cow")]
        if let Some((frames, count)) = list.short_frames(index)
            && append_short_frames(&mut out.current, frames, count)
        {
            n += count;
            continue;
        }
        let (count, bytes) = list.chunk_size(index);
        // Frame bytes already cover every payload. Allow another four
        // bytes per element for the on-disk lengths. If the whole chunk
        // fits, no element in it can grow the buffer or trigger a spill.
        let buf = &mut out.current;
        if bytes + 4 * count <= buf.capacity() - buf.len() {
            list.for_each_in_chunk(index, |item| {
                buf.extend_from_slice(&(item.len() as u32).to_le_bytes());
                buf.extend_from_slice(item);
                true
            });
        } else {
            let mut result = Ok(());
            list.for_each_in_chunk(index, |item| {
                result = write_bytes(out, item);
                result.is_ok()
            });
            result?;
        }
        n += count;
    }
    Ok(n)
}

/// Write a whole short-frame chunk into the current spill part. Keep
/// mixed chunks and every write crossing a part on the ordinary path.
#[cfg(feature = "checkpoint-cow")]
#[inline]
fn append_short_frames(out: &mut Vec<u8>, mut frames: &[u8], count: usize) -> bool {
    let size = frames.len() + 2 * count;
    let start = out.len();
    if size > out.capacity() - start {
        return false;
    }
    out.resize(start + size, 0);
    let mut dst = &mut out[start..];
    while !frames.is_empty() {
        let len = frames[0] as usize;
        let (frame, tail) = frames.split_at(len + 2);
        let (item, rest) = dst.split_at_mut(len + 4);
        // resize already initialized the high bytes of the u32 length.
        item[0] = frame[0];
        item[4..].copy_from_slice(&frame[1..len + 1]);
        frames = tail;
        dst = rest;
    }
    debug_assert!(dst.is_empty());
    true
}

pub(super) fn hash(
    entry: &store::EntryView<'_>,
    fields: &HashFields,
    out: &mut SpillingBuf<'_>,
    pending: &mut Vec<Pending>,
) -> io::Result<()> {
    let Some(table) = fields.table() else {
        write_key(out, entry.key())?;
        write_blessed(out, entry.blessed())?;
        out.write_all(&[TAG_HASH])?;
        return write_hash_fields(out, fields);
    };
    if fields.len() >= 2 * FIELDS_PER_WORKER {
        return defer(entry, out, pending);
    }
    write_key(out, entry.key())?;
    write_blessed(out, entry.blessed())?;
    out.write_all(&[TAG_HASH])?;
    out.write_all(&(fields.len() as u32).to_le_bytes())?;
    table.try_for_each_field_range(0..table.snapshot_groups(), |field, value| {
        write_saved_pair(out, field, value)
    })
}

enum Guard<'a> {
    Hash(RwLockReadGuard<'a, HashFields>),
    List(RwLockReadGuard<'a, ListValues>),
    SortedSet(RwLockReadGuard<'a, SortedSetInner>),
}

/// Only the first lock may wait. Defer a contended key to the next batch
/// so no worker waits for a second lock while holding a first.
fn acquire(item: &Pending, wait: bool) -> io::Result<Option<Guard<'_>>> {
    fn read<T>(lock: &RwLock<T>, wait: bool) -> Option<RwLockReadGuard<'_, T>> {
        if wait {
            Some(lock.read())
        } else {
            lock.try_read()
        }
    }
    match item.entry.value() {
        ValueRef::Hash(hash) => Ok(read(hash, wait).map(Guard::Hash)),
        ValueRef::List(list) => Ok(read(list, wait).map(Guard::List)),
        ValueRef::SortedSet(set) => Ok(read(set, wait).map(Guard::SortedSet)),
        _ => Err(io::Error::other("expected a held collection")),
    }
}

fn check(failed: &AtomicBool) -> io::Result<()> {
    if failed.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "another capture worker failed",
        ));
    }
    Ok(())
}

fn packed(list: &ListValues) -> io::Result<&crate::packed_list::PackedList> {
    list.as_packed()
        .ok_or_else(|| io::Error::other("expected a held packed list"))
}

impl Guard<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Hash(h) => h.len(),
            Self::List(list) => list.len(),
            Self::SortedSet(z) => z.len(),
        }
    }

    fn min_per_worker(&self) -> usize {
        match self {
            Self::Hash(_) => FIELDS_PER_WORKER,
            Self::List(_) | Self::SortedSet(_) => MEMBERS_PER_WORKER,
        }
    }

    fn extent(&self) -> io::Result<usize> {
        match self {
            Self::Hash(h) => h
                .table()
                .map(|t| t.snapshot_groups())
                .ok_or_else(|| io::Error::other("expected a held hash table")),
            // Split only between chunks, even after edits leave partial ones.
            Self::List(list) => Ok(packed(list)?.chunk_count()),
            Self::SortedSet(z) => Ok(z.len()),
        }
    }

    fn encode(
        &self,
        out: &mut SpillingBuf<'_>,
        (key, blessed): (&[u8], bool),
        first: bool,
        range: Range<usize>,
        failed: &AtomicBool,
    ) -> io::Result<usize> {
        check(failed)?;
        if first {
            write_key(out, key)?;
            write_blessed(out, blessed)?;
            let tag = match self {
                Self::Hash(_) => TAG_HASH,
                Self::List(_) => TAG_LIST,
                Self::SortedSet(_) => TAG_SORTEDSET,
            };
            out.write_all(&[tag])?;
            out.write_all(&(self.len() as u32).to_le_bytes())?;
        }
        let mut n = 0usize;
        match self {
            Self::Hash(h) => {
                let table = h
                    .table()
                    .ok_or_else(|| io::Error::other("expected a held hash table"))?;
                table.try_for_each_field_range(range, |field, value| {
                    if n.is_multiple_of(2048) {
                        check(failed)?;
                    }
                    write_saved_pair(out, field, value)?;
                    n += 1;
                    Ok::<_, io::Error>(())
                })?;
            }
            Self::List(list) => return write_chunks(out, packed(list)?, range, failed),
            Self::SortedSet(set) => {
                // Seek once per range, preserving the member order of ties.
                for (member, score) in set.ranks(range.start, range.end) {
                    if n.is_multiple_of(2048) {
                        check(failed)?;
                    }
                    write_scored_member(out, &member, score)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }
}

/// A shard worker that finishes early can encode whole keys while its
/// peers still walk their shards. Keep larger keys for range splitting.
/// The worker owns its stream and holds no shard lock.
pub(super) fn start_ready(
    pending: &mut [Pending],
    (spill, slot, stream): (&Spill, usize, &mut SpillStream),
    scanning: &AtomicUsize,
    failed: &AtomicBool,
    counted: &mut crate::memory_use::NotCounted,
) -> io::Result<()> {
    for item in pending {
        if scanning.load(Ordering::Relaxed) == 0 {
            break;
        }
        check(failed)?;
        let Some(guard) = acquire(item, false)? else {
            break;
        };
        // Only take keys that can use at most two ranges. A longer
        // single-worker run here could delay the rest of the batch.
        if guard.len() / guard.min_per_worker() > 2 {
            continue;
        }
        let mut out = SpillingBuf::new(Some((spill, slot, stream)));
        let key = (item.entry.key(), item.entry.blessed());
        let n = guard.encode(&mut out, key, true, 0..guard.extent()?, failed)?;
        if n != guard.len() {
            return Err(io::Error::other("incomplete collection capture"));
        }
        let (part, held) = out.finish()?;
        counted.absorb(held);
        drop(guard);
        item.ready = Some(part);
    }
    Ok(())
}

fn batch(
    items: &[&Pending],
    spill: &Spill,
    streams: &mut [SpillStream],
    times: &mut Vec<Duration>,
    counted: &mut crate::memory_use::NotCounted,
    failed: &AtomicBool,
) -> io::Result<Vec<EncodedPart>> {
    let mut guards = Vec::new();
    for item in items.iter().take(streams.len()) {
        let Some(guard) = acquire(item, guards.is_empty())? else {
            break;
        };
        guards.push(guard);
    }
    let mut widths = vec![1usize; guards.len()];
    // Every active range can also keep a spill writer busy.
    let mut limit = streams.len().div_ceil(2).max(2);
    // For a lone hash with at least two groups of work per range,
    // lend one more slot to the table walk while leaving room for I/O.
    if limit + 1 < streams.len()
        && let [Guard::Hash(h)] = guards.as_slice()
        && h.len() / (limit + 1) >= 2 * FIELDS_PER_WORKER
    {
        limit += 1;
    }
    for _ in guards.len()..limit {
        let Some(i) = (0..guards.len())
            .filter(|&i| guards[i].len() / (widths[i] + 1) >= guards[i].min_per_worker())
            .max_by_key(|&i| guards[i].len().div_ceil(widths[i]))
        else {
            break;
        };
        widths[i] += 1;
    }
    let mut jobs = Vec::with_capacity(streams.len());
    for (i, &workers) in widths.iter().enumerate() {
        let guard = &guards[i];
        let extent = guard.extent()?;
        let mut start = 0;
        for j in 1..=workers {
            let edge = |n: usize| n / workers * j + n % workers * j / workers;
            // Edits can leave many partial chunks at one end. Aim for
            // equal item counts, rounding each cut to a whole chunk.
            let end = if j == workers {
                extent
            } else if let Guard::List(list) = guard {
                packed(list)?.nearest_chunk_boundary(edge(list.len()))
            } else {
                edge(extent)
            };
            jobs.push((i, j == 1, start..end));
            start = end;
        }
    }
    if times.len() < jobs.len() {
        times.resize(jobs.len(), Duration::ZERO);
    }
    let results = std::thread::scope(|scope| {
        let handles: Vec<_> = streams
            .iter_mut()
            .zip(jobs)
            .enumerate()
            .map(|(slot, (stream, (i, first, range)))| {
                let guard = &guards[i];
                let key = (items[i].entry.key(), items[i].entry.blessed());
                scope.spawn_released(move || {
                    let started = Instant::now();
                    let mut out = SpillingBuf::new(Some((spill, slot, stream)));
                    let result = guard
                        .encode(&mut out, key, first, range, failed)
                        .and_then(|n| {
                            let (encoded, held) = out.finish()?;
                            Ok((i, encoded, held, n, started.elapsed()))
                        });
                    if result.is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                    result
                })
            })
            .collect();
        join_capture_workers(handles, failed)
    })?;
    let mut written = vec![0; guards.len()];
    let mut parts: Vec<_> = guards.iter().map(|_| EncodedPart::default()).collect();
    for (slot, (i, encoded, held, n, elapsed)) in results.into_iter().enumerate() {
        times[slot] += elapsed;
        written[i] += n;
        counted.absorb(held);
        parts[i].pieces.extend(encoded.pieces);
    }
    if written.iter().zip(&guards).any(|(&n, g)| n != g.len()) {
        return Err(io::Error::other("incomplete collection capture"));
    }
    Ok(parts)
}

/// Splice piece descriptors in shard and range order. The bytes stay in
/// their original buffers or at their original file offsets.
pub(super) fn finish(
    pending: Vec<(usize, Vec<Pending>)>,
    encoded: &mut [EncodedPart],
    spill: &Spill,
    streams: &mut [SpillStream],
    times: &mut Vec<Duration>,
    counted: &mut crate::memory_use::NotCounted,
    failed: &AtomicBool,
) -> io::Result<()> {
    debug_assert!(!streams.is_empty());
    let items: Vec<_> = pending
        .iter()
        .flat_map(|(_, entries)| entries)
        .filter(|item| item.ready.is_none())
        .collect();
    let mut parts = Vec::with_capacity(items.len());
    while parts.len() < items.len() {
        parts.extend(batch(
            &items[parts.len()..],
            spill,
            streams,
            times,
            counted,
            failed,
        )?);
    }
    let mut outputs = parts.into_iter();
    for (slot, entries) in pending {
        let pieces = &mut encoded[slot].pieces;
        let mut original = std::mem::take(pieces).into_iter();
        let mut last = 0;
        for item in entries {
            pieces.extend(original.by_ref().take(item.at - last));
            last = item.at;
            let part = item
                .ready
                .or_else(|| outputs.next())
                .expect("one part per collection");
            pieces.extend(part.pieces);
        }
        pieces.extend(original);
    }
    Ok(())
}

/// Check room for a complete pair once. A pair crossing a part boundary
/// uses the ordinary writer, which may spill or keep a buffer in memory.
#[inline(always)]
fn write_saved_pair(out: &mut SpillingBuf<'_>, field: &[u8], value: &[u8]) -> io::Result<()> {
    let name = crate::hash_fields::saved_name(field);
    let buf = &mut out.current;
    if name.len().saturating_add(value.len()).saturating_add(8) <= buf.capacity() - buf.len() {
        buf.extend_from_slice(&(name.len() as u32).to_le_bytes());
        buf.extend_from_slice(&name);
        buf.extend_from_slice(&(value.len() as u32).to_le_bytes());
        buf.extend_from_slice(value);
        Ok(())
    } else {
        write_bytes(out, &name)?;
        write_bytes(out, value)
    }
}

#[cfg(test)]
impl Pending {
    pub(super) fn is_ready(&self) -> bool {
        self.ready.is_some()
    }
}
