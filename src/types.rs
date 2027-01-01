pub use crate::list_values::ListValues;
pub use crate::shared_bytes::SharedBytes;
pub use crate::sorted_set::{SortedSetInner, ZMember};
use crate::vector::DistanceMetric;
use ahash::AHashMap;
use ordered_float::OrderedFloat;
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;

pub type Cmd<'a> = Vec<&'a [u8]>;

impl fmt::Display for StreamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.ms, self.seq)
    }
}
/// A stream entry ID: millisecond timestamp + sequence number.
/// Derives Ord so BTreeMap gives us free range queries by ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct StreamId {
    pub ms: u64,
    pub seq: u64,
}

impl StreamId {
    pub fn new(ms: u64, seq: u64) -> Self {
        Self { ms, seq }
    }

    /// Parse from "ms-seq" or "ms" (seq defaults to 0)
    pub fn parse(s: &str) -> Option<Self> {
        if let Some((ms_str, seq_str)) = s.split_once('-') {
            let ms = ms_str.parse().ok()?;
            let seq = seq_str.parse().ok()?;
            Some(Self { ms, seq })
        } else {
            let ms = s.parse().ok()?;
            Some(Self { ms, seq: 0 })
        }
    }

    /// The minimum possible ID
    pub fn min() -> Self {
        Self { ms: 0, seq: 0 }
    }

    /// The maximum possible ID
    pub fn max() -> Self {
        Self {
            ms: u64::MAX,
            seq: u64::MAX,
        }
    }
}

mod pel;
mod stream_entries;
pub use pel::{Pel, PelEntry};
pub use stream_entries::{EntryRef, LoadedEntries, StreamEntries};

pub type FieldsType = Vec<(Arc<[u8]>, Arc<[u8]>)>;

/// The name of a consumer group or of a consumer: any bytes, as in Redis.
pub type StreamName = crate::key_bytes::KeyBytes;

/// A consumer group.
#[derive(Debug, Clone)]
pub struct ConsumerGroup {
    pub name: StreamName,
    /// Last delivered ID — entries with id > last_id are "new"
    pub last_id: StreamId,
    /// How many of the entries ever added to the stream this group has been
    /// delivered — or [`ConsumerGroup::NO_COUNT`] when that is not known.
    pub entries_read: u64,
    /// Pending Entry List, by ID and by consumer.
    pub pel: Pel,
    /// Consumers: name → last-seen ms
    pub consumers: AHashMap<StreamName, u64>,
    /// Consumers that have been handed entries: name → when they last were,
    /// in ms. Not kept across a restart: a consumer is then one that has not
    /// been active yet.
    pub active: AHashMap<StreamName, u64>,
}

impl ConsumerGroup {
    /// `entries_read` when the count is not known: the group was created at
    /// an ID in the middle of the stream, or entries ahead of it have been
    /// deleted. Redis's `-1`.
    pub const NO_COUNT: u64 = u64::MAX;

    /// The consumer has sent a command; with `got_entries`, one that handed
    /// it something.
    pub fn seen(&mut self, consumer: &[u8], now: u64, got_entries: bool) {
        match self.consumers.get_mut(consumer) {
            Some(seen) => *seen = now,
            None => {
                self.consumers.insert(StreamName::from(consumer), now);
            }
        }
        if got_entries {
            self.active.insert(StreamName::from(consumer), now);
        }
    }
}

/// One remembered idempotent ID: which entry it produced, and when.
#[derive(Debug, Clone)]
pub struct IdmpRecord {
    pub iid: Arc<[u8]>,
    pub entry_id: StreamId,
    pub added_ms: u64,
}

/// The idempotent IDs remembered for one producer, oldest first.
#[derive(Debug, Clone, Default)]
pub struct ProducerIdmp {
    pub order: std::collections::VecDeque<IdmpRecord>,
    pub by_iid: AHashMap<Arc<[u8]>, StreamId>,
}

/// A stream's idempotent-production state (`XADD … IDMP / IDMPAUTO`,
/// Redis 8.6): which `(producer, idempotent-id)` pairs have already produced
/// an entry, so a retried `XADD` returns that entry instead of adding another.
#[derive(Debug, Clone, Default)]
pub struct StreamIdmp {
    /// `XCFGSET … IDMP-DURATION`, in seconds. `None` = the server default.
    pub duration_secs: Option<u64>,
    /// `XCFGSET … IDMP-MAXSIZE`. `None` = the server default.
    pub maxsize: Option<u64>,
    pub producers: AHashMap<Arc<[u8]>, ProducerIdmp>,
    /// Idempotent IDs ever recorded, and retries ever recognised.
    pub iids_added: u64,
    pub iids_duplicates: u64,
}

impl StreamIdmp {
    /// Nothing configured and nothing remembered.
    pub fn is_unused(&self) -> bool {
        self.duration_secs.is_none()
            && self.maxsize.is_none()
            && self.producers.is_empty()
            && self.iids_added == 0
            && self.iids_duplicates == 0
    }
}

/// The inner data for a Stream key.
#[derive(Debug, Clone)]
pub struct StreamInner {
    /// All entries ordered by ID
    pub entries: StreamEntries,
    /// The last generated ID — used for auto-ID generation
    pub last_id: StreamId,
    /// The max deleted ID — used by XSETID
    pub max_deleted_id: StreamId,
    /// Total entries ever added (not decremented on delete)
    pub entries_added: u64,
    /// Consumer groups
    pub groups: AHashMap<StreamName, ConsumerGroup>,
    /// Persistent max-entries policy set by XCFGSET MAX-ENTRIES.
    /// When Some(n), every XADD trims the stream to at most n entries
    /// after inserting. None = no persistent policy.
    pub max_entries: Option<u64>,
    /// Idempotent-production state.
    pub idmp: StreamIdmp,
    /// Where the nodes Redis would have cut this stream into begin, as
    /// ordinals of `entries_added`, oldest first: recorded as entries are
    /// added, by `stream-node-max-entries` and `stream-node-max-bytes`. Only
    /// `~` trimming and `XINFO` look at them (`stream_extra::Approx`). Empty
    /// for a stream loaded from disk: its nodes are then taken to be
    /// `stream-node-max-entries` long, until new entries record their own.
    pub node_starts: VecDeque<u64>,
    /// What the newest of those nodes holds.
    pub node_fill: NodeFill,
}

/// The newest node of a stream (see `StreamInner::node_starts`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NodeFill {
    /// Entries in it.
    pub entries: u64,
    /// Its size, estimated as Redis's listpack would be.
    pub bytes: u64,
    /// A hash of the field names of its first entry: Redis stores them once
    /// per node, so entries with the same names cost only their values.
    pub fields: u64,
}

impl StreamInner {
    pub fn new() -> Self {
        Self {
            entries: StreamEntries::new(),
            last_id: StreamId::min(),
            max_deleted_id: StreamId::min(),
            entries_added: 0,
            groups: AHashMap::new(),
            max_entries: None,
            idmp: StreamIdmp::default(),
            node_starts: VecDeque::new(),
            node_fill: NodeFill::default(),
        }
    }
}

impl Default for StreamInner {
    fn default() -> Self {
        Self::new()
    }
}

/// A borrowed key for BTreeMap range queries on by_score.
/// Avoids the Arc allocation that would be needed to construct an owned key.
/// Implements Ord identically to (OrderedFloat<f64>, Arc<[u8]>).
#[derive(PartialEq, Eq)]
pub struct ZScoreKey<'a> {
    pub score: OrderedFloat<f64>,
    pub member: &'a [u8],
}

impl<'a> PartialOrd for ZScoreKey<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> Ord for ZScoreKey<'a> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.score
            .cmp(&other.score)
            .then_with(|| self.member.cmp(other.member))
    }
}

#[derive(Clone)]
pub struct VSetEntry {
    /// The element's vector, or None while the set's graph holds it, as
    /// the set stores it (`Q8` and `BIN`): `VectorSetInner::vector_of`
    /// reads it from either.
    pub vector: Option<crate::vector::quant::StoredVector>,
    pub attrs: Option<Box<str>>, // JSON string, stored raw
}

/// The inner data for a VectorSet key.
/// All vectors must share the same dimension and quantization.
pub struct VectorSetInner {
    pub dim: usize,
    pub entries: AHashMap<crate::key_bytes::KeyBytes, VSetEntry>,
    pub metric: DistanceMetric,
    pub quant: crate::vector::quant::Quant,
    /// Unchosen and legacy sets accept any quantization option and stay f32.
    pub quant_chosen: bool,
    /// The graph's `M` and the `EF` its inserts explore, from the `VADD`
    /// that made the set (Redis's 16 and 200 otherwise). Not saved: a set
    /// loaded, restored or copied has the defaults.
    pub m: usize,
    pub ef_construction: usize,
    /// `m` is the one the set was made with (a `VADD` in this process), not
    /// the default a loaded set takes: a `VADD` asking for another `M` is
    /// then refused, as Redis refuses it.
    pub m_known: bool,
    /// The graph `VSIM` searches once the set is large enough
    /// (`vector::vset_graph`): made from the elements, never saved.
    pub graph: crate::vector::vset_graph::GraphCell,
    /// `VINFO`'s `vset-uid`: this set's number among those made since the
    /// server started.
    pub uid: u64,
}

