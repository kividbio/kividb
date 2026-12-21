//! Stream machinery shared by several stream commands:
//!
//! * idempotent production — `XADD … IDMP / IDMPAUTO` and `XCFGSET` (Redis 8.6)
//! * the cumulative reply caps `MAXCOUNT` / `MAXSIZE` of `XREAD` and
//!   `XREADGROUP` (Redis 8.10)
//! * trimming with the `KEEPREF` / `DELREF` / `ACKED` reference policies
//!   (Redis 8.2), for `XADD` and `XTRIM`
//! * the replication form of consumer-group deliveries

use crate::types::{ConsumerGroup, IdmpRecord, NodeFill, StreamId, StreamInner};
use std::sync::Arc;

/// One field of a stream entry and its value.
type Field<'a> = (&'a [u8], &'a [u8]);

// ── Idempotent production ────────────────────────────────────────────────────

pub(super) const IDMP_DURATION_RANGE: std::ops::RangeInclusive<u64> = 1..=86_400;
pub(super) const IDMP_MAXSIZE_RANGE: std::ops::RangeInclusive<u64> = 1..=10_000;

/// The idempotency request carried by one `XADD`.
pub(crate) enum IdmpArg<'a> {
    /// `IDMP producer-id idempotent-id`
    Explicit { producer: &'a [u8], iid: &'a [u8] },
    /// `IDMPAUTO producer-id` — the idempotent ID is derived from the entry's
    /// content, so a retry of the same message is recognised without the
    /// producer having to number its messages.
    Auto { producer: &'a [u8] },
}

impl IdmpArg<'_> {
    pub fn producer(&self) -> &[u8] {
        match self {
            IdmpArg::Explicit { producer, .. } | IdmpArg::Auto { producer } => producer,
        }
    }

    /// The idempotent ID this request stands for.
    pub fn iid(&self, fields: &[Field]) -> Arc<[u8]> {
        match self {
            IdmpArg::Explicit { iid, .. } => Arc::from(*iid),
            IdmpArg::Auto { .. } => content_iid(fields),
        }
    }
}

/// A 128-bit digest of an entry's fields and values, in order. Each string is
/// length-prefixed so `("ab","c")` and `("a","bc")` cannot collide by
/// concatenation.
/// Redis 8.10's `createIdempotencyHash`: each field-value pair hashed with
/// XXH3-128 (field, its length, value), the pair hashes combined by sum and
/// xor so their order does not matter. The same content gives the ID Redis
/// gives it.
fn content_iid(fields: &[Field]) -> Arc<[u8]> {
    let (mut sum_lo, mut sum_hi, mut xor_lo, mut xor_hi) = (0u64, 0u64, 0u64, 0u64);
    for (field, value) in fields {
        let mut hasher = xxhash_rust::xxh3::Xxh3::new();
        hasher.update(field);
        hasher.update(&(field.len() as i64).to_le_bytes());
        hasher.update(value);
        let pair = hasher.digest128();
        let (lo, hi) = (pair as u64, (pair >> 64) as u64);
        sum_lo = sum_lo.wrapping_add(lo);
        sum_hi = sum_hi.wrapping_add(hi);
        xor_lo ^= lo;
        xor_hi ^= hi;
    }
    let lo = sum_lo ^ xor_hi.rotate_left(1);
    let hi = sum_hi ^ xor_lo.rotate_left(1);
    let mut iid = [0u8; 16];
    iid[..8].copy_from_slice(&lo.to_le_bytes());
    iid[8..].copy_from_slice(&hi.to_le_bytes());
    Arc::from(&iid[..])
}

/// `stream-idmp-duration` and `stream-idmp-maxsize` as `CONFIG SET` left
/// them; 0 until it has, and then the configured value holds.
pub(crate) static IDMP_DEFAULT_DURATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(crate) static IDMP_DEFAULT_MAXSIZE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// The server's IDMP defaults: what `CONFIG SET` set, or else the config.
pub(crate) fn idmp_defaults(config: &crate::config::Config) -> (u64, u64) {
    let get = |set: &std::sync::atomic::AtomicU64, configured: u64| match set
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        0 => configured,
        n => n,
    };
    (
        get(&IDMP_DEFAULT_DURATION, config.stream_idmp_duration),
        get(&IDMP_DEFAULT_MAXSIZE, config.stream_idmp_maxsize),
    )
}

/// Effective retention settings for `stream`: its own `XCFGSET` values where
/// set, otherwise the server defaults (`stream-idmp-duration`,
/// `stream-idmp-maxsize`), clamped to the documented ranges.
fn idmp_limits(stream: &StreamInner, default_duration: u64, default_maxsize: u64) -> (u64, usize) {
    let duration = stream
        .idmp
        .duration_secs
        .unwrap_or(default_duration)
        .clamp(*IDMP_DURATION_RANGE.start(), *IDMP_DURATION_RANGE.end());
    let maxsize = stream
        .idmp
        .maxsize
        .unwrap_or(default_maxsize)
        .clamp(*IDMP_MAXSIZE_RANGE.start(), *IDMP_MAXSIZE_RANGE.end());
    (duration, maxsize as usize)
}

/// Forget `producer`'s idempotent IDs that have outlived the retention period.
fn idmp_expire(stream: &mut StreamInner, producer: &[u8], now_ms: u64, duration_secs: u64) {
    let Some(state) = stream.idmp.producers.get_mut(producer) else {
        return;
    };
    let horizon = now_ms.saturating_sub(duration_secs.saturating_mul(1000));
    while state.order.front().is_some_and(|r| r.added_ms < horizon) {
        if let Some(old) = state.order.pop_front() {
            state.by_iid.remove(&old.iid);
        }
    }
    if state.order.is_empty() {
        stream.idmp.producers.remove(producer);
    }
}

/// The entry already produced for `(producer, iid)`, if it is still
/// remembered. Counts the duplicate.
pub(super) fn idmp_lookup(
    stream: &mut StreamInner,
    producer: &[u8],
    iid: &[u8],
    now_ms: u64,
    defaults: (u64, u64),
) -> Option<StreamId> {
    let (duration, _) = idmp_limits(stream, defaults.0, defaults.1);
    idmp_expire(stream, producer, now_ms, duration);
    let found = stream
        .idmp
        .producers
        .get(producer)?
        .by_iid
        .get(iid)
        .cloned()?;
    stream.idmp.iids_duplicates += 1;
    Some(found)
}

/// Whether an `XADD … IDMP` a replica or an AOF replay applies with the ID
/// `id` is a duplicate its master found: `(producer, iid)` already produced
/// that very entry. Counted as the master counted it (#655). A new entry
/// cannot be one: its ID is past the stream's last ID.
pub(super) fn idmp_applied_duplicate(
    stream: &mut StreamInner,
    producer: &[u8],
    iid: &[u8],
    id: &StreamId,
) -> bool {
    let known = *id <= stream.last_id
        && stream
            .idmp
            .producers
            .get(producer)
            .and_then(|p| p.by_iid.get(iid))
            .is_some_and(|recorded| recorded == id);
    if known {
        stream.idmp.iids_duplicates += 1;
    }
    known
}

/// Remember that `(producer, iid)` produced `entry_id`.
pub(super) fn idmp_record(
    stream: &mut StreamInner,
    producer: &[u8],
    iid: Arc<[u8]>,
    entry_id: StreamId,
    now_ms: u64,
    defaults: (u64, u64),
) {
    let (_, maxsize) = idmp_limits(stream, defaults.0, defaults.1);
    let state = stream
        .idmp
        .producers
        .entry(Arc::from(producer))
        .or_default();
    if state
        .by_iid
        .insert(Arc::clone(&iid), entry_id.clone())
        .is_some()
    {
        // Re-recorded (a replica applying its master's stream): keep one
        // record per iid.
        state.order.retain(|r| r.iid != iid);
    }
    state.order.push_back(IdmpRecord {
        iid,
        entry_id,
        added_ms: now_ms,
    });
    // At capacity the oldest IDs go, however recent.
    while state.order.len() > maxsize {
        if let Some(old) = state.order.pop_front() {
            state.by_iid.remove(&old.iid);
        }
    }
    stream.idmp.iids_added += 1;
}

