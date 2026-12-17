//! Disk capture of large sorted sets. While the write gate is held, the
//! shard workers pin entries, then yield their spill streams to rank
//! workers. One read guard covers all ranks of a set and its header.

use super::*;
use std::time::{Duration, Instant};

const MEMBERS_PER_WORKER: usize = 65_536;

pub(super) struct Pending {
    at: usize,
    entry: store::EntryRef,
}

/// Keep small and packed sorted sets on the shard worker. A deferred entry
/// starts at a piece boundary, so assembling it never copies its bytes.
pub(super) fn capture(
    entry: &store::EntryView<'_>,
    set: &SortedSetInner,
    out: &mut SpillingBuf<'_>,
    pending: &mut Vec<Pending>,
) -> io::Result<()> {
    if set.len() < 2 * MEMBERS_PER_WORKER || set.is_packed() {
        write_key(out, entry.key())?;
        if entry.blessed() {
            out.write_all(&[TAG_BLESSED])?;
        }
        out.write_all(&[TAG_SORTEDSET])?;
        return write_sorted_set(out, set);
    }
    if !out.current.is_empty() {
        out.ship()?;
    }
    pending.push(Pending {
        at: out.pieces.len(),
        entry: entry.hold(),
    });
    Ok(())
}

/// Encode at most one sorted set per slot, lending spare slots to the largest
/// remaining ranges. Only the first lock can block. A contended set
/// starts the next batch after all current read guards are dropped.
fn batch(
    zsets: &[&Pending],
    spill: &Spill,
    streams: &mut [SpillStream],
    times: &mut Vec<Duration>,
    counted: &mut crate::memory_use::NotCounted,
) -> io::Result<Vec<EncodedPart>> {
    let mut guards = Vec::new();
    for pending in zsets.iter().take(streams.len()) {
        let ValueRef::SortedSet(set) = pending.entry.value() else {
            return Err(io::Error::other("expected a held sorted set"));
        };
        let guard = if guards.is_empty() {
            set.read()
        } else if let Some(guard) = set.try_read() {
            guard
        } else {
            break;
        };
        guards.push(guard);
    }
    let mut widths = vec![1usize; guards.len()];
    // Every active range can also keep a spill writer busy. Use a spare
    // slot for a second range only when there is room for the writer too.
    let limit = streams.len().div_ceil(2).max(2);
    for _ in guards.len()..limit {
        let Some(i) = (0..guards.len())
            .filter(|&i| guards[i].len() / (widths[i] + 1) >= MEMBERS_PER_WORKER)
            .max_by_key(|&i| guards[i].len().div_ceil(widths[i]))
        else {
            break;
        };
        widths[i] += 1;
    }
    let mut jobs = Vec::with_capacity(streams.len());
    for (i, &workers) in widths.iter().enumerate() {
        let members = guards[i].len();
        let edge = |j| members / workers * j + members % workers * j / workers;
        for j in 0..workers {
            jobs.push((i, j == 0, edge(j)..edge(j + 1)));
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
            .map(|(slot, (stream, (i, first, range)))| {
                let set = &*guards[i];
                let key = zsets[i].entry.key();
                let blessed = zsets[i].entry.blessed();
                scope.spawn_released(move || {
                    let started = Instant::now();
                    let mut out = SpillingBuf::new(Some((spill, slot, stream)));
                    if first {
                        write_key(&mut out, key)?;
                        if blessed {
                            out.write_all(&[TAG_BLESSED])?;
                        }
                        out.write_all(&[TAG_SORTEDSET])?;
                        out.write_all(&(set.len() as u32).to_le_bytes())?;
                    }
                    // Ranks partition the total (score, member) order,
                    // including ties across a boundary. Seek once per range.
                    let mut n = 0;
                    for (member, score) in set.ranks(range.start, range.end) {
                        write_scored_member(&mut out, &member, score)?;
                        n += 1;
                    }
                    let (encoded, held) = out.finish()?;
                    Ok((i, encoded, held, n, started.elapsed()))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("sorted set capture worker panicked")))
            })
            .collect()
    });
    let mut written = vec![0; guards.len()];
    let mut parts: Vec<_> = guards.iter().map(|_| EncodedPart::default()).collect();
    for (slot, result) in results.into_iter().enumerate() {
        let (i, encoded, held, n, elapsed) = result?;
        times[slot] += elapsed;
        written[i] += n;
        counted.absorb(held);
        parts[i].pieces.extend(encoded.pieces);
    }
    if written.iter().zip(&guards).any(|(&n, set)| n != set.len()) {
        return Err(io::Error::other("incomplete sorted set capture"));
    }
    Ok(parts)
}

/// Append the resulting piece descriptors in shard and rank order. The
/// bytes stay in their original buffers or at their original file offsets.
pub(super) fn finish(
    pending: Vec<(usize, Vec<Pending>)>,
    encoded: &mut [EncodedPart],
    spill: &Spill,
    streams: &mut [SpillStream],
    times: &mut Vec<Duration>,
    counted: &mut crate::memory_use::NotCounted,
) -> io::Result<()> {
    let zsets: Vec<_> = pending.iter().flat_map(|(_, zsets)| zsets).collect();
    let mut parts = Vec::with_capacity(zsets.len());
    while parts.len() < zsets.len() {
        parts.extend(batch(
            &zsets[parts.len()..],
            spill,
            streams,
            times,
            counted,
        )?);
    }
    let mut outputs = parts.into_iter();
    for (slot, entries) in pending {
        let pieces = &mut encoded[slot].pieces;
        let mut original = std::mem::take(pieces).into_iter();
        let mut last = 0;
        for zset in entries {
            pieces.extend(original.by_ref().take(zset.at - last));
            last = zset.at;
            pieces.extend(
                outputs
                    .next()
                    .expect("one part per pending sorted set")
                    .pieces,
            );
        }
        pieces.extend(original);
    }
    Ok(())
}