impl VectorSetInner {
    pub fn new(dim: usize) -> Self {
        Self::with_metric(dim, DistanceMetric::Cosine)
    }

    // Add a constructor that accepts a metric
    pub fn with_metric(dim: usize, metric: DistanceMetric) -> Self {
        Self {
            dim,
            entries: AHashMap::new(),
            metric,
            quant: crate::vector::quant::Quant::F32,
            quant_chosen: false,
            m: crate::vector::vset_graph::DEFAULT_M,
            ef_construction: crate::vector::vset_graph::DEFAULT_BUILD_EF,
            m_known: false,
            graph: Default::default(),
            uid: next_vset_uid(),
        }
    }

    /// `name`'s vector (`entry` its entry): the entry's own, or the one the
    /// set's graph holds for it.
    pub fn vector_of(
        &self,
        name: &[u8],
        entry: &'_ VSetEntry,
    ) -> Option<std::borrow::Cow<'_, crate::vector::quant::StoredVector>> {
        match &entry.vector {
            Some(v) => Some(std::borrow::Cow::Owned(v.clone())),
            None => self
                .graph
                .get()
                .and_then(|g| g.stored(name))
                .map(std::borrow::Cow::Owned),
        }
    }

    /// `name`'s vector, by reference when the entry holds it.
    pub fn with_vector<R>(
        &self,
        name: &[u8],
        entry: &VSetEntry,
        f: impl FnOnce(&crate::vector::quant::StoredVector) -> R,
    ) -> Option<R> {
        match &entry.vector {
            Some(v) => Some(f(v)),
            None => self.graph.get().and_then(|g| g.stored(name)).map(|v| f(&v)),
        }
    }
}