/// `(producers tracked, idempotent IDs tracked)` for `XINFO STREAM`.
/// Producers and idempotent IDs `XINFO STREAM` reports as tracked: those
/// still within the retention period. Redis drops the others in the
/// background; here they go at the next lookup, and are not counted
/// meanwhile.
pub(super) fn idmp_tracked(stream: &StreamInner, defaults: (u64, u64), now: u64) -> (usize, usize) {
    let (duration, _) = idmp_limits(stream, defaults.0, defaults.1);
    let horizon = now.saturating_sub(duration.saturating_mul(1000));
    let live =
        |p: &crate::types::ProducerIdmp| p.order.iter().filter(|r| r.added_ms >= horizon).count();
    let counts: Vec<usize> = stream.idmp.producers.values().map(live).collect();
    (
        counts.iter().filter(|n| **n > 0).count(),
        counts.iter().sum(),
    )
}

/// The value of an `XCFGSET` option, as Redis's `getLongLongFromObject`
/// reads it: no sign but `-`, no leading zeros, no spaces.
pub(super) fn strict_integer(raw: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(raw).ok()?;
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
        // `-0` is not how Redis writes zero.
        || (s.starts_with('-') && digits == "0")
    {
        return None;
    }
    s.parse().ok()
}

/// A pending entry whose `delivered_at` is below this was released by
/// `XNACK`, not delivered at that time: no real time in milliseconds is
/// this small.
pub(crate) const NACKED_BELOW: u64 = 1 << 40;

/// The `delivered_at` an entry `XNACK` releases is given: the next of an
/// increasing count, so that released entries are claimed in the order they
/// were released (a re-NACKed one goes to the back, as in Redis's NACK zone),
/// all before anything that was delivered.
pub(super) fn nack_time() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % NACKED_BELOW
}

/// The retention settings `XINFO STREAM` reports.
pub(super) fn idmp_settings(stream: &StreamInner, defaults: (u64, u64)) -> (u64, usize) {
    idmp_limits(stream, defaults.0, defaults.1)
}

// ── Cumulative reply caps ────────────────────────────────────────────────────

/// `MAXCOUNT` / `MAXSIZE`: one budget for the whole reply, across every stream
/// the command names. `COUNT` stays a per-stream limit and is not handled here.
pub(super) struct ReadBudget {
    max_count: usize,
    max_size: Option<usize>,
    emitted: usize,
    bytes: usize,
}

impl ReadBudget {
    pub fn new(max_count: Option<usize>, max_size: Option<usize>) -> Self {
        Self {
            max_count: max_count.unwrap_or(usize::MAX),
            max_size,
            emitted: 0,
            bytes: 0,
        }
    }

    /// Nothing more may be sent.
    pub fn exhausted(&self) -> bool {
        self.emitted >= self.max_count
    }

    /// Whether an entry that encodes to `len` bytes may be sent — and if so,
    /// charge it. The size cap is not applied to the first entry, so a single
    /// entry larger than `MAXSIZE` is returned rather than nothing. Once an
    /// entry has been refused the budget is closed: later, smaller entries
    /// must not overtake it.
    pub fn admit(&mut self, len: usize) -> bool {
        if self.exhausted() {
            return false;
        }
        if let Some(max) = self.max_size
            && self.emitted > 0
            && self.bytes.saturating_add(len) > max
        {
            self.max_count = self.emitted;
            return false;
        }
        self.emitted += 1;
        self.bytes = self.bytes.saturating_add(len);
        true
    }
}

/// Parsed `MAXCOUNT` / `MAXSIZE` arguments, validated against `COUNT`.
#[derive(Default, Clone, Copy)]
pub(super) struct ReadCaps {
    pub max_count: Option<usize>,
    pub max_size: Option<usize>,
}

impl ReadCaps {
    pub fn budget(&self) -> ReadBudget {
        ReadBudget::new(self.max_count, self.max_size)
    }

    /// Parse the value of `MAXCOUNT` or `MAXSIZE`: a positive integer.
    pub fn parse_positive(
        option: &str,
        arg: Option<&&[u8]>,
        stream: bool,
    ) -> Result<usize, String> {
        // Not a number at all is Redis's integer error; a number that is not
        // positive is this one.
        let n = arg
            .and_then(|b| crate::commands::helpers::integer_arg(b, stream))
            .ok_or_else(|| "ERR value is not an integer or out of range".to_string())?;
        usize::try_from(n)
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("ERR {option} must be a positive integer"))
    }

    /// `MAXCOUNT` is a cumulative cap over the per-stream `COUNT`, so it
    /// cannot be the smaller of the two.
    pub fn check_against_count(&self, count: Option<usize>) -> Result<(), String> {
        match (self.max_count, count) {
            (Some(max), Some(count)) if max < count => {
                Err("ERR MAXCOUNT must be greater than or equal to COUNT".to_string())
            }
            _ => Ok(()),
        }
    }
}

// ── Trimming ─────────────────────────────────────────────────────────────────

/// What trimming does about consumer groups that still reference an entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TrimRefs {
    /// Remove the entry; leave any pending-list references to it in place.
    #[default]
    KeepRef,
    /// Remove the entry and every pending-list reference to it.
    DelRef,
    /// Remove the entry only once every group has read and acknowledged it.
    Acked,
}

impl TrimRefs {
    pub fn parse(arg: &[u8]) -> Option<Self> {
        if arg.eq_ignore_ascii_case(b"KEEPREF") {
            Some(TrimRefs::KeepRef)
        } else if arg.eq_ignore_ascii_case(b"DELREF") {
            Some(TrimRefs::DelRef)
        } else if arg.eq_ignore_ascii_case(b"ACKED") {
            Some(TrimRefs::Acked)
        } else {
            None
        }
    }
}

/// How far to trim.
pub(crate) enum TrimTo {
    /// Keep at most this many entries (the newest).
    MaxLen(u64),
    /// Remove entries with an ID below this one.
    MinId(StreamId),
}

/// Every group has been delivered `id` and none still has it pending.
pub(super) fn acked_by_all_groups(stream: &StreamInner, id: &StreamId) -> bool {
    stream
        .groups
        .values()
        .all(|g| *id <= g.last_id && !g.pel.contains_key(id))
}

