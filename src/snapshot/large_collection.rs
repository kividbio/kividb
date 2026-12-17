//! One worker and spill budget for hashes and sorted sets. With the write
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
        out.write_all(&[TAG_SORTEDSET])?;
        return write_sorted_set(out, set);
    }
    defer(entry, out, pending)
}

pub(super) fn hash(
    entry: &store::EntryView<'_>,
    fields: &HashFields,
    out: &mut SpillingBuf<'_>,
    pending: &mut Vec<Pending>,
) -> io::Result<()> {
    let Some(table) = fields.table() else {
        write_key(out, entry.key())?;
        out.write_all(&[TAG_HASH])?;
        return write_hash_fields(out, fields);
    };
    if fields.len() >= 2 * FIELDS_PER_WORKER {
        return defer(entry, out, pending);
    }
    write_key(out, entry.key())?;
    out.write_all(&[TAG_HASH])?;
    out.write_all(&(fields.len() as u32).to_le_bytes())?;
    table.try_for_each_field_range(0..table.snapshot_groups(), |field, value| {
        write_saved_pair(out, field, value)
    })
}

enum Guard<'a> {
    Hash(RwLockReadGuard<'a, HashFields>),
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

impl Guard<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Hash(h) => h.len(),
            Self::SortedSet(z) => z.len(),
        }
    }

    fn min_per_worker(&self) -> usize {
        match self {
            Self::Hash(_) => FIELDS_PER_WORKER,
            Self::SortedSet(_) => MEMBERS_PER_WORKER,
        }
    }

    fn extent(&self) -> io::Result<usize> {
        match self {
            Self::Hash(h) => h
                .table()
                .map(|t| t.snapshot_groups())
                .ok_or_else(|| io::Error::other("expected a held hash table")),
            Self::SortedSet(z) => Ok(z.len()),
        }
    }

    fn encode(
        &self,
        out: &mut SpillingBuf<'_>,
        key: &[u8],
        range: Range<usize>,
        failed: &AtomicBool,
    ) -> io::Result<usize> {
        check(failed)?;
        if range.start == 0 {
            write_key(out, key)?;
            let tag = match self {
                Self::Hash(_) => TAG_HASH,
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
/// The worker owns its stream and no longer holds a shard lock.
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
        let n = guard.encode(&mut out, item.entry.key(), 0..guard.extent()?, failed)?;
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
        let extent = guards[i].extent()?;
        let edge = |j| extent / workers * j + extent % workers * j / workers;
        for j in 0..workers {
            jobs.push((i, edge(j)..edge(j + 1)));
        }
    }
    if times.len() < jobs.len() {
        times.resize(jobs.len(), Duration::ZERO);
    }
    let results: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = streams
            .iter_mut()
            .zip(jobs)
            .enumerate()
            .map(|(slot, (stream, (i, range)))| {
                let guard = &guards[i];
                let key = items[i].entry.key();
                scope.spawn_released(move || {
                    let started = Instant::now();
                    let mut out = SpillingBuf::new(Some((spill, slot, stream)));
                    let result = guard.encode(&mut out, key, range, failed).and_then(|n| {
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
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    failed.store(true, Ordering::Relaxed);
                    Err(io::Error::other("collection capture worker panicked"))
                })
            })
            .collect()
    });
    let mut written = vec![0; guards.len()];
    let mut parts: Vec<_> = guards.iter().map(|_| EncodedPart::default()).collect();
    let mut error: Option<io::Error> = None;
    for (slot, result) in results.into_iter().enumerate() {
        match result {
            Ok((i, encoded, held, n, elapsed)) => {
                times[slot] += elapsed;
                written[i] += n;
                counted.absorb(held);
                parts[i].pieces.extend(encoded.pieces);
            }
            Err(e) => {
                if error
                    .as_ref()
                    .is_none_or(|first| first.kind() == io::ErrorKind::Interrupted)
                {
                    error = Some(e);
                }
            }
        }
    }
    if let Some(e) = error {
        return Err(e);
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