/// `VINFO`'s `vset-uid` of the next set made: sets are numbered from 0 as
/// a process makes them (loads, restores and copies included).
fn next_vset_uid() -> u64 {
    static UIDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    UIDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A copy holds every vector itself (its graph, made again from them, is
/// its own).
impl Clone for VectorSetInner {
    fn clone(&self) -> Self {
        let entries = self
            .entries
            .iter()
            .map(|(name, entry)| {
                let vector = match &entry.vector {
                    Some(v) => v.clone(),
                    None => self
                        .graph
                        .get()
                        .and_then(|g| g.stored(name.as_bytes()))
                        .expect("a vector set element is in neither its entry nor its graph"),
                };
                let vector = Some(vector);
                let entry = VSetEntry {
                    vector,
                    attrs: entry.attrs.clone(),
                };
                (name.clone(), entry)
            })
            .collect();
        Self {
            dim: self.dim,
            entries,
            metric: self.metric.clone(),
            quant: self.quant,
            quant_chosen: self.quant_chosen,
            m: self.m,
            ef_construction: self.ef_construction,
            m_known: self.m_known,
            graph: Default::default(),
            // A copy is another set (`COPY`), with a number of its own.
            uid: next_vset_uid(),
        }
    }
}

// ── Time Series types ────────────────────────────────────────────────────────

/// The error of a sample at a timestamp that has one, under BLOCK.
pub const BLOCKED_DUPLICATE: &str = "ERR TSDB: Duplicate sample in BLOCK policy";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DuplicatePolicy {
    Block,
    First,
    #[default]
    Last,
    Min,
    Max,
    Sum,
}

/// The duplicate policy of a series made without one (`TS.CREATE` or
/// `TS.ADD` with no `DUPLICATE_POLICY`): `ts-duplicate-policy`, `last`
/// unless set (#127). RedisTimeSeries's default is `block`; KiviDB's stays
/// `last`, so that a server upgraded in place, and an AOF it replays, keep
/// doing what they did. A series keeps the policy it was made with.
static DEFAULT_DUPLICATE_POLICY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

impl DuplicatePolicy {
    const ALL: [DuplicatePolicy; 6] = [
        DuplicatePolicy::Block,
        DuplicatePolicy::First,
        DuplicatePolicy::Last,
        DuplicatePolicy::Min,
        DuplicatePolicy::Max,
        DuplicatePolicy::Sum,
    ];

    /// See [`DEFAULT_DUPLICATE_POLICY`].
    pub fn server_default() -> Self {
        let at = DEFAULT_DUPLICATE_POLICY.load(std::sync::atomic::Ordering::Relaxed);
        Self::ALL[at as usize % Self::ALL.len()].clone()
    }

    /// Set [`DEFAULT_DUPLICATE_POLICY`].
    pub fn set_server_default(policy: &DuplicatePolicy) {
        let at = Self::ALL.iter().position(|p| p == policy).unwrap_or(2);
        DEFAULT_DUPLICATE_POLICY.store(at as u8, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "BLOCK" => Some(DuplicatePolicy::Block),
            "FIRST" => Some(DuplicatePolicy::First),
            "LAST" => Some(DuplicatePolicy::Last),
            "MIN" => Some(DuplicatePolicy::Min),
            "MAX" => Some(DuplicatePolicy::Max),
            "SUM" => Some(DuplicatePolicy::Sum),
            _ => None,
        }
    }

    /// Inverse of [`Self::parse`] — the token `TS.CREATE DUPLICATE_POLICY`
    /// accepts. Used by the AOF rewrite, which has to emit a series' policy in
    /// a form the loader will parse back; kept next to `parse` so the two
    /// cannot drift (see `duplicate_policy_round_trips`).
    pub fn as_str(&self) -> &'static str {
        match self {
            DuplicatePolicy::Block => "BLOCK",
            DuplicatePolicy::First => "FIRST",
            DuplicatePolicy::Last => "LAST",
            DuplicatePolicy::Min => "MIN",
            DuplicatePolicy::Max => "MAX",
            DuplicatePolicy::Sum => "SUM",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TsAggregation {
    Avg,
    First,
    Last,
    Min,
    Max,
    Sum,
    Range,
    Count,
    /// Number of NaN values (Redis 8.6).
    CountNan,
    /// Number of values, NaN or not (Redis 8.6).
    CountAll,
    StdP,
    StdS,
    VarP,
    VarS,
    Twa,
}

impl TsAggregation {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "AVG" => Some(TsAggregation::Avg),
            "FIRST" => Some(TsAggregation::First),
            "LAST" => Some(TsAggregation::Last),
            "MIN" => Some(TsAggregation::Min),
            "MAX" => Some(TsAggregation::Max),
            "SUM" => Some(TsAggregation::Sum),
            "RANGE" => Some(TsAggregation::Range),
            "COUNT" => Some(TsAggregation::Count),
            "COUNTNAN" => Some(TsAggregation::CountNan),
            "COUNTALL" => Some(TsAggregation::CountAll),
            "STD.P" => Some(TsAggregation::StdP),
            "STD.S" => Some(TsAggregation::StdS),
            "VAR.P" => Some(TsAggregation::VarP),
            "VAR.S" => Some(TsAggregation::VarS),
            "TWA" => Some(TsAggregation::Twa),
            _ => None,
        }
    }

    /// The aggregator's name as commands spell it.
    pub fn name(&self) -> &'static str {
        match self {
            TsAggregation::Avg => "avg",
            TsAggregation::First => "first",
            TsAggregation::Last => "last",
            TsAggregation::Min => "min",
            TsAggregation::Max => "max",
            TsAggregation::Sum => "sum",
            TsAggregation::Range => "range",
            TsAggregation::Count => "count",
            TsAggregation::CountNan => "countnan",
            TsAggregation::CountAll => "countall",
            TsAggregation::StdP => "std.p",
            TsAggregation::StdS => "std.s",
            TsAggregation::VarP => "var.p",
            TsAggregation::VarS => "var.s",
            TsAggregation::Twa => "twa",
        }
    }

    /// Apply this aggregation over a slice of values.
    #[allow(dead_code)]
    pub fn apply(&self, vals: &[f64]) -> f64 {
        if vals.is_empty() {
            return 0.0;
        }
        match self {
            TsAggregation::Avg => vals.iter().sum::<f64>() / vals.len() as f64,
            TsAggregation::First => vals[0],
            TsAggregation::Last => vals[vals.len() - 1],
            TsAggregation::Min => vals.iter().cloned().fold(f64::INFINITY, f64::min),
            TsAggregation::Max => vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
            TsAggregation::Sum => vals.iter().sum(),
            TsAggregation::Range => {
                let mn = vals.iter().cloned().fold(f64::INFINITY, f64::min);
                let mx = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                mx - mn
            }
            TsAggregation::Count => vals.iter().filter(|v| !v.is_nan()).count() as f64,
            TsAggregation::CountNan => vals.iter().filter(|v| v.is_nan()).count() as f64,
            TsAggregation::CountAll => vals.len() as f64,
            TsAggregation::StdP => {
                let mean = vals.iter().sum::<f64>() / vals.len() as f64;
                let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64;
                var.sqrt()
            }
            TsAggregation::StdS => {
                if vals.len() < 2 {
                    return 0.0;
                }
                let mean = vals.iter().sum::<f64>() / vals.len() as f64;
                let var =
                    vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() - 1) as f64;
                var.sqrt()
            }
            TsAggregation::VarP => {
                let mean = vals.iter().sum::<f64>() / vals.len() as f64;
                vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64
            }
            TsAggregation::VarS => {
                if vals.len() < 2 {
                    return 0.0;
                }
                let mean = vals.iter().sum::<f64>() / vals.len() as f64;
                vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() - 1) as f64
            }
            // TWA (time-weighted average) requires timestamps — handled separately where called
            TsAggregation::Twa => vals.iter().sum::<f64>() / vals.len() as f64,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompactionRule {
    /// The destination series, by name: `key_bytes::text_of` of its key.
    pub dest_key: String,
    pub aggregation: TsAggregation,
    pub bucket_duration: u64, // ms
    pub align_timestamp: u64, // ms, default 0
}

/// Time series labels: insertion-ordered, so the order they were given in
/// survives replication, snapshots and DUMP (it was a hash map, whose order
/// differs per process, #612).
pub type Labels = indexmap::IndexMap<String, String, ahash::RandomState>;

/// The outcome of adding a sample to a time series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddResult {
    /// The sample was inserted or upserted with this timestamp.
    Added(u64),
    /// The sample was suppressed by the IGNORE filter; holds the series' last timestamp.
    Ignored(u64),
}

impl AddResult {
    pub fn timestamp(&self) -> u64 {
        match *self {
            AddResult::Added(ts) | AddResult::Ignored(ts) => ts,
        }
    }

    pub fn is_ignored(&self) -> bool {
        matches!(self, AddResult::Ignored(_))
    }
}

#[derive(Debug, Clone)]
pub struct TsInner {
    /// All samples: timestamp_ms → value.
    /// BTreeMap gives O(log N) insert + O(k) range scan for free.
    pub samples: BTreeMap<u64, f64>,

    /// Retention in milliseconds. 0 = keep forever.
    pub retention: u64,

    /// How to handle duplicate timestamps.
    pub duplicate_policy: DuplicatePolicy,

    /// Chunk size hint (we store it but use the BTreeMap regardless).
    pub chunk_size: usize,

    /// Made with `ENCODING UNCOMPRESSED`: for `TS.INFO` to say, the samples
    /// are stored one way.
    pub uncompressed: bool,

    /// User-defined label pairs, in the order they were given (TS.INFO,
    /// WITHLABELS, snapshots and DUMP keep it).
    pub labels: Labels,

    /// Compaction rules sourced from this series.
    pub rules: Vec<CompactionRule>,

    /// Max timestamp ever seen (for TS.GET and INCRBY/DECRBY).
    pub last_ts: Option<u64>,

    /// Just after the newest sample the retention has trimmed: it stays when
    /// `TS.DEL` of the newest samples or a longer retention moves the
    /// retention's window back. 0 if none was, and for a series that was
    /// loaded (snapshot, full sync, `RESTORE`): the window alone says it
    /// then. So a replica's can differ from its master's, and it decides
    /// only what a client's command may do.
    pub trimmed_to: u64,

    /// The series this one is a compaction of (`TS.CREATERULE`): `sourceKey`
    /// in `TS.INFO`, and where `LATEST` finds the bucket still open (#128).
    /// By name: `key_bytes::text_of` of its key.
    pub source: Option<String>,

    /// Maximum time difference in milliseconds for the IGNORE filter.
    pub ignore_max_time_diff: u64,

    /// Maximum absolute value difference for the IGNORE filter.
    pub ignore_max_val_diff: f64,
}

impl TsInner {
    pub fn new() -> Self {
        Self {
            samples: BTreeMap::new(),
            retention: 0,
            duplicate_policy: DuplicatePolicy::Last,
            chunk_size: 4096,
            uncompressed: false,
            labels: Labels::default(),
            rules: Vec::new(),
            last_ts: None,
            trimmed_to: 0,
            source: None,
            ignore_max_time_diff: 0,
            ignore_max_val_diff: 0.0,
        }
    }

    /// Checks whether an incoming sample should be ignored (suppressed) by the IGNORE filter.
    /// Returns `Some(max_timestamp)` if ignored, or `None` if it should be added.
    pub fn should_ignore(&self, ts: u64, value: f64, policy: &DuplicatePolicy) -> Option<u64> {
        if self.source.is_some() || *policy != DuplicatePolicy::Last {
            return None;
        }
        if self.ignore_max_time_diff == 0 && self.ignore_max_val_diff == 0.0 {
            return None;
        }
        let (&max_ts, &max_val) = self.samples.iter().next_back()?;
        if ts >= max_ts
            && (ts - max_ts) <= self.ignore_max_time_diff
            && (value - max_val).abs() <= self.ignore_max_val_diff
        {
            Some(max_ts)
        } else {
            None
        }
    }

    /// Add a sample, respecting duplicate policy and retention.
    /// Returns the timestamp actually stored, or an error string.
    pub fn add_sample(&mut self, ts: u64, value: f64) -> Result<AddResult, &'static str> {
        // Refused before anything changes: the trim below is a change too.
        if self.duplicate_policy == DuplicatePolicy::Block && self.samples.contains_key(&ts) {
            return Err(BLOCKED_DUPLICATE);
        }
        let policy = self.duplicate_policy.clone();
        if let Some(existing_ts) = self.should_ignore(ts, value, &policy) {
            return Ok(AddResult::Ignored(existing_ts));
        }
        self.add_sample_as(ts, value, &policy)
    }

    /// [`Self::add_sample`], with `policy` for a sample already at `ts` in
    /// place of the series' own: `TS.ADD … ON_DUPLICATE`, and `TS.INCRBY`,
    /// which replaces the latest value whatever the series' policy.
    pub fn add_sample_as(
        &mut self,
        ts: u64,
        value: f64,
        policy: &DuplicatePolicy,
    ) -> Result<AddResult, &'static str> {
        // Refused before anything changes: the trim below is a change too.
        if *policy == DuplicatePolicy::Block && self.samples.contains_key(&ts) {
            return Err(BLOCKED_DUPLICATE);
        }
        // Enforce retention: trim samples older than (ts - retention). A
        // series with compactions is trimmed once they have the sample, and
        // by whole buckets (`commands::ts::after_append`).
        if self.rules.is_empty() {
            self.trim_before(self.window_start(ts));
        }

        if let Some(&existing) = self.samples.get(&ts) {
            match policy {
                DuplicatePolicy::Block => return Err(BLOCKED_DUPLICATE),
                DuplicatePolicy::First => { /* keep existing, do nothing */ }
                DuplicatePolicy::Last => {
                    self.samples.insert(ts, value);
                }
                DuplicatePolicy::Min => {
                    self.samples.insert(ts, existing.min(value));
                }
                DuplicatePolicy::Max => {
                    self.samples.insert(ts, existing.max(value));
                }
                DuplicatePolicy::Sum => {
                    self.samples.insert(ts, existing + value);
                }
            }
        } else {
            self.samples.insert(ts, value);
        }

        if self.last_ts.map(|l| ts > l).unwrap_or(true) {
            self.last_ts = Some(ts);
        }
        Ok(AddResult::Added(ts))
    }

    /// The first timestamp the retention keeps with `newest` the newest
    /// sample: 0 without a retention.
    pub fn window_start(&self, newest: u64) -> u64 {
        if self.retention > 0 && newest >= self.retention {
            newest - self.retention + 1
        } else {
            0
        }
    }

    /// The first timestamp a reader is given. A series with compaction rules
    /// holds every bucket that overlaps the retention's window whole, so
    /// that it can be aggregated again: the samples of those buckets that are
    /// past the retention are kept from readers.
    pub fn visible_from(&self) -> u64 {
        match self.last_ts {
            Some(last) if !self.rules.is_empty() => self.window_start(last),
            _ => 0,
        }
    }

    /// How many samples are held for the compactions alone
    /// ([`Self::visible_from`]).
    pub fn held_back(&self) -> usize {
        self.samples.range(..self.visible_from()).count()
    }

    /// Trim the samples before `from`.
    pub fn trim_before(&mut self, from: u64) {
        // Only trim if the oldest entry is actually expired
        // This avoids a full scan when the tree is clean
        if self
            .samples
            .first_key_value()
            .is_none_or(|(&oldest, _)| oldest >= from)
        {
            return;
        }
        // split_off gives us O(log N) to find the cutoff point,
        // then we discard the left side
        let keep = self.samples.split_off(&from);
        if let Some((&newest, _)) = self.samples.last_key_value() {
            self.trimmed_to = self.trimmed_to.max(newest + 1);
        }
        self.samples = keep;
    }

    /// Current wall-clock time in milliseconds.
    pub fn now_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