/// Parse `[KEEPREF | DELREF | ACKED] IDS numids id [id ...]`, the tail of
/// `XDELEX` and `XACKDEL`. The policy may come before or after the IDS block.
///
/// `legacy_ids` accepts the bare `id [id ...]` form `XACKDEL` took before it
/// followed Redis's syntax.
pub(super) fn parse_policy_and_ids(
    args: &[&[u8]],
    legacy_ids: bool,
    stream: bool,
) -> Result<(TrimRefs, Vec<StreamId>), Vec<u8>> {
    use crate::resp::write::resp_error;
    let parse_id = |raw: &&[u8]| {
        std::str::from_utf8(raw)
            .ok()
            .and_then(StreamId::parse)
            .ok_or_else(|| resp_error("ERR Invalid stream ID specified as stream command argument"))
    };

    let mut policy: Option<TrimRefs> = None;
    let mut ids: Option<Vec<StreamId>> = None;
    let mut i = 0;
    while i < args.len() {
        if let Some(refs) = TrimRefs::parse(args[i]).or_else(|| {
            // `REF` is what KiviDB called ACKED before Redis named it.
            args[i]
                .eq_ignore_ascii_case(b"REF")
                .then_some(TrimRefs::Acked)
        }) {
            if policy.replace(refs).is_some() {
                return Err(resp_error("ERR syntax error"));
            }
            i += 1;
        } else if args[i].eq_ignore_ascii_case(b"IDS") {
            let numids: usize = args
                .get(i + 1)
                .and_then(|n| crate::commands::helpers::integer_arg(n, stream))
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| resp_error("ERR Number of IDs must be a positive integer"))?;
            let Some(raw) = args.get(i + 2..(i + 2).saturating_add(numids)) else {
                return Err(resp_error(
                    "ERR The `numids` parameter must match the number of arguments",
                ));
            };
            if ids.is_some() {
                return Err(resp_error("ERR syntax error"));
            }
            // All of them before anything is touched: a malformed ID rejects
            // the whole command.
            ids = Some(raw.iter().map(parse_id).collect::<Result<_, _>>()?);
            i += 2 + numids;
        } else if legacy_ids && policy.is_none() && ids.is_none() && i == 0 {
            ids = Some(args.iter().map(parse_id).collect::<Result<_, _>>()?);
            break;
        } else {
            return Err(resp_error("ERR syntax error"));
        }
    }
    match ids {
        Some(ids) => Ok((policy.unwrap_or_default(), ids)),
        None => Err(resp_error("ERR syntax error")),
    }
}

/// Remove `id` from the stream under `refs`, for a command that deletes
/// entries by ID. False if the policy is `ACKED` and some group has yet to
/// read or acknowledge the entry: it stays.
pub(super) fn delete_entry(stream: &mut StreamInner, id: &StreamId, refs: TrimRefs) -> bool {
    if refs == TrimRefs::Acked && !acked_by_all_groups(stream, id) {
        return false;
    }
    if stream.entries.remove(id) && *id > stream.max_deleted_id {
        stream.max_deleted_id = id.clone();
    }
    if refs == TrimRefs::DelRef {
        for group in stream.groups.values_mut() {
            group.pel.remove(id);
        }
    }
    true
}

/// Trim `stream` from its oldest entry forward. Returns the number removed.
///
/// Under `ACKED` an entry some group still needs stays, and the trim goes on
/// past it to the next, as Redis's `streamTrim` does.
pub(super) fn trim_stream(stream: &mut StreamInner, to: &TrimTo, refs: TrimRefs) -> usize {
    trim_walk(stream, to, refs, 0)
}

/// [`trim_stream`], removing at most `limit` entries (zero for no limit).
fn trim_walk(stream: &mut StreamInner, to: &TrimTo, refs: TrimRefs, limit: u64) -> usize {
    use std::ops::Bound::{Excluded, Unbounded};
    let mut removed = 0usize;
    // The last entry passed over, which the walk goes on after.
    let mut kept: Option<StreamId> = None;
    while limit == 0 || (removed as u64) < limit {
        let next = match &kept {
            None => stream.entries.first_id(),
            Some(after) => stream
                .entries
                .range((Excluded(after), Unbounded))
                .next()
                .map(|(id, _)| id),
        };
        let Some(id) = next else {
            break;
        };
        let over = match to {
            TrimTo::MaxLen(max) => stream.entries.len() as u64 > *max,
            TrimTo::MinId(min) => id < *min,
        };
        if !over {
            break;
        }
        if refs == TrimRefs::Acked && !acked_by_all_groups(stream, &id) {
            kept = Some(id);
            continue;
        }
        // `max_deleted_id` is not moved: it marks where `XDEL` and the like
        // deleted an entry, which is what makes a group's count of what it
        // has read uncertain. Redis's trim does not move it either. See
        // `Shape`.
        stream.entries.remove(&id);
        if refs == TrimRefs::DelRef {
            for g in stream.groups.values_mut() {
                g.pel.remove(&id);
            }
        }
        removed += 1;
    }
    removed
}

/// `stream-node-max-entries`: how many entries Redis keeps in one node of a
/// stream. Here it only decides what `~` trims.
pub(crate) static NODE_MAX_ENTRIES: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(100);

/// `stream-node-max-bytes`: how large Redis lets one node of a stream grow
/// (0 for no limit). With entries of a few hundred bytes — BullMQ's events,
/// say — this, not `stream-node-max-entries`, is what ends a node, and so
/// what `~` trims: a node of 4096 bytes holds about 15 of them.
pub(crate) static NODE_MAX_BYTES: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(4096);

/// Record an entry about to be added to `stream` in the nodes Redis would
/// have: it opens a new node if the newest is full by
/// `stream-node-max-entries` or would pass `stream-node-max-bytes`. Called
/// before the entry is inserted and `entries_added` counts it.
pub(crate) fn record_append(stream: &mut StreamInner, fields: &[Field]) {
    use std::hash::{Hash, Hasher};
    let max_entries = Approx::new(None).node;
    let max_bytes = NODE_MAX_BYTES
        .load(std::sync::atomic::Ordering::Relaxed)
        .max(0) as u64;
    let mut names = std::collections::hash_map::DefaultHasher::new();
    for (field, _) in fields {
        field.hash(&mut names);
    }
    let names = names.finish();
    // A listpack entry costs its length and a couple of bytes of header; an
    // entry also has its ID, flags and count (Redis's t_stream.c layout).
    let values: u64 = fields.iter().map(|(_, v)| v.len() as u64 + 2).sum();
    let field_names: u64 = fields.iter().map(|(f, _)| f.len() as u64 + 2).sum();
    let fill = stream.node_fill;
    let size = |same_names: bool| 6 + values + if same_names { 0 } else { field_names + 1 };
    let new_node = stream.entries.is_empty()
        || fill.entries == 0
        || fill.entries >= max_entries
        || (max_bytes != 0 && fill.bytes + size(names == fill.fields) >= max_bytes);
    if new_node {
        stream.node_starts.push_back(stream.entries_added);
        // The first entry holds the node's field names (the "master entry").
        stream.node_fill = NodeFill {
            entries: 1,
            bytes: 12 + size(false),
            fields: names,
        };
    } else {
        stream.node_fill.entries += 1;
        stream.node_fill.bytes += size(names == fill.fields);
    }
    // Starts behind the oldest entry are of nodes already trimmed away.
    let first = stream
        .entries_added
        .saturating_sub(stream.entries.len() as u64);
    while stream.node_starts.len() > 1 && stream.node_starts[1] <= first {
        stream.node_starts.pop_front();
    }
}

/// `XSETID … ENTRIESADDED n`: the count changes, and every entry stays in its node.
pub(super) fn set_entries_added(stream: &mut StreamInner, n: u64) {
    let old = std::mem::replace(&mut stream.entries_added, n);
    let len = stream.entries.len() as u64;
    let first = old.saturating_sub(len);
    let per_node = Approx::new(None).node;
    // The nodes `node_len` assumes before the first start must move too.
    let mut start = stream.node_starts.front().map_or(old, |&start| start);
    while start > first {
        start = ((start - 1) / per_node * per_node).max(first);
        stream.node_starts.push_front(start);
    }
    // No start is above `old`, so this cannot underflow.
    for start in &mut stream.node_starts {
        *start = n.saturating_sub(old - *start);
    }
    // Clamped starts were all behind the oldest entry; only the last one matters.
    let first = n.saturating_sub(len);
    while stream.node_starts.len() > 1 && stream.node_starts[1] <= first {
        stream.node_starts.pop_front();
    }
}