impl Default for TsInner {
    fn default() -> Self {
        Self::new()
    }
}

// ── HashInner — hash with per-field TTLs ──────────────────────────────────────
//
// This backs `KiviDBValue::HashEx`, the field-TTL-aware hash variant introduced
// for Redis 7.4+ commands (HEXPIRE, HTTL, HPERSIST, HGETDEL, HGETEX, HSETEX).
//
// Why a separate variant rather than retrofitting `KiviDBValue::Hash`:
// hashes that never use field TTLs pay nothing — same memory layout, same
// snapshot bytes, same hot-path code. A hash transitions to `HashEx` only
// when HEXPIRE/HEXPIREAT/HPEXPIRE/HPEXPIREAT/HSETEX is called on it. From
// then on it stays `HashEx` until the key is DELed.
//
// Expiry: `field_expiry::expire_due` is the one place a field past its
//   deadline is removed, and its removal propagated.
pub use crate::hash_fields::HashFields;

/// A hash field's deadline: milliseconds since the Unix epoch, by the wall
/// clock, as Redis keeps it and as every file, payload and stream carries it.
///
/// Kept as the number it came as, never converted: a deadline given as
/// `HPEXPIREAT t` reads back as `t` through `DUMP` and `RESTORE`, `MIGRATE`,
/// a snapshot, the AOF and a replica's sync and stream (#594). They were kept
/// as monotonic `Instant`s and converted to and from Unix milliseconds by
/// reading both clocks each time, and a round trip could land on the next
/// millisecond; a relative one was sent to replicas worked out apart from
/// the master's own, up to 1 ms earlier (#489). Eight bytes, where an
/// `Instant` takes sixteen.
///
/// The deadline follows the wall clock, as a key's does here and as both do
/// in Redis: a field set to go at 12:00 goes when the clock says 12:00, and
/// a clock set back or forward moves when fields go with it. A time to live
/// (`HPEXPIRE`, `EX`, `PX`) is turned into a deadline by the clock as it is
/// when it is given.
pub type FieldDeadline = u64;

/// Now, as hash field deadlines are compared with it: Unix milliseconds by
/// the wall clock; a script's frozen time inside a script, as Redis's
/// `commandTimeSnapshot`.
#[inline]
pub fn field_now() -> FieldDeadline {
    crate::script_clock::wall_ms_now()
}

/// The moment one query judges hash field deadlines by: [`field_now`], read
/// the first time a document needs it and kept, so that every document of
/// the query is seen at the same moment (one whose field ends mid-query is
/// not shown to half of it), and so that a query over hashes with no field
/// TTL reads no clock at all.
#[derive(Default)]
pub struct QueryClock(std::cell::Cell<FieldDeadline>);

impl QueryClock {
    pub const fn new() -> Self {
        Self(std::cell::Cell::new(0))
    }

    #[inline]
    pub fn get(&self) -> FieldDeadline {
        match self.0.get() {
            0 => {
                let now = field_now();
                self.0.set(now);
                now
            }
            now => now,
        }
    }
}

/// Whether a field whose deadline is `at` is due at `now`: past it, not at
/// it. A field lives through the millisecond it ends in, as a key does
/// (`helpers::is_past`) and as Redis's `hashTypeGetValue` has it, so never
/// for less than it was given. A deadline given that has already come
/// (`at <= now`) deletes the field at once all the same, as Redis's
/// `checkAlreadyExpired` does.
#[inline(always)]
pub fn field_due(at: FieldDeadline, now: FieldDeadline) -> bool {
    at < now
}

/// The deadlines of a hash's fields, with the earliest of them kept, so that
/// a command on a hash with field TTLs learns whether one is due without
/// looking at each (#415).
///
/// What is kept is a bound never later than the earliest deadline, and
/// whether it is that deadline exactly. A deadline set at or before it is
/// the new earliest, exactly. Taking away or putting off the deadline the
/// bound is leaves the bound where it was, earlier than it need be, and no
/// longer exact: [`Expiries::has_due`] then looks at them all, once, and
/// keeps what it found. A bound too early costs that one look, never a field
/// missed. Read through `Deref`; written only through the methods here,
/// which keep the bound.
pub struct Expiries {
    /// By field name: its bytes, as the hash keeps it.
    times: ahash::AHashMap<Box<[u8]>, FieldDeadline>,
    /// The bound, [`deadline_bound`] of a moment no deadline is earlier
    /// than, shifted up one bit, and in the lowest bit whether some field's
    /// deadline is that moment. One word, so that the two are read and
    /// written together.
    earliest: std::sync::atomic::AtomicU64,
}

/// The bound of `Expiries` when there is no deadline.
const NO_DEADLINE: u64 = u64::MAX >> 1;

/// What `Expiries` keeps of a deadline: the deadline, or for one further out
/// than 63 bits hold (only a file from elsewhere has one), the furthest they
/// do: earlier than the deadline, never later, and either way not one `now`
/// reaches.
fn deadline_bound(at: FieldDeadline) -> u64 {
    at.min(NO_DEADLINE - 1)
}

fn pack(bound: u64, exact: bool) -> u64 {
    (bound << 1) | u64::from(exact)
}

fn unpack(word: u64) -> (u64, bool) {
    (word >> 1, word & 1 == 1)
}

impl Expiries {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            times: ahash::AHashMap::with_capacity(capacity),
            earliest: std::sync::atomic::AtomicU64::new(pack(NO_DEADLINE, false)),
        }
    }

    /// Set `field`'s deadline.
    pub fn insert(&mut self, field: impl AsRef<[u8]>, at: FieldDeadline) -> Option<FieldDeadline> {
        let field = field.as_ref();
        let (bound, exact) = unpack(*self.earliest.get_mut());
        let new = deadline_bound(at);
        // A deadline set again takes no new name.
        let old = match self.times.get_mut(field) {
            Some(kept) => Some(std::mem::replace(kept, at)),
            None => self.times.insert(Box::from(field), at),
        };
        let moved_the_bound = old.is_some_and(|old| deadline_bound(old) == bound);
        *self.earliest.get_mut() = if new <= bound {
            // Exact unless the deadline is past what the bound holds.
            pack(new, new == at)
        } else {
            pack(bound, exact && !moved_the_bound)
        };
        old
    }

    /// `field`'s deadline, if it has one.
    #[inline]
    pub fn get(&self, field: &(impl AsRef<[u8]> + ?Sized)) -> Option<&FieldDeadline> {
        self.times.get(field.as_ref())
    }

    /// Whether `field` has a deadline.
    #[inline]
    pub fn contains_key(&self, field: &(impl AsRef<[u8]> + ?Sized)) -> bool {
        self.times.contains_key(field.as_ref())
    }

    /// Take `field`'s deadline away.
    pub fn remove(&mut self, field: &(impl AsRef<[u8]> + ?Sized)) -> Option<FieldDeadline> {
        let old = self.times.remove(field.as_ref())?;
        let (bound, exact) = unpack(*self.earliest.get_mut());
        if exact && deadline_bound(old) == bound {
            *self.earliest.get_mut() = pack(bound, false);
        }
        Some(old)
    }

    pub fn clear(&mut self) {
        self.times.clear();
        *self.earliest.get_mut() = pack(NO_DEADLINE, false);
    }

    /// Whether a deadline is due at `now` ([`field_due`]). Only the clock:
    /// what is done about it is `field_expiry::policy`'s to say. Looks at
    /// no deadline while the bound is not due, or is a deadline and due;
    /// otherwise at all of them, once, keeping the earliest.
    #[inline]
    pub fn has_due(&self, now: FieldDeadline) -> bool {
        if self.times.is_empty() {
            return false;
        }
        let (bound, exact) = unpack(self.earliest.load(std::sync::atomic::Ordering::Relaxed));
        if !field_due(bound, now) {
            return false;
        }
        exact || self.look_for_due(now)
    }

    #[cold]
    #[inline(never)]
    fn look_for_due(&self, now: FieldDeadline) -> bool {
        let earliest = self.times.values().min().copied();
        // Nothing can be set or taken away meanwhile: that takes the hash's
        // lock for writing, and this has it for reading.
        if let Some(earliest) = earliest {
            let bound = deadline_bound(earliest);
            self.earliest.store(
                pack(bound, bound == earliest),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        earliest.is_some_and(|earliest| field_due(earliest, now))
    }
}

impl Default for Expiries {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for Expiries {
    fn clone(&self) -> Self {
        Self {
            times: self.times.clone(),
            earliest: std::sync::atomic::AtomicU64::new(
                self.earliest.load(std::sync::atomic::Ordering::Relaxed),
            ),
        }
    }
}

impl std::ops::Deref for Expiries {
    type Target = ahash::AHashMap<Box<[u8]>, FieldDeadline>;

    fn deref(&self) -> &Self::Target {
        &self.times
    }
}

impl std::ops::Index<&str> for Expiries {
    type Output = FieldDeadline;

    /// The deadline of the field named `field`, which must have one.
    fn index(&self, field: &str) -> &FieldDeadline {
        self.get(field).expect("no deadline")
    }
}

impl std::fmt::Debug for Expiries {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.times.fmt(f)
    }
}

impl<F: AsRef<[u8]>> FromIterator<(F, FieldDeadline)> for Expiries {
    fn from_iter<I: IntoIterator<Item = (F, FieldDeadline)>>(iter: I) -> Self {
        let mut out = Self::new();
        for (field, at) in iter {
            out.insert(field.as_ref(), at);
        }
        out
    }
}

pub struct HashInner {
    pub fields: HashFields,
    pub expiries: Expiries,
}

impl HashInner {
    pub fn new() -> Self {
        Self {
            fields: HashFields::default(),
            expiries: Expiries::new(),
        }
    }

    /// Construct from an existing field map (used when upgrading a plain
    /// Hash to a HashEx the first time HEXPIRE is called on it).
    pub fn from_fields(fields: HashFields) -> Self {
        Self {
            fields,
            expiries: Expiries::new(),
        }
    }

    /// True when the field has an expiry that has already elapsed.
    /// False if no expiry is set, or the expiry is still in the future,
    /// or the field doesn't exist. Never while this thread loads a dataset,
    /// replays the AOF, or applies its master's stream with fields held
    /// (`expiry::fields_held`): the writes that follow were made while the
    /// field lived, and the `HDEL` that follows says when it went.
    #[inline]
    pub fn is_field_expired(&self, field: &(impl AsRef<[u8]> + ?Sized)) -> bool {
        match self.expiries.get(field.as_ref()) {
            Some(exp) => {
                field_due(*exp, field_now())
                    && !crate::expiry::replaying()
                    && !crate::expiry::fields_held()
            }
            None => false,
        }
    }

    /// Whether a field's deadline is due at `now` ([`field_due`]). Only the
    /// clock: what is done about it is `field_expiry::policy`'s to say.
    #[inline]
    pub fn has_due(&self, now: FieldDeadline) -> bool {
        self.expiries.has_due(now)
    }

    /// The fields not due at `now`, or that have no deadline: what a reader
    /// is shown of a hash whose due fields are left in place.
    #[cold]
    pub fn live_fields(&self, now: FieldDeadline) -> HashFields {
        // Room for those that stay, and no more: a table is made a table
        // at once, and not with room for fields it will not hold.
        let due = self
            .expiries
            .values()
            .filter(|at| field_due(**at, now))
            .count();
        let mut live = HashFields::with_capacity(self.fields.len().saturating_sub(due));
        for (field, value) in self.fields.iter() {
            if self
                .expiries
                .get(field)
                .is_none_or(|at| !field_due(*at, now))
            {
                live.insert_bytes(field, &value);
            }
        }
        live
    }

    /// The fields a reader is shown at `now`: those due left out, unless
    /// this thread keeps them (`field_expiry::policy` is `Keep`). Nothing is
    /// removed, and the fields are copied only when one is due.
    #[inline]
    pub fn shown(&self, now: FieldDeadline) -> std::borrow::Cow<'_, HashFields> {
        if self.has_due(now) && !crate::field_expiry::due_fields_kept() {
            std::borrow::Cow::Owned(self.live_fields(now))
        } else {
            std::borrow::Cow::Borrowed(&self.fields)
        }
    }

    /// Whether [`Self::shown`] leaves `field` out at `now`.
    #[inline]
    pub fn hides(&self, field: &(impl AsRef<[u8]> + ?Sized), now: FieldDeadline) -> bool {
        self.has_due(now)
            && !crate::field_expiry::due_fields_kept()
            && self
                .expiries
                .get(field.as_ref())
                .is_some_and(|at| field_due(*at, now))
    }

    /// Remove a field's value AND its expiry entry. Whether the field
    /// existed.
    pub fn evict_field(&mut self, field: &(impl AsRef<[u8]> + ?Sized)) -> bool {
        self.expiries.remove(field);
        self.fields.remove(field)
    }

    /// [`Self::evict_field`], handing the value to `f` on its way out.
    pub fn take_field_with<R>(
        &mut self,
        field: &(impl AsRef<[u8]> + ?Sized),
        f: impl FnOnce(&[u8]) -> R,
    ) -> Option<R> {
        self.expiries.remove(field);
        self.fields.take_with(field, f)
    }

    /// Remove every field past its deadline, telling no one. For tests: a
    /// server removes them through `field_expiry`, which propagates them.
    #[cfg(test)]
    pub fn sweep_expired(&mut self) -> usize {
        if self.expiries.is_empty() || crate::expiry::replaying() || crate::expiry::fields_held() {
            return 0;
        }
        let now = field_now();
        let due: Vec<Box<[u8]>> = self
            .expiries
            .iter()
            .filter(|(_, at)| field_due(**at, now))
            .map(|(field, _)| field.clone())
            .collect();
        for field in &due {
            self.evict_field(&field[..]);
        }
        due.len()
    }

    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

impl Default for HashInner {
    fn default() -> Self {
        Self::new()
    }
}

// ── SetInner — set with per-member TTLs ───────────────────────────────────────
//
// This backs `KiviDBValue::SetEx`, the set of Redis 8.12's member expiration
// (`SEXPIRE`, `SPEXPIRE`, `SEXPIREAT`, `SPEXPIREAT`, `SPERSIST`, `SADDEX`).
// As with `HashEx`, a set that never has a member TTL is a plain `Set`: same
// memory, same snapshot bytes, same code. A set becomes a `SetEx` when a
// member first gets a TTL, and stays one until the key goes, as Redis's
// keeps its `listpackex` encoding after `SPERSIST`.
//
// The deadlines are kept as a hash field's are ([`FieldDeadline`], Unix
// milliseconds as given), and `field_expiry::expire_due` is the one place a
// member past its deadline is removed and its removal propagated.

/// A set whose members may have their own deadlines.
pub struct SetInner {
    pub members: crate::member_set::MemberSet,
    /// By member: its bytes, as the set holds them.
    pub expiries: Expiries,
}

impl SetInner {
    pub fn new() -> Self {
        Self::from_members(crate::member_set::MemberSet::new())
    }

    /// A set of `members`, none of them with a deadline (a plain set given
    /// its first member TTL).
    pub fn from_members(members: crate::member_set::MemberSet) -> Self {
        Self {
            members,
            expiries: Expiries::new(),
        }
    }

    /// Every member, due or not.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Whether a member's deadline is due at `now` ([`field_due`]). Only the
    /// clock: what is done about it is `field_expiry::policy`'s to say.
    #[inline]
    pub fn has_due(&self, now: FieldDeadline) -> bool {
        self.expiries.has_due(now)
    }

    /// Whether `member` has a deadline that is due at `now`.
    #[inline]
    pub fn is_due(&self, member: &[u8], now: FieldDeadline) -> bool {
        self.expiries
            .get(member)
            .is_some_and(|at| field_due(*at, now))
    }

    /// The members due at `now`.
    pub fn due_members(&self, now: FieldDeadline) -> Vec<Box<[u8]>> {
        self.expiries
            .iter()
            .filter(|(_, at)| field_due(**at, now))
            .map(|(member, _)| member.clone())
            .collect()
    }

    /// The members not due at `now`: what a reader is shown of a set whose
    /// due members are left in place.
    #[cold]
    pub fn live_members(&self, now: FieldDeadline) -> crate::member_set::MemberSet {
        let due = self
            .expiries
            .values()
            .filter(|at| field_due(**at, now))
            .count();
        let mut live =
            crate::member_set::MemberSet::with_capacity(self.members.len().saturating_sub(due));
        self.members.for_each(|member| {
            if !self.is_due(member, now) {
                live.insert_bytes(member);
            }
        });
        live
    }

    /// The members a reader is shown at `now`: those due left out, unless
    /// this thread keeps them (`field_expiry::policy` is `Keep`). Nothing is
    /// removed, and the members are copied only when one is due.
    #[inline]
    pub fn shown(&self, now: FieldDeadline) -> std::borrow::Cow<'_, crate::member_set::MemberSet> {
        if self.has_due(now) && !crate::field_expiry::due_fields_kept() {
            std::borrow::Cow::Owned(self.live_members(now))
        } else {
            std::borrow::Cow::Borrowed(&self.members)
        }
    }

    /// How many members [`Self::shown`] shows at `now`.
    pub fn shown_len(&self, now: FieldDeadline) -> usize {
        if self.has_due(now) && !crate::field_expiry::due_fields_kept() {
            let due = self
                .expiries
                .values()
                .filter(|at| field_due(**at, now))
                .count();
            self.members.len().saturating_sub(due)
        } else {
            self.members.len()
        }
    }

    /// Whether [`Self::shown`] leaves `member` out at `now`.
    #[inline]
    pub fn hides(&self, member: &[u8], now: FieldDeadline) -> bool {
        self.has_due(now) && !crate::field_expiry::due_fields_kept() && self.is_due(member, now)
    }

    /// Remove a member and its deadline. Whether the member was there.
    pub fn remove(&mut self, member: &[u8]) -> bool {
        self.expiries.remove(member);
        self.members.remove(member)
    }

    /// The deadline of the member `member`, if it has one.
    #[inline]
    pub fn deadline(&self, member: &[u8]) -> Option<FieldDeadline> {
        self.expiries.get(member).copied()
    }

    /// The earliest deadline of a member, if any has one.
    pub fn earliest(&self) -> Option<FieldDeadline> {
        self.expiries.values().min().copied()
    }
}