/// How many entries are left in the node that holds the entry with ordinal
/// `first`, out of `len` from there on.
fn node_len(stream: &StreamInner, first: u64, len: u64, per_node: u64) -> u64 {
    // Nodes from before any were recorded (a stream loaded from disk) are
    // taken to be `stream-node-max-entries` long.
    let fixed = per_node - first % per_node;
    let starts = &stream.node_starts;
    let end = match starts.front() {
        Some(&recorded) if first >= recorded => starts
            .get(starts.partition_point(|&start| start <= first))
            .map_or(len, |&start| start - first),
        Some(&recorded) => fixed.min(recorded - first),
        None => fixed,
    };
    end.min(len)
}

/// Trimming with `~`: "about this much, whatever is cheap".
///
/// In Redis a stream is a tree of nodes of up to `stream-node-max-entries`
/// entries, and `~` removes whole nodes only — never part of one — and at
/// most `LIMIT` entries in one go. There are no such nodes here, and an
/// exact trim costs the same as an approximate one; but how much a `~` trim
/// removes is something clients can see (`XLEN` after `XADD … MAXLEN ~ n`),
/// so the same entries go as would in Redis: the stream is treated as if cut
/// into nodes of that size in the order its entries were added.
#[derive(Clone, Copy)]
pub(crate) struct Approx {
    /// The most entries to remove; zero for no limit.
    limit: u64,
    node: u64,
}

impl Approx {
    /// `limit` is `LIMIT`'s argument, if it was given.
    pub fn new(limit: Option<u64>) -> Self {
        let node = match NODE_MAX_ENTRIES.load(std::sync::atomic::Ordering::Relaxed) {
            // Zero is "no limit on entries" in Redis, where a node's size in
            // bytes then decides. Nothing here has such a size.
            n if n <= 0 => 100,
            n => n as u64,
        };
        Approx {
            limit: limit.unwrap_or_else(|| (100 * node).min(1_000_000)),
            node,
        }
    }
}

/// How many nodes `stream` comes to (see `record_append`).
pub(super) fn node_count(stream: &StreamInner) -> u64 {
    let per_node = Approx::new(None).node;
    let end = stream.entries_added;
    let first = end.saturating_sub(stream.entries.len() as u64);
    let starts = &stream.node_starts;
    let recorded = starts.front().map_or(end, |&start| start.clamp(first, end));
    // Nodes before the first recorded start are `per_node` long, as in `node_len`.
    let mut nodes = 0;
    if first < recorded {
        nodes += (recorded - 1) / per_node - first / per_node + 1;
    }
    if recorded < end {
        let after = starts.partition_point(|&start| start <= recorded);
        let inside = starts.partition_point(|&start| start < end);
        nodes += 1 + inside.saturating_sub(after) as u64;
    }
    nodes
}

/// Trim `stream` as `~` does. Returns the number of entries removed.
pub(super) fn trim_stream_approx(
    stream: &mut StreamInner,
    to: &TrimTo,
    refs: TrimRefs,
    approx: Approx,
) -> usize {
    // Whole nodes only, but for `KEEPREF`. Under `DELREF` and `ACKED` each
    // entry has its groups' references to see to, and Redis goes through a
    // node it cannot remove whole entry by entry, and on to the next: such
    // a trim is an exact one, as far as `LIMIT` lets it go.
    if refs != TrimRefs::KeepRef {
        return trim_walk(stream, to, refs, approx.limit);
    }
    let mut removed = 0u64;
    loop {
        let len = stream.entries.len() as u64;
        if len == 0 {
            break;
        }
        // What is left of the node the oldest entry is in.
        let first = stream.entries_added.saturating_sub(len);
        let node = node_len(stream, first, len, approx.node);
        if approx.limit != 0 && removed + node > approx.limit {
            break;
        }
        let whole = match to {
            TrimTo::MaxLen(max) => len - node >= *max,
            TrimTo::MinId(min) => stream
                .entries
                .nth_id(node as usize - 1)
                .is_some_and(|last| last < *min),
        };
        if !whole {
            break;
        }
        for _ in 0..node {
            if stream.entries.pop_first().is_none() {
                return removed as usize;
            }
            removed += 1;
        }
    }
    removed as usize
}

/// Rewrite the trimming arguments in `parts[from..to]` to say exactly what a
/// `~` trim did, for propagation: a replica (or the AOF, replayed) given
/// `MAXLEN ~ 1000` would decide for itself how much "about" is — by its own
/// `stream-node-max-entries` — and end up with a different stream.
///
/// Under `ACKED` the entries kept were passed over, not where the trim
/// stopped. A `MINID` is then the first entry left below it that every group
/// is done with (one the trim did not reach, for its `LIMIT`), or, with
/// none, the `MINID` given: a replica trimming exactly to that removes what
/// this did.
pub(super) fn exact_trim_args(
    parts: &mut Vec<Vec<u8>>,
    from: usize,
    to: usize,
    stream: &StreamInner,
    refs: TrimRefs,
) {
    let mut to = to.min(parts.len());
    let mut i = from;
    while i < to {
        let maxlen = parts[i].eq_ignore_ascii_case(b"MAXLEN");
        if (maxlen || parts[i].eq_ignore_ascii_case(b"MINID"))
            && i + 2 < parts.len()
            && parts[i + 1] == b"~"
        {
            parts[i + 1] = b"=".to_vec();
            if maxlen {
                parts[i + 2] = stream.entries.len().to_string().into_bytes();
            } else if refs == TrimRefs::Acked {
                let given = std::str::from_utf8(&parts[i + 2])
                    .ok()
                    .and_then(StreamId::parse);
                if let Some(given) = given
                    && let Some(first) = stream
                        .entries
                        .range(..given)
                        .map(|(id, _)| id)
                        .find(|id| acked_by_all_groups(stream, id))
                {
                    parts[i + 2] = first.to_string().into_bytes();
                }
            } else if let Some(first) = stream.entries.first_id() {
                parts[i + 2] = first.to_string().into_bytes();
            }
            i += 3;
        } else if parts[i].eq_ignore_ascii_case(b"LIMIT") && i + 1 < to {
            parts.drain(i..i + 2);
            to -= 2;
        } else {
            i += 1;
        }
    }
}

// ── Replication of consumer-group deliveries ─────────────────────────────────

/// The command a replica runs to end up with the same pending-list entry the
/// master just wrote: who owns `id`, when it was delivered, how many times.
///
/// `XREADGROUP`, `XCLAIM` and `XAUTOCLAIM` cannot be replayed as typed: which
/// entries they pick depends on the clock (idle times) and on what else has
/// been delivered, so a replica re-running them reaches a different pending
/// list. Redis propagates this same explicit form.
pub(super) fn claim_effect(
    key: &[u8],
    group: &[u8],
    consumer: &[u8],
    id: &StreamId,
    delivered_at_ms: u64,
    delivery_count: u64,
) -> Vec<Vec<u8>> {
    // Written straight into the arguments, without `format!`: this runs
    // once for every entry XREADGROUP delivers.
    use crate::resp::write::push_decimal;
    let decimal = |n: u64| {
        let mut out = Vec::with_capacity(20);
        push_decimal(&mut out, n);
        out
    };
    let mut id_arg = Vec::with_capacity(41);
    push_decimal(&mut id_arg, id.ms);
    id_arg.push(b'-');
    push_decimal(&mut id_arg, id.seq);
    vec![
        b"XCLAIM".to_vec(),
        key.to_vec(),
        group.to_vec(),
        consumer.to_vec(),
        b"0".to_vec(),
        id_arg,
        b"TIME".to_vec(),
        decimal(delivered_at_ms),
        b"RETRYCOUNT".to_vec(),
        decimal(delivery_count),
        b"FORCE".to_vec(),
        b"JUSTID".to_vec(),
    ]
}

// ── How far a group has read ──────────────────────────────────────────────────