impl Default for SetInner {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for SetInner {
    fn clone(&self) -> Self {
        Self {
            members: self.members.clone(),
            expiries: self.expiries.clone(),
        }
    }
}

// ── Array — Redis 8.8 sparse array type (AR* commands) ───────────────────────

/// `array-slice-size`: how many indices one slice of an array covers, for
/// arrays made from now on (an array keeps the size it was made with).
pub static ARRAY_SLICE_SIZE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4096);
/// `array-sparse-kmax`: a sparse slice holds at most this many elements, and
/// one more makes it dense. 0: slices are always dense.
pub static ARRAY_SPARSE_KMAX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(10);
/// `array-sparse-kmin`: a dense slice left with this many elements or fewer
/// may become sparse again.
pub static ARRAY_SPARSE_KMIN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

fn array_kmax() -> u32 {
    ARRAY_SPARSE_KMAX.load(std::sync::atomic::Ordering::Relaxed)
}

fn array_kmin() -> u32 {
    ARRAY_SPARSE_KMIN.load(std::sync::atomic::Ordering::Relaxed)
}

/// How Redis would hold one slice of an array: what `ARINFO FULL` reports.
///
/// The elements themselves are in [`ArrayInner::entries`]. This is only the
/// shape Redis's `sparsearray.c` would have given the slice, kept as it
/// would keep it: a sparse slice (a sorted list with room for `cap`) turns
/// dense once it would pass `array-sparse-kmax` elements; a dense one (a
/// window of `winsize` slots from `offset`) grows by powers of two, and turns
/// sparse again when a deletion leaves it with `array-sparse-kmin` or fewer
/// and that saves memory. Which a slice is depends on how it got there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArraySliceShape {
    Sparse { cap: u32 },
    Dense { offset: u32, winsize: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct ArraySlice {
    pub count: u32,
    pub shape: ArraySliceShape,
}

/// Redis's initial dense window.
const AR_SLICE_MIN_ALLOC: u32 = 8;
/// `sizeof(arSlice)` on a 64-bit build.
const AR_SLICE_HEADER: usize = 32;

/// Highest addressable array index: 2^64 - 2, as in Redis.
///
/// An index (or a length) past `i64::MAX` is sent back as Redis sends it, a
/// big number in RESP3 and its digits as a bulk string in RESP2 (see
/// `resp_unsigned` in `commands/array.rs`). `ARSET` stopped at `i64::MAX`
/// while `ARMSET` went on to here, and `ARLEN` wrapped to a negative number
/// past it (#554). 2^64 - 1 is where an exhausted insert cursor stands.
pub const ARRAY_MAX_INDEX: u64 = u64::MAX - 1;

/// The inner data for an Array key.
///
/// Arrays are *sparse*: `ARSET k 1000000 v` stores one element, not a million.
/// Writes go to arbitrary indices, and the range commands (`ARGETRANGE`,
/// `ARSCAN`, `ARGREP`, `AROP`, `ARDELRANGE`) all document complexity
/// proportional to the number of *existing* elements touched rather than to the
/// numeric span of the requested range.
#[derive(Clone)]
pub struct ArrayInner {
    /// Sparse index → value.
    ///
    /// A `BTreeMap` rather than Redis's slice directory: ordered iteration gives
    /// the range commands their documented "proportional to existing elements"
    /// behaviour directly, and `range()` makes a bounded sub-scan O(log N + M)
    /// instead of requiring a slice walk. The cost versus real slices is per-
    /// element overhead on dense arrays, which is the trade this codebase
    /// already makes elsewhere (see `SortedSetInner`).
    pub entries: BTreeMap<u64, Arc<[u8]>>,
    /// Index the next `ARINSERT` / `ARRING` will write to. Advanced by those two
    /// commands, repositioned by `ARSEEK`, reported by `ARNEXT`. A value greater
    /// than [`ARRAY_MAX_INDEX`] means the cursor is exhausted — `ARNEXT` replies
    /// null and a further `ARINSERT` errors rather than silently wrapping.
    pub next_insert: u64,
    /// Ring window size set by `ARRING`. `None` for a plain array. Once set,
    /// `ARRING` writes at `next_insert % ring_size` so newer values overwrite
    /// older ones in a fixed-size window.
    pub ring_size: Option<u64>,
    /// The slices Redis would hold, by slice number (see [`ArraySlice`]).
    pub slices: BTreeMap<u64, ArraySlice>,
    /// `array-slice-size` when the array was made.
    pub slice_size: u32,
}

impl Default for ArrayInner {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            next_insert: 0,
            ring_size: None,
            slices: BTreeMap::new(),
            slice_size: ARRAY_SLICE_SIZE.load(std::sync::atomic::Ordering::Relaxed),
        }
    }
}