/// What a stream looks like to the arithmetic of consumer-group lag: how
/// many entries it has and has ever had, where it starts and ends, and the
/// largest ID `XDEL` has removed.
///
/// A group's lag is `entries_added - entries_read` — as long as every entry
/// between the group's position and the end of the stream is still there.
/// An `XDEL` in that range makes the subtraction wrong by an amount nobody
/// has recorded, so the lag is then unknown (`nil`) until the group reads
/// past the hole. This is Redis's reckoning, case for case.
#[derive(Clone)]
pub(super) struct Shape {
    len: u64,
    entries_added: u64,
    /// The first entry's ID; `0-0` in an empty stream.
    first: StreamId,
    last_id: StreamId,
    max_deleted: StreamId,
}

impl Shape {
    pub fn of(stream: &StreamInner) -> Self {
        Shape {
            len: stream.entries.len() as u64,
            entries_added: stream.entries_added,
            first: stream.entries.first_id().unwrap_or_else(StreamId::min),
            last_id: stream.last_id.clone(),
            max_deleted: stream.max_deleted_id.clone(),
        }
    }

    /// Whether an entry has been deleted at or after `start`, among the
    /// entries that are left.
    fn has_tombstones_from(&self, start: &StreamId) -> bool {
        if self.len == 0 || self.max_deleted == StreamId::min() {
            return false;
        }
        // The last deletion was before everything that is left.
        if self.first > self.max_deleted {
            return false;
        }
        *start <= self.max_deleted
    }

    /// How many entries had been added when `id` was: the count a group
    /// that has read up to `id` has read. `None` when it cannot be known.
    fn counter_of(&self, id: &StreamId) -> Option<u64> {
        if self.entries_added == 0 {
            return Some(0);
        }
        if self.len == 0 && *id <= self.last_id {
            return Some(self.entries_added);
        }
        match id.cmp(&self.last_id) {
            std::cmp::Ordering::Equal => return Some(self.entries_added),
            std::cmp::Ordering::Greater => return None,
            std::cmp::Ordering::Less => {}
        }
        if self.max_deleted == StreamId::min() || self.max_deleted < self.first {
            // Nothing has been deleted from among what is left.
            match id.cmp(&self.first) {
                std::cmp::Ordering::Less => return Some(self.entries_added - self.len),
                std::cmp::Ordering::Equal => return Some(self.entries_added - self.len + 1),
                std::cmp::Ordering::Greater => {}
            }
        }
        None
    }

    /// The number of entries `group` has yet to be delivered, if it can be
    /// told.
    pub fn lag(&self, group: &ConsumerGroup) -> Option<u64> {
        if self.entries_added == 0 || self.len == 0 {
            return Some(0);
        }
        // The group and the last deletion are both behind everything that
        // is left: all of it is still to come.
        if group.last_id < self.first && self.max_deleted < self.first {
            return Some(self.len);
        }
        if group.entries_read != ConsumerGroup::NO_COUNT
            && !self.has_tombstones_from(&group.last_id)
        {
            return Some(self.entries_added.saturating_sub(group.entries_read));
        }
        self.counter_of(&group.last_id)
            .map(|read| self.entries_added.saturating_sub(read))
    }

    /// `group` is delivered the entry `id`, the next one after its position.
    pub fn deliver(&self, group: &mut ConsumerGroup, id: &StreamId) {
        if group.entries_read != ConsumerGroup::NO_COUNT
            && group.last_id >= self.first
            && !self.has_tombstones_from(&group.last_id)
        {
            group.entries_read += 1;
        } else if self.entries_added != 0 {
            group.entries_read = self.counter_of(id).unwrap_or(ConsumerGroup::NO_COUNT);
        }
        group.last_id = id.clone();
    }
}

/// `entries_read` as `ENTRIESREAD` takes it and `XINFO` shows it.
pub(super) fn entries_read_arg(entries_read: u64) -> String {
    if entries_read == ConsumerGroup::NO_COUNT {
        "-1".to_string()
    } else {
        entries_read.to_string()
    }
}