impl ArrayInner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of non-empty elements — `ARCOUNT`.
    #[inline]
    pub fn count(&self) -> u64 {
        self.entries.len() as u64
    }

    /// Highest occupied index + 1, or 0 when empty — `ARLEN`.
    #[inline]
    pub fn len(&self) -> u64 {
        self.entries
            .last_key_value()
            .map(|(&idx, _)| idx + 1)
            .unwrap_or(0)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when the insert cursor can no longer produce a valid index.
    #[inline]
    pub fn cursor_exhausted(&self) -> bool {
        self.next_insert > ARRAY_MAX_INDEX
    }

    /// Store `value` at `idx`. Returns true when the slot was previously empty —
    /// this is what `ARSET`/`ARMSET` count for their integer reply.
    #[inline]
    pub fn set(&mut self, idx: u64, value: Arc<[u8]>) -> bool {
        if !self.entries.contains_key(&idx) {
            self.shape_insert(idx);
        }
        self.entries.insert(idx, value).is_none()
    }

    fn slice_of(&self, idx: u64) -> (u64, u32) {
        let size = u64::from(self.slice_size.max(1));
        (idx / size, (idx % size) as u32)
    }

    /// The offsets of the first and last elements in slice `id`.
    fn slice_bounds(&self, id: u64) -> Option<(u32, u32)> {
        let size = u64::from(self.slice_size.max(1));
        let range = self.entries.range(id * size..(id + 1).saturating_mul(size));
        let mut keys = range.map(|(&idx, _)| (idx % size) as u32);
        let first = keys.next()?;
        Some((first, keys.next_back().unwrap_or(first)))
    }

    fn dense_new(&self, rel: u32) -> ArraySliceShape {
        let winsize = AR_SLICE_MIN_ALLOC.min(self.slice_size);
        let offset = rel.min(self.slice_size - winsize);
        ArraySliceShape::Dense { offset, winsize }
    }

    /// `arSparsePromote`: the dense window a sparse slice becomes.
    fn promoted(&self, id: u64) -> ArraySliceShape {
        let Some((min, max)) = self.slice_bounds(id) else {
            return self.dense_new(0);
        };
        let size = self.slice_size;
        let winsize = (max - min + 1).next_power_of_two().max(AR_SLICE_MIN_ALLOC);
        if winsize >= size {
            return ArraySliceShape::Dense {
                offset: 0,
                winsize: size,
            };
        }
        ArraySliceShape::Dense {
            offset: min.min(size - winsize),
            winsize,
        }
    }

    /// `arSliceDenseGrowIfNeeded`.
    fn grown(&self, offset: u32, winsize: u32, rel: u32) -> ArraySliceShape {
        let size = self.slice_size;
        if rel >= offset + winsize {
            let mut w = winsize;
            while rel >= offset + w && w < size {
                w <<= 1;
            }
            if w >= size {
                return ArraySliceShape::Dense {
                    offset: 0,
                    winsize: size,
                };
            }
            return ArraySliceShape::Dense {
                offset: offset.min(size - w),
                winsize: w,
            };
        }
        if rel < offset {
            let end = offset + winsize;
            let w = (end - rel)
                .next_power_of_two()
                .max(AR_SLICE_MIN_ALLOC)
                .min(size);
            let offset = if w == size { 0 } else { end.saturating_sub(w) };
            return ArraySliceShape::Dense { offset, winsize: w };
        }
        ArraySliceShape::Dense { offset, winsize }
    }

    /// An element is about to be added at the empty `idx` (`arSet`).
    fn shape_insert(&mut self, idx: u64) {
        let (id, rel) = self.slice_of(idx);
        let kmax = array_kmax();
        let slice = match self.slices.get(&id) {
            Some(slice) => *slice,
            None => ArraySlice {
                count: 0,
                shape: if kmax > 0 {
                    ArraySliceShape::Sparse { cap: kmax.min(4) }
                } else {
                    self.dense_new(rel)
                },
            },
        };
        let shape = match slice.shape {
            ArraySliceShape::Dense { offset, winsize } => self.grown(offset, winsize, rel),
            ArraySliceShape::Sparse { .. } if slice.count >= kmax => match self.promoted(id) {
                ArraySliceShape::Dense { offset, winsize } => self.grown(offset, winsize, rel),
                sparse => sparse,
            },
            ArraySliceShape::Sparse { cap } if slice.count >= cap => ArraySliceShape::Sparse {
                cap: (cap * 2).min(kmax),
            },
            sparse => sparse,
        };
        self.slices.insert(
            id,
            ArraySlice {
                count: slice.count + 1,
                shape,
            },
        );
    }

    /// `n` elements have gone from slice `id`: it goes when empty, and a
    /// dense one may become sparse (`arDenseMaybeDemote`).
    fn shape_removed(&mut self, id: u64, n: u32) {
        let Some(slice) = self.slices.get_mut(&id) else {
            return;
        };
        slice.count = slice.count.saturating_sub(n);
        if slice.count == 0 {
            self.slices.remove(&id);
            return;
        }
        let (kmax, kmin) = (array_kmax(), array_kmin());
        let ArraySliceShape::Dense { winsize, .. } = slice.shape else {
            return;
        };
        let pointer = std::mem::size_of::<usize>();
        let sparse_bytes = |cap: u32| {
            let offsets = cap as usize * 2;
            let padding = (pointer - offsets % pointer) % pointer;
            AR_SLICE_HEADER + offsets + padding + cap as usize * pointer
        };
        let dense_bytes = AR_SLICE_HEADER + winsize as usize * pointer;
        if kmax == 0
            || slice.count > kmin
            || slice.count > kmax
            || winsize == AR_SLICE_MIN_ALLOC
            || winsize < 4 * kmin
            || dense_bytes < sparse_bytes(kmin) * 5 / 4
        {
            return;
        }
        slice.shape = ArraySliceShape::Sparse { cap: kmin };
    }

    /// Before values are written to every index from `lo` to `hi`: a slice
    /// they would take past `array-sparse-kmax` is made dense first, as
    /// Redis's `arMayPromoteToDenseForRangeSet` does for a bulk `ARSET` or
    /// `ARINSERT`.
    pub fn promote_for_range(&mut self, lo: u64, hi: u64) {
        let kmax = array_kmax();
        if kmax == 0 || lo > hi {
            return;
        }
        let size = u64::from(self.slice_size.max(1));
        for id in lo / size..=hi / size {
            let start = if id == lo / size { lo % size } else { 0 } as u32;
            let end = if id == hi / size { hi % size } else { size - 1 } as u32;
            let span = end - start + 1;
            match self.slices.get(&id).copied() {
                None if span > kmax => {
                    let shape = self.dense_new(start);
                    self.slices.insert(id, ArraySlice { count: 0, shape });
                }
                Some(ArraySlice {
                    count,
                    shape: ArraySliceShape::Sparse { .. },
                }) => {
                    let base = id * size;
                    let existing = self
                        .entries
                        .range(base + u64::from(start)..=base + u64::from(end))
                        .count() as u32;
                    if span > kmax || count + (span - existing) > kmax {
                        let shape = self.promoted(id);
                        self.slices.insert(id, ArraySlice { count, shape });
                    }
                }
                _ => {}
            }
        }
    }

    #[inline]
    pub fn get(&self, idx: u64) -> Option<&Arc<[u8]>> {
        self.entries.get(&idx)
    }

    /// Remove the element at `idx`. Returns true when something was removed.
    #[inline]
    pub fn del(&mut self, idx: u64) -> bool {
        if self.entries.remove(&idx).is_none() {
            return false;
        }
        let (id, _) = self.slice_of(idx);
        self.shape_removed(id, 1);
        true
    }

    /// Remove every element from `lo` to `hi`: how many there were. A slice
    /// is looked at for becoming sparse once, when its part of the range is
    /// gone (`arDeleteRange`), not after each element.
    pub fn del_range(&mut self, lo: u64, hi: u64) -> u64 {
        if lo > hi {
            return 0;
        }
        let doomed: Vec<u64> = self.entries.range(lo..=hi).map(|(&idx, _)| idx).collect();
        let mut per_slice: BTreeMap<u64, u32> = BTreeMap::new();
        for idx in &doomed {
            self.entries.remove(idx);
            *per_slice.entry(self.slice_of(*idx).0).or_default() += 1;
        }
        for (id, n) in per_slice {
            self.shape_removed(id, n);
        }
        doomed.len() as u64
    }
}

#[derive(Clone)]
pub enum KiviDBValue {
    String(SharedBytes),
    List(Arc<RwLock<ListValues>>),
    Hash(Arc<RwLock<HashFields>>),
    Json(Arc<RwLock<crate::json_tree::Value>>),
    Set(Arc<RwLock<crate::member_set::MemberSet>>),
    VectorSet(Arc<RwLock<VectorSetInner>>),
    SortedSet(Arc<RwLock<SortedSetInner>>),
    Stream(Arc<RwLock<StreamInner>>),
    TimeSeries(Arc<RwLock<TsInner>>),
    HashEx(Arc<RwLock<HashInner>>),
    Array(Arc<RwLock<ArrayInner>>),
    /// The probabilistic types (`BF.*`; see [`crate::sketch`]).
    Sketch(Arc<RwLock<crate::sketch::Sketch>>),
    /// A set whose members may have their own TTLs ([`SetInner`]).
    SetEx(Arc<RwLock<SetInner>>),
}

impl KiviDBValue {
    /// A copy of the value that shares nothing with it.
    ///
    /// `clone()` is a second handle on the same list, hash or set — which is
    /// what moving a value from one key to another wants, and not what
    /// `COPY` wants: `COPY a b` made `b` the same list as `a`, and a push to
    /// either was a push to both.
    pub fn deep_clone(&self) -> Self {
        fn fresh<T: Clone>(shared: &Arc<RwLock<T>>) -> Arc<RwLock<T>> {
            Arc::new(RwLock::new(shared.read().clone()))
        }
        match self {
            // Shared: bytes are written in place only by their one holder
            // (`SharedBytes::is_unique`), so a write to either key copies them.
            KiviDBValue::String(bytes) => KiviDBValue::String(bytes.clone()),
            KiviDBValue::List(list) => KiviDBValue::List(fresh(list)),
            // Through `hash_fields::shared`, as every hash made whole: a
            // copy's table is handed to the background if it needs it.
            KiviDBValue::Hash(hash) => {
                KiviDBValue::Hash(crate::hash_fields::shared(hash.read().clone()))
            }
            KiviDBValue::Json(json) => KiviDBValue::Json(fresh(json)),
            // Through `member_set::shared`, as every set made whole: a
            // copy's table is handed to the background if it needs it.
            KiviDBValue::Set(set) => {
                KiviDBValue::Set(crate::member_set::shared(set.read().clone()))
            }
            KiviDBValue::VectorSet(set) => KiviDBValue::VectorSet(fresh(set)),
            // Through `sorted_set::shared`, as every sorted set made whole.
            KiviDBValue::SortedSet(zset) => {
                KiviDBValue::SortedSet(crate::sorted_set::shared(zset.read().clone()))
            }
            KiviDBValue::Stream(stream) => KiviDBValue::Stream(fresh(stream)),
            KiviDBValue::TimeSeries(series) => KiviDBValue::TimeSeries(fresh(series)),
            KiviDBValue::HashEx(hash) => {
                let hash = hash.read();
                KiviDBValue::HashEx(crate::hash_fields::shared_ex(HashInner {
                    fields: hash.fields.clone(),
                    expiries: hash.expiries.clone(),
                }))
            }
            KiviDBValue::Array(array) => KiviDBValue::Array(fresh(array)),
            // A filter of its own whose layers share their bytes with the
            // original's until either is written to, which then copies the
            // layer it writes, with memory asked for, not assumed: a copy of
            // a large filter costs nothing here, and cannot abort.
            KiviDBValue::Sketch(sketch) => KiviDBValue::Sketch(fresh(sketch)),
            KiviDBValue::SetEx(set) => {
                KiviDBValue::SetEx(crate::member_set::shared_ex(set.read().clone()))
            }
        }
    }

    /// A list, set, sorted set, hash or vector set with nothing left in it.
    /// Such a key does not exist as far as Redis is concerned: the command
    /// that removes the last element removes the key. (A stream is different:
    /// it can be empty and still be there.)
    pub fn is_empty_collection(&self) -> bool {
        match self {
            KiviDBValue::List(list) => list.read().is_empty(),
            KiviDBValue::Set(set) => set.read().is_empty(),
            KiviDBValue::SortedSet(zset) => zset.read().is_empty(),
            KiviDBValue::Hash(hash) => hash.read().is_empty(),
            KiviDBValue::HashEx(hash) => hash.read().is_empty(),
            KiviDBValue::SetEx(set) => set.read().is_empty(),
            KiviDBValue::VectorSet(vset) => vset.read().entries.is_empty(),
            KiviDBValue::String(_)
            | KiviDBValue::Json(_)
            | KiviDBValue::Stream(_)
            | KiviDBValue::TimeSeries(_)
            | KiviDBValue::Array(_)
            | KiviDBValue::Sketch(_) => false,
        }
    }

    /// Whether `self` and `other` are the very same value, not equal ones:
    /// a value replaced whole is another value, one changed in place is not.
    pub fn same_value(&self, other: &Self) -> bool {
        use KiviDBValue::*;
        match (self, other) {
            (String(a), String(b)) => SharedBytes::ptr_eq(a, b),
            (List(a), List(b)) => Arc::ptr_eq(a, b),
            (Hash(a), Hash(b)) => Arc::ptr_eq(a, b),
            (Json(a), Json(b)) => Arc::ptr_eq(a, b),
            (Set(a), Set(b)) => Arc::ptr_eq(a, b),
            (VectorSet(a), VectorSet(b)) => Arc::ptr_eq(a, b),
            (SortedSet(a), SortedSet(b)) => Arc::ptr_eq(a, b),
            (Stream(a), Stream(b)) => Arc::ptr_eq(a, b),
            (TimeSeries(a), TimeSeries(b)) => Arc::ptr_eq(a, b),
            (HashEx(a), HashEx(b)) => Arc::ptr_eq(a, b),
            (Array(a), Array(b)) => Arc::ptr_eq(a, b),
            (Sketch(a), Sketch(b)) => Arc::ptr_eq(a, b),
            (SetEx(a), SetEx(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            KiviDBValue::String(_) => "string",
            KiviDBValue::List(_) => "list",
            KiviDBValue::Hash(_) => "hash",
            KiviDBValue::Json(_) => "ReJSON-RL",
            KiviDBValue::Set(_) => "set",
            KiviDBValue::VectorSet(_) => "vectorset",
            KiviDBValue::SortedSet(_) => "zset",
            KiviDBValue::Stream(_) => "stream",
            KiviDBValue::TimeSeries(_) => "TSDB-TYPE",
            KiviDBValue::HashEx(_) => "hash",
            KiviDBValue::Array(_) => "array",
            KiviDBValue::Sketch(sketch) => sketch.read().type_name(),
            KiviDBValue::SetEx(_) => "set",
        }
    }
}

#[cfg(test)]
mod expiries_tests {
    use super::{Expiries, field_due};

    const NOW: u64 = 1_794_293_677_068;

    /// The bound under the earliest deadline, after every way a deadline
    /// is set, moved or taken away: a deadline due is never missed, and
    /// once a look has found none due, the next looks at none.
    #[test]
    fn a_due_deadline_is_never_missed_however_the_deadlines_move() {
        let now = NOW;
        let later = |ms| now + ms;
        let mut times = Expiries::new();
        assert!(!times.has_due(now), "none");

        times.insert("a", later(10_000));
        times.insert("b", later(20_000));
        assert!(!times.has_due(now));
        assert!(!times.has_due(later(10_000)), "lives through its deadline");
        assert!(times.has_due(later(10_001)), "past its deadline");

        // Brought nearer, then past.
        times.insert("b", later(5_000));
        assert!(times.has_due(later(5_001)));
        times.insert("b", now - 1);
        assert!(times.has_due(now));

        // Put off: the bound is left early, and the next look puts it right.
        times.insert("b", later(30_000));
        assert!(!times.has_due(now));
        assert!(!times.has_due(later(10_000)));
        assert!(times.has_due(later(10_001)));

        // The earliest taken away (HPERSIST, HDEL): a, then nothing.
        times.remove("a");
        assert!(!times.has_due(later(10_001)));
        assert!(times.has_due(later(30_001)));
        times.remove("b");
        assert!(!times.has_due(later(1_000_000)));

        // Cleared, then set again (a field's last deadline gone, a new one).
        times.insert("c", later(1));
        times.clear();
        assert!(!times.has_due(later(2)));
        times.insert("c", later(1));
        assert!(times.has_due(later(2)));

        // Built from deadlines (a load), one long past and one past what
        // the bound holds.
        let loaded: Expiries = [
            ("old".to_string(), now - 3_600_000),
            ("far".to_string(), u64::MAX),
        ]
        .into_iter()
        .collect();
        assert!(loaded.has_due(now));
        assert!(loaded.clone().has_due(now));
        let far: Expiries = [("far".to_string(), u64::MAX)].into_iter().collect();
        assert!(!far.has_due(u64::MAX - 1));
    }

    /// A deadline is kept as the number it was given as: what goes in comes
    /// out, at every millisecond (#594).
    #[test]
    fn a_deadline_is_kept_as_it_was_given() {
        let mut times = Expiries::new();
        for at in [0, 1, NOW, NOW + 1, (1 << 46) - 1, u64::MAX] {
            times.insert("f", at);
            assert_eq!(times.get("f"), Some(&at));
        }
        assert!(!field_due(NOW, NOW));
        assert!(field_due(NOW, NOW + 1));
    }

    /// Every way of moving the deadlines, at random, against a look at all
    /// of them: `has_due` says what the look says, every time.
    #[test]
    fn has_due_agrees_with_a_look_at_every_deadline() {
        let start = NOW;
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let mut times = Expiries::new();
        for _ in 0..200_000 {
            let field = format!("f{}", next(16));
            match next(10) {
                0..=4 => {
                    let at = start + next(1_000);
                    times.insert(field, at);
                }
                5..=7 => {
                    times.remove(&field);
                }
                8 if next(50) == 0 => {
                    times.clear();
                }
                _ => {}
            }
            let now = start + next(1_100);
            let truth = times.values().any(|at| field_due(*at, now));
            assert_eq!(times.has_due(now), truth, "{times:?} at {now:?}");
        }
    }

    /// Readers looking at once, each with the hash read-locked, as a
    /// command does: none sees a due deadline as not due.
    #[test]
    fn readers_at_once_see_the_same() {
        let now = NOW;
        let mut times = Expiries::new();
        for i in 0..1_000u64 {
            times.insert(format!("f{i}"), now + (60 + i) * 1_000);
        }
        times.insert("due", now);
        times.insert("due", now + 30_000);
        let lock = std::sync::Arc::new(parking_lot::RwLock::new(times));
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let lock = std::sync::Arc::clone(&lock);
                crate::cpus::spawn(move || {
                    for _ in 0..1_000 {
                        let times = lock.read();
                        assert!(!times.has_due(now + 30_000));
                        assert!(times.has_due(now + 30_001));
                    }
                })
            })
            .collect();
        for reader in readers {
            reader.join().unwrap();
        }
    }
}