/// The command that moves a group's read position on a replica.
pub(super) fn setid_effect(
    key: &[u8],
    group: &[u8],
    last_id: &StreamId,
    entries_read: u64,
) -> Vec<Vec<u8>> {
    let (last_id, entries_read) = (last_id.to_string(), entries_read_arg(entries_read));
    [
        &b"XGROUP"[..],
        b"SETID",
        key,
        group,
        last_id.as_bytes(),
        b"ENTRIESREAD",
        entries_read.as_bytes(),
    ]
    .iter()
    .map(|s| s.to_vec())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Pel;
    const NO_FIELDS: &[(&[u8], &[u8])] = &[];

    const DEFAULTS: (u64, u64) = (100, 100);

    fn id(ms: u64) -> StreamId {
        StreamId::new(ms, 0)
    }

    fn stream_with(n: u64) -> StreamInner {
        let mut s = StreamInner::new();
        for ms in 1..=n {
            s.entries.push_tail(id(ms), NO_FIELDS);
            s.last_id = id(ms);
        }
        s
    }

    #[test]
    fn a_repeated_idempotent_id_finds_the_original_entry() {
        let mut s = StreamInner::new();
        assert_eq!(idmp_lookup(&mut s, b"p", b"1", 1000, DEFAULTS), None);
        idmp_record(&mut s, b"p", Arc::from(&b"1"[..]), id(5), 1000, DEFAULTS);

        assert_eq!(idmp_lookup(&mut s, b"p", b"1", 2000, DEFAULTS), Some(id(5)));
        // Same iid, different producer: unrelated.
        assert_eq!(idmp_lookup(&mut s, b"q", b"1", 2000, DEFAULTS), None);
        assert_eq!(s.idmp.iids_added, 1);
        assert_eq!(s.idmp.iids_duplicates, 1);
        assert_eq!(idmp_tracked(&s, (86_400, 100), 2000), (1, 1));
    }

    #[test]
    fn idempotent_ids_expire_after_the_configured_duration() {
        let mut s = StreamInner::new();
        s.idmp.duration_secs = Some(10);
        idmp_record(&mut s, b"p", Arc::from(&b"1"[..]), id(5), 1_000, DEFAULTS);
        assert!(idmp_lookup(&mut s, b"p", b"1", 10_999, DEFAULTS).is_some());
        assert!(idmp_lookup(&mut s, b"p", b"1", 11_001, DEFAULTS).is_none());
        // The producer's map went with its last ID.
        assert_eq!(idmp_tracked(&s, (10, 100), 11_001), (0, 0));
    }

    #[test]
    fn only_the_most_recent_maxsize_ids_are_kept_per_producer() {
        let mut s = StreamInner::new();
        s.idmp.maxsize = Some(2);
        for n in 1..=3u64 {
            let iid: Arc<[u8]> = Arc::from(n.to_string().as_bytes());
            idmp_record(&mut s, b"p", iid, id(n), 1000, DEFAULTS);
        }
        assert!(idmp_lookup(&mut s, b"p", b"1", 1000, DEFAULTS).is_none());
        assert!(idmp_lookup(&mut s, b"p", b"2", 1000, DEFAULTS).is_some());
        assert!(idmp_lookup(&mut s, b"p", b"3", 1000, DEFAULTS).is_some());
        assert_eq!(idmp_tracked(&s, (86_400, 100), 1000), (1, 2));
    }

    #[test]
    fn content_ids_distinguish_messages_but_not_their_order() {
        let f = |pairs: &[(&'static str, &'static str)]| -> Vec<Field<'static>> {
            pairs
                .iter()
                .map(|(a, b)| (a.as_bytes(), b.as_bytes()))
                .collect()
        };
        let auto = IdmpArg::Auto { producer: b"p" };
        assert_eq!(auto.iid(&f(&[("a", "1")])), auto.iid(&f(&[("a", "1")])));
        assert_ne!(auto.iid(&f(&[("a", "1")])), auto.iid(&f(&[("a", "2")])));
        // Field boundaries are part of the content.
        assert_ne!(auto.iid(&f(&[("ab", "c")])), auto.iid(&f(&[("a", "bc")])));
        // Order is not, as in Redis 8.10.
        assert_eq!(
            auto.iid(&f(&[("a", "1"), ("b", "2")])),
            auto.iid(&f(&[("b", "2"), ("a", "1")]))
        );
    }

    #[test]
    fn the_budget_caps_count_across_streams() {
        let mut b = ReadBudget::new(Some(3), None);
        assert!(b.admit(10) && b.admit(10) && b.admit(10));
        assert!(b.exhausted());
        assert!(!b.admit(10));
    }

    #[test]
    fn the_size_cap_always_lets_one_entry_through_and_then_closes() {
        let mut b = ReadBudget::new(None, Some(50));
        assert!(
            b.admit(5000),
            "the first entry is returned whatever its size"
        );
        assert!(!b.admit(1));
        assert!(b.exhausted(), "a refused entry closes the budget");

        let mut b = ReadBudget::new(None, Some(100));
        assert!(b.admit(60));
        assert!(!b.admit(60));
        assert!(
            !b.admit(1),
            "a smaller entry must not overtake a refused one"
        );
    }

    #[test]
    fn maxcount_may_not_be_below_count() {
        let caps = ReadCaps {
            max_count: Some(5),
            max_size: None,
        };
        assert!(caps.check_against_count(Some(5)).is_ok());
        assert!(caps.check_against_count(None).is_ok());
        assert!(caps.check_against_count(Some(6)).is_err());
        assert!(ReadCaps::parse_positive("MAXSIZE", Some(&&b"0"[..]), false).is_err());
        assert!(ReadCaps::parse_positive("MAXSIZE", Some(&&b"x"[..]), false).is_err());
        assert!(ReadCaps::parse_positive("MAXSIZE", None, false).is_err());
        assert_eq!(
            ReadCaps::parse_positive("MAXSIZE", Some(&&b"7"[..]), false),
            Ok(7)
        );
    }

    fn group(last: u64, pending: &[u64]) -> ConsumerGroup {
        ConsumerGroup {
            name: "g".into(),
            last_id: id(last),
            entries_read: last,
            pel: {
                let mut pel = Pel::new();
                for ms in pending {
                    pel.insert(id(*ms), b"c", 1, 1);
                }
                pel
            },
            consumers: Default::default(),
            active: Default::default(),
        }
    }

    #[test]
    fn keepref_trims_and_leaves_pending_references() {
        let mut s = stream_with(5);
        s.groups.insert("g".into(), group(5, &[1, 2]));
        assert_eq!(
            trim_stream(&mut s, &TrimTo::MaxLen(2), TrimRefs::KeepRef),
            3
        );
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.groups[&b"g"[..]].pel.len(), 2);
        // Trimmed, not deleted: the mark `XDEL` leaves is where it was.
        assert_eq!(s.max_deleted_id, StreamId::min());
    }

    #[test]
    fn claim_effect_spells_out_the_delivery() {
        let args = claim_effect(
            b"k",
            b"g",
            b"c",
            &StreamId::new(1_700_000_000_000, 18_446_744_073_709_551_615),
            0,
            42,
        );
        let want: Vec<&[u8]> = vec![
            b"XCLAIM",
            b"k",
            b"g",
            b"c",
            b"0",
            b"1700000000000-18446744073709551615",
            b"TIME",
            b"0",
            b"RETRYCOUNT",
            b"42",
            b"FORCE",
            b"JUSTID",
        ];
        assert_eq!(args, want);
    }

    #[test]
    fn delref_trims_and_drops_pending_references() {
        let mut s = stream_with(5);
        s.groups.insert("g".into(), group(5, &[1, 4]));
        assert_eq!(
            trim_stream(&mut s, &TrimTo::MinId(id(4)), TrimRefs::DelRef),
            3
        );
        let pending: Vec<_> = s.groups[&b"g"[..]].pel.keys().cloned().collect();
        assert_eq!(pending, vec![id(4)]);
    }

    #[test]
    fn acked_passes_over_the_entries_a_group_still_needs() {
        // Read up to 4; 3 is still pending: 1, 2 and 4 go.
        let mut s = stream_with(5);
        s.groups.insert("g".into(), group(4, &[3]));
        assert_eq!(trim_stream(&mut s, &TrimTo::MaxLen(0), TrimRefs::Acked), 3);
        let left: Vec<_> = s.entries.iter().map(|(id, _)| id).collect();
        assert_eq!(left, vec![id(3), id(5)]);

        // The same with `~`, and with a MINID: the trim goes past 3.
        let mut s = stream_with(5);
        s.groups.insert("g".into(), group(4, &[3]));
        let to = TrimTo::MinId(id(6));
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::Acked, Approx { limit: 0, node: 2 }),
            3
        );

        // As far as LIMIT lets it.
        let mut s = stream_with(5);
        s.groups.insert("g".into(), group(4, &[3]));
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::Acked, Approx { limit: 2, node: 2 }),
            2
        );
        let left: Vec<_> = s.entries.iter().map(|(id, _)| id).collect();
        assert_eq!(left, vec![id(3), id(4), id(5)]);
        // Propagated as a MINID that removes the same: 4, the first left
        // below 6 that the group is done with.
        let mut parts: Vec<Vec<u8>> = ["XTRIM", "s", "MINID", "~", "6-0", "LIMIT", "2", "ACKED"]
            .iter()
            .map(|p| p.as_bytes().to_vec())
            .collect();
        exact_trim_args(&mut parts, 2, 7, &s, TrimRefs::Acked);
        assert_eq!(parts[3], b"=");
        assert_eq!(parts[4], id(4).to_string().into_bytes());

        // Nothing pending, but 5 has not been delivered yet.
        let mut s = stream_with(5);
        s.groups.insert("g".into(), group(4, &[]));
        assert_eq!(trim_stream(&mut s, &TrimTo::MaxLen(0), TrimRefs::Acked), 4);

        // No groups: nothing holds an entry back.
        let mut s = stream_with(5);
        assert_eq!(trim_stream(&mut s, &TrimTo::MaxLen(1), TrimRefs::Acked), 4);
    }

    #[test]
    fn lag_is_unknown_only_while_a_deletion_lies_ahead() {
        let mut s = stream_with(5);
        s.entries_added = 5;
        let mut g = group(0, &[]);
        g.entries_read = ConsumerGroup::NO_COUNT;
        // Created at 0: nothing read, everything ahead.
        assert_eq!(Shape::of(&s).lag(&g), Some(5));
        Shape::of(&s).deliver(&mut g, &id(1));
        assert_eq!((g.entries_read, Shape::of(&s).lag(&g)), (1, Some(4)));
        // An entry ahead of the group is deleted: how many are left to read
        // is no longer `added - read`.
        delete_entry(&mut s, &id(3), TrimRefs::KeepRef);
        assert_eq!(Shape::of(&s).lag(&g), None);
        Shape::of(&s).deliver(&mut g, &id(2));
        assert_eq!(g.entries_read, ConsumerGroup::NO_COUNT);
        Shape::of(&s).deliver(&mut g, &id(4));
        assert_eq!(Shape::of(&s).lag(&g), None);
        // At the last entry the count is known again: everything added.
        Shape::of(&s).deliver(&mut g, &id(5));
        assert_eq!((g.entries_read, Shape::of(&s).lag(&g)), (5, Some(0)));
        // Trimming leaves no hole, and does not move the deletion mark.
        let mut s = stream_with(5);
        s.entries_added = 5;
        let mut g = group(1, &[]);
        g.entries_read = 1;
        trim_stream(&mut s, &TrimTo::MaxLen(1), TrimRefs::KeepRef);
        assert_eq!(s.max_deleted_id, StreamId::min());
        assert_eq!(Shape::of(&s).lag(&g), Some(1));
        Shape::of(&s).deliver(&mut g, &id(5));
        assert_eq!((g.entries_read, Shape::of(&s).lag(&g)), (5, Some(0)));
        // An emptied stream has nothing to lag behind.
        trim_stream(&mut s, &TrimTo::MaxLen(0), TrimRefs::KeepRef);
        assert_eq!(Shape::of(&s).lag(&g), Some(0));
    }

    #[test]
    fn approximate_trimming_removes_whole_nodes() {
        let approx = |limit| Approx { limit, node: 10 };
        let mut s = StreamInner::new();
        let add = |s: &mut StreamInner, n: u64| {
            for _ in 0..n {
                s.entries_added += 1;
                s.entries.push_tail(id(s.entries_added), NO_FIELDS);
            }
        };
        add(&mut s, 101);
        // Three nodes of ten are within the limit of thirty; a fourth is not.
        let to = TrimTo::MaxLen(55);
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, approx(30)),
            30
        );
        assert_eq!(s.entries.len(), 71);
        add(&mut s, 1);
        // One more node, and then removing another would leave fewer than 55.
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, approx(30)),
            10
        );
        assert_eq!(s.entries.len(), 62);
        // A node that is not wholly below the ID stays, all of it.
        let to = TrimTo::MinId(id(45));
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, approx(0)),
            0
        );
        let to = TrimTo::MinId(id(51));
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, approx(0)),
            10
        );
        assert_eq!(s.entries.first_id(), Some(id(51)));
        // A limit smaller than the node: nothing.
        let to = TrimTo::MaxLen(0);
        assert_eq!(
            trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, approx(9)),
            0
        );
        // What the replica is told.
        let mut parts: Vec<Vec<u8>> = [
            "XADD", "s", "MAXLEN", "~", "5", "LIMIT", "9", "7-0", "f", "v",
        ]
        .iter()
        .map(|p| p.as_bytes().to_vec())
        .collect();
        exact_trim_args(&mut parts, 2, 7, &s, TrimRefs::KeepRef);
        let parts: Vec<&str> = parts
            .iter()
            .map(|p| std::str::from_utf8(p).unwrap())
            .collect();
        assert_eq!(parts, ["XADD", "s", "MAXLEN", "=", "52", "7-0", "f", "v"]);
    }

    #[test]
    fn delivery_effects_are_explicit_and_clock_free() {
        let text = |parts: Vec<Vec<u8>>| -> String {
            parts
                .iter()
                .map(|p| String::from_utf8_lossy(p).into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            text(claim_effect(
                b"s",
                b"g",
                b"c",
                &StreamId::new(7, 1),
                1234,
                3
            )),
            "XCLAIM s g c 0 7-1 TIME 1234 RETRYCOUNT 3 FORCE JUSTID"
        );
        assert_eq!(
            text(setid_effect(b"s", b"g", &StreamId::new(7, 1), 9)),
            "XGROUP SETID s g 7-1 ENTRIESREAD 9"
        );
    }

    fn node_len_by_scan(stream: &StreamInner, first: u64, len: u64, per_node: u64) -> u64 {
        let fixed = per_node - first % per_node;
        let end = match stream.node_starts.front() {
            Some(&recorded) if first >= recorded => stream
                .node_starts
                .iter()
                .find(|&&start| start > first)
                .map_or(len, |&start| start - first),
            Some(&recorded) => fixed.min(recorded - first),
            None => fixed,
        };
        end.min(len)
    }

    fn node_count_by_walk(stream: &StreamInner) -> u64 {
        let per_node = Approx::new(None).node;
        let len = stream.entries.len() as u64;
        let mut at = stream.entries_added.saturating_sub(len);
        let mut nodes = 0;
        while at < stream.entries_added {
            at += node_len_by_scan(stream, at, stream.entries_added - at, per_node).max(1);
            nodes += 1;
        }
        nodes
    }

    /// One `XADD`, recorded as `streams::xadd` records it.
    fn add(s: &mut StreamInner, name: &[u8], value: &[u8]) {
        let fields: &[Field] = &[(name, value)];
        record_append(s, fields);
        let next = id(s.last_id.ms + 1);
        s.entries.push_tail(next.clone(), fields);
        s.last_id = next;
        s.entries_added += 1;
    }

    fn reloaded(s: &StreamInner) -> StreamInner {
        let value =
            crate::types::KiviDBValue::Stream(Arc::new(parking_lot::RwLock::new(s.clone())));
        let mut out = Vec::new();
        crate::snapshot::serialize_value(&value, &mut out).unwrap();
        match crate::snapshot::deserialize_value(&out) {
            Some(crate::types::KiviDBValue::Stream(loaded)) => loaded.read().clone(),
            _ => panic!("not a stream"),
        }
    }

    fn checked_node_count(s: &StreamInner) -> u64 {
        let starts = &s.node_starts;
        let added = s.entries_added;
        // An empty stream may hold a start at the count; its next `XADD` drops it.
        let below = |start| start < added || (start == added && s.entries.is_empty());
        assert!(
            starts.iter().is_sorted_by(|a, b| a < b) && starts.iter().all(|&start| below(start)),
            "starts {starts:?}, entries added {added}"
        );
        let nodes = node_count(s);
        assert_eq!(nodes, node_count_by_walk(s), "starts {:?}", s.node_starts);
        let first = added.saturating_sub(s.entries.len() as u64);
        let k = s.node_starts.len();
        let near = [0, 1, k / 2, k.saturating_sub(1)]
            .into_iter()
            .filter_map(|i| s.node_starts.get(i))
            .flat_map(|&start| [start.saturating_sub(1), start, start + 1]);
        for at in std::iter::once(first).chain(near) {
            if at < first || at >= added {
                continue;
            }
            for per_node in [1, 7, 100] {
                assert_eq!(
                    node_len(s, at, added - at, per_node),
                    node_len_by_scan(s, at, added - at, per_node),
                    "at {at}, per_node {per_node}, starts {:?}",
                    s.node_starts
                );
            }
        }
        nodes
    }

    #[test]
    fn node_count_is_the_count_of_the_nodes_node_len_steps_through() {
        let mut s = StreamInner::new();
        assert_eq!(checked_node_count(&s), 0);
        add(&mut s, b"f", b"v");
        assert_eq!(checked_node_count(&s), 1);
        for _ in 1..250 {
            add(&mut s, b"f", b"v");
        }
        assert_eq!(s.node_starts, [0, 100, 200]);
        assert_eq!(checked_node_count(&s), 3);

        for ms in 101..=150 {
            assert!(delete_entry(&mut s, &id(ms), TrimRefs::KeepRef));
        }
        assert_eq!((s.entries.len(), s.entries_added), (200, 250));
        assert_eq!(checked_node_count(&s), 3);

        // `~` takes what is left of the first node, and no more.
        let to = TrimTo::MaxLen(120);
        let removed = trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, Approx::new(None));
        assert_eq!((removed, s.entries.len()), (50, 150));
        assert_eq!(s.node_starts, [0, 100, 200]);
        assert_eq!(checked_node_count(&s), 2);

        // An exact trim leaves starts behind the first entry until the next `XADD`.
        trim_stream(&mut s, &TrimTo::MaxLen(30), TrimRefs::KeepRef);
        assert_eq!(checked_node_count(&s), 1);
        trim_stream(&mut s, &TrimTo::MaxLen(0), TrimRefs::KeepRef);
        assert_eq!(checked_node_count(&s), 0);

        // An emptied stream starts a node at its next entry, wherever the last one was.
        add(&mut s, b"f", b"v");
        assert_eq!(s.node_starts, [250]);
        assert_eq!(checked_node_count(&s), 1);

        // Entries of 300 bytes end nodes at `stream-node-max-bytes`, not at 100 entries.
        for _ in 0..100 {
            add(&mut s, b"f", &[b'x'; 300]);
        }
        assert_eq!(s.node_starts.len(), 8);
        assert_eq!(checked_node_count(&s), 8);

        // Redis keeps all 8 nodes through both `XSETID`s.
        let starts: Vec<u64> = s.node_starts.iter().map(|&start| start + 1000).collect();
        let raised = s.entries_added + 1000;
        set_entries_added(&mut s, raised);
        assert_eq!(s.node_starts, starts);
        assert_eq!(checked_node_count(&s), 8);
        let len = s.entries.len() as u64;
        set_entries_added(&mut s, len);
        assert_eq!(s.node_starts, [0, 14, 27, 40, 53, 66, 79, 92]);
        assert_eq!(checked_node_count(&s), 8);
    }

    #[test]
    fn set_entries_added_moves_every_start_with_the_count() {
        let mut s = StreamInner::new();
        for _ in 0..250 {
            add(&mut s, b"f", b"v");
        }
        set_entries_added(&mut s, 250);
        assert_eq!(s.node_starts, [0, 100, 200]);
        set_entries_added(&mut s, 1000);
        assert_eq!(s.node_starts, [750, 850, 950]);
        assert_eq!(checked_node_count(&s), 3);

        set_entries_added(&mut s, u64::MAX);
        assert_eq!(
            s.node_starts,
            [u64::MAX - 250, u64::MAX - 150, u64::MAX - 50]
        );
        assert_eq!(checked_node_count(&s), 3);
        set_entries_added(&mut s, 250);
        assert_eq!(s.node_starts, [0, 100, 200]);
        assert_eq!(checked_node_count(&s), 3);

        trim_stream(&mut s, &TrimTo::MaxLen(0), TrimRefs::KeepRef);
        set_entries_added(&mut s, 0);
        assert_eq!(checked_node_count(&s), 0);
        add(&mut s, b"f", b"v");
        assert_eq!(s.node_starts, [0]);
        assert_eq!(checked_node_count(&s), 1);
    }

    #[test]
    fn a_reloaded_stream_counts_fixed_nodes_until_it_records_its_own() {
        let mut s = StreamInner::new();
        for i in 0..1050u32 {
            add(&mut s, b"f", &i.to_le_bytes());
        }
        assert_eq!(checked_node_count(&s), 11);
        for ms in 1..=30 {
            delete_entry(&mut s, &id(ms), TrimRefs::KeepRef);
        }
        let mut s = reloaded(&s);
        assert!(s.node_starts.is_empty());
        assert_eq!((s.entries.len(), s.entries_added), (1020, 1050));
        // Ordinals 30 to 1050 in nodes of 100: 30..100, ..., 1000..1050.
        assert_eq!(checked_node_count(&s), 11);

        add(&mut s, b"f", b"v");
        assert_eq!(s.node_starts, [1050]);
        assert_eq!(checked_node_count(&s), 12);
        for _ in 0..150 {
            add(&mut s, b"f", b"v");
        }
        assert_eq!(s.node_starts, [1050, 1150]);
        assert_eq!(checked_node_count(&s), 13);

        // Fixed nodes 30..100 and 100..200 go whole; the next would leave too few.
        let to = TrimTo::MaxLen(1000);
        let removed = trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, Approx::new(None));
        assert_eq!((removed, s.entries.len()), (170, 1001));
        assert_eq!(checked_node_count(&s), 11);
    }

    #[test]
    fn set_entries_added_keeps_the_nodes_a_reloaded_stream_assumes() {
        let mut s = StreamInner::new();
        for _ in 0..300 {
            add(&mut s, b"f", b"v");
        }
        for ms in 1..=30 {
            assert!(delete_entry(&mut s, &id(ms), TrimRefs::KeepRef));
        }
        let mut s = reloaded(&s);
        assert!(s.node_starts.is_empty());
        assert_eq!(checked_node_count(&s), 3);

        // Values from Redis 8.10.3, through `DEBUG RELOAD`, which keeps its nodes.
        set_entries_added(&mut s, 270);
        assert_eq!(s.node_starts, [0, 70, 170]);
        assert_eq!(checked_node_count(&s), 3);
        for _ in 0..100 {
            add(&mut s, b"f", b"v");
        }
        assert_eq!(checked_node_count(&s), 4);
        let to = TrimTo::MaxLen(300);
        let removed = trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, Approx::new(None));
        assert_eq!((removed, s.entries.len()), (70, 300));
        assert_eq!(checked_node_count(&s), 3);
        set_entries_added(&mut s, 5000);
        assert_eq!(checked_node_count(&s), 3);
        let to = TrimTo::MaxLen(150);
        let removed = trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, Approx::new(None));
        assert_eq!((removed, s.entries.len()), (100, 200));
        assert_eq!(checked_node_count(&s), 2);
    }

    #[test]
    fn set_entries_added_moves_no_node_over_seeded_histories() {
        use rand::{Rng, SeedableRng, rngs::StdRng};
        let value = [b'x'; 400];
        for seed in 0..24 {
            let mut rng = StdRng::seed_from_u64(seed);
            // `t` has the history of `s` without its `XSETID`s.
            let (mut s, mut t) = (StreamInner::new(), StreamInner::new());
            for _ in 0..300 {
                match rng.gen_range(0..100) {
                    0..50 => {
                        let name: &[u8] = if rng.gen_bool(0.8) { b"f" } else { b"g" };
                        for _ in 0..rng.gen_range(1..40) {
                            let value = &value[..rng.gen_range(0..400)];
                            add(&mut s, name, value);
                            add(&mut t, name, value);
                        }
                    }
                    50..62 => {
                        let len = s.entries.len();
                        if len > 0 {
                            let victim = s.entries.nth_id(rng.gen_range(0..len)).unwrap();
                            assert!(delete_entry(&mut s, &victim, TrimRefs::KeepRef));
                            assert!(delete_entry(&mut t, &victim, TrimRefs::KeepRef));
                        }
                    }
                    62..75 => {
                        let to = TrimTo::MaxLen(rng.gen_range(0..=s.entries.len() as u64));
                        let limit =
                            [None, Some(0), Some(rng.gen_range(1..300))][rng.gen_range(0..3)];
                        let approx = Approx::new(limit);
                        assert_eq!(
                            trim_stream_approx(&mut s, &to, TrimRefs::KeepRef, approx),
                            trim_stream_approx(&mut t, &to, TrimRefs::KeepRef, approx)
                        );
                    }
                    75..81 => {
                        let to = TrimTo::MaxLen(rng.gen_range(0..=s.entries.len() as u64));
                        trim_stream(&mut s, &to, TrimRefs::KeepRef);
                        trim_stream(&mut t, &to, TrimRefs::KeepRef);
                    }
                    81..95 => {
                        let (len, added) = (s.entries.len() as u64, s.entries_added);
                        let n = match rng.gen_range(0..4) {
                            0 => len,
                            1 => added,
                            2 => rng.gen_range(len..added + 500),
                            _ => i64::MAX as u64 - rng.gen_range(0..1000),
                        };
                        set_entries_added(&mut s, n);
                    }
                    95..98 => {
                        // A reload realigns nodes to the count, so `t` restarts from `s`.
                        s = reloaded(&s);
                        t = s.clone();
                    }
                    _ => {
                        trim_stream(&mut s, &TrimTo::MaxLen(0), TrimRefs::KeepRef);
                        trim_stream(&mut t, &TrimTo::MaxLen(0), TrimRefs::KeepRef);
                    }
                }
                assert_eq!(s.entries.len(), t.entries.len());
                assert_eq!(checked_node_count(&s), checked_node_count(&t));
            }
        }
    }
}
