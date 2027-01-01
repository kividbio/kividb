//! Time Series command handlers.
//!
//! All 17 TS.* commands are implemented here. The entry point is
//! `execute_ts`, which is called from the main command dispatcher.
//!
//! Design principles:
//!   - Write-lock is taken per-key (one shard), never globally.
//!   - The label index (SharedTsIndex) is locked separately and briefly.
//!   - No allocation happens while a lock is held unless unavoidable.

use crate::commands::ctx::Ctx;
use crate::commands::ts_query;
use crate::commands::ts_query::{LabelSelection, labels_reply, selected_labels, series_reply};
use crate::resp::write::*;
use crate::store::ValueRef;
use crate::store::{self, SharedTsIndex, Store};
use crate::types::{CompactionRule, DuplicatePolicy, KiviDBValue, TsAggregation, TsInner};
use crate::{read_lock, write_lock};
use ahash::AHashSet;
use parking_lot::RwLock;
use std::sync::Arc;

// ── Label filter parsing ──────────────────────────────────────────────────────
//
// Filter syntax (from the Redis TS docs):
//   l=v      label equals value
//   l!=v     label not equals value
//   l=       label has no value (key exists but value is empty string, OR key absent)
//   l!=      label has a value
//   l=(v1,v2,...) label in set
//   l!=(v1,v2,...) label not in set

#[derive(Debug)]
pub(super) enum LabelFilter {
    Eq(String, String),
    Ne(String, String),
    Exists(String),    // l!=  (label must have some value)
    NotExists(String), // l=   (label must be absent or empty)
    In(String, Vec<String>),
    NotIn(String, Vec<String>),
}

impl LabelFilter {
    pub(super) fn parse(s: &str) -> Option<Self> {
        // l!=(v1,v2)
        if let Some(pos) = s.find("!=(") {
            let label = s[..pos].to_string();
            let vals_str = s[pos + 3..].strip_suffix(')')?;
            let vals = vals_str.split(',').map(|v| v.to_string()).collect();
            return Some(LabelFilter::NotIn(label, vals));
        }
        // l=(v1,v2)
        if let Some(pos) = s.find("=(") {
            let label = s[..pos].to_string();
            let vals_str = s[pos + 2..].strip_suffix(')')?;
            let vals = vals_str.split(',').map(|v| v.to_string()).collect();
            return Some(LabelFilter::In(label, vals));
        }
        // l!=v  or  l!=
        if let Some(pos) = s.find("!=") {
            let label = s[..pos].to_string();
            let val = &s[pos + 2..];
            return Some(if val.is_empty() {
                LabelFilter::Exists(label)
            } else {
                LabelFilter::Ne(label, val.to_string())
            });
        }
        // l=v  or  l=
        if let Some(pos) = s.find('=') {
            let label = s[..pos].to_string();
            let val = &s[pos + 1..];
            return Some(if val.is_empty() {
                LabelFilter::NotExists(label)
            } else {
                LabelFilter::Eq(label, val.to_string())
            });
        }
        None
    }

    pub(super) fn matches(&self, labels: &crate::types::Labels) -> bool {
        match self {
            LabelFilter::Eq(l, v) => labels.get(l).map(|s| s == v).unwrap_or(false),
            LabelFilter::Ne(l, v) => labels.get(l).map(|s| s != v).unwrap_or(true),
            LabelFilter::Exists(l) => labels.contains_key(l),
            LabelFilter::NotExists(l) => !labels.contains_key(l),
            LabelFilter::In(l, vs) => labels
                .get(l)
                .map(|s| vs.iter().any(|v| v == s))
                .unwrap_or(false),
            LabelFilter::NotIn(l, vs) => labels
                .get(l)
                .map(|s| vs.iter().all(|v| v != s))
                .unwrap_or(true),
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// The filters of `FILTER` or `TS.QUERYINDEX`; its error for a word that is
/// none.
fn label_filters(words: &[&[u8]]) -> Result<Vec<LabelFilter>, Vec<u8>> {
    words
        .iter()
        .map(|word| std::str::from_utf8(word).ok().and_then(LabelFilter::parse))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| resp_error("ERR TSDB: failed parsing labels"))
}

/// The command whose options are read: a few are one command's own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OptionsOf {
    Create,
    Alter,
    Add,
    IncrBy,
}

/// The options of `TS.CREATE`, `TS.ALTER`, `TS.ADD`, `TS.INCRBY` and
/// `TS.DECRBY`, each `None` when not given. `TS.ALTER` changes only what was
/// given: `RETENTION 0`, `CHUNK_SIZE 4096` and a `LABELS` with no pairs too
/// (#565), where a value equal to the default used to count as not given.
#[derive(Default)]
struct TsOptions {
    retention: Option<u64>,
    chunk_size: Option<usize>,
    /// `ENCODING` (or the older word alone): whether `UNCOMPRESSED`.
    uncompressed: Option<bool>,
    /// `DUPLICATE_POLICY` (and KiviDB's `ON DUPLICATE`): the series' policy.
    duplicate_policy: Option<DuplicatePolicy>,
    /// `ON_DUPLICATE` (`TS.ADD`): the policy for this one sample, as in
    /// RedisTimeSeries. The series keeps its own.
    on_duplicate: Option<DuplicatePolicy>,
    labels: Option<Vec<(String, String)>>,
    /// `TIMESTAMP` (`TS.INCRBY`, `TS.DECRBY`): the time the last one gives
    /// (`*`, the clock).
    timestamp: Option<u64>,
    /// Where each `TIMESTAMP` option is among the options.
    timestamp_at: Vec<usize>,
    /// `IGNORE max-time-diff max-val-diff`: suppresses duplicate or near-duplicate samples.
    ignore: Option<(u64, f64)>,
}

/// RedisTimeSeries's error for a `CHUNK_SIZE` out of its bounds.
const CHUNK_SIZE_RANGE: &str =
    "ERR TSDB: CHUNK_SIZE value must be a multiple of 8 in the range [48 .. 1048576]";

/// The word after an option's name: its value.
fn option_value<'t>(tokens: &[&'t [u8]], at: usize) -> Result<&'t [u8], Vec<u8>> {
    tokens
        .get(at)
        .copied()
        .ok_or_else(|| resp_error("ERR syntax error"))
}

fn option_number(value: &[u8]) -> Option<u64> {
    std::str::from_utf8(value).ok()?.parse().ok()
}

/// A sample's time, as a command gives it (`*` is the caller's to read).
///
/// From a client, `0` to `i64::MAX`, as RedisTimeSeries, which reads it as
/// a `long long`: a time above that was taken, and then replied, sent to
/// replicas and logged as a negative number, which they refused: the
/// sample lost there (#592). Not even `-0`, which is refused, as
/// RedisTimeSeries and 1.2.0 refuse it. From the AOF or a master, any
/// `u64`, which an older version took and kept — or that negative number,
/// which is the same 64 bits, as `written_by_1_2_0` reads one: a replica
/// re-logs the `TS.INCRBY` of a 1.2.0 master with the time 1.2.0 sent, and
/// its own replay refused it (#611).
fn sample_time(word: &[u8], strict: bool) -> Option<u64> {
    let text = std::str::from_utf8(word).ok()?;
    if strict {
        text.parse::<u64>()
            .ok()
            .filter(|&t| i64::try_from(t).is_ok())
    } else {
        text.parse::<u64>()
            .ok()
            .or_else(|| text.parse::<i64>().ok().map(|t| t as u64))
    }
}

/// A chunk size: as RedisTimeSeries, a multiple of 8 from 48 to 1048576.
/// Not checked when `strict` is off: 1.2.0 took any.
fn option_chunk_size(value: &[u8], strict: bool) -> Result<usize, Vec<u8>> {
    let size = std::str::from_utf8(value)
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or_else(|| resp_error("ERR TSDB: Couldn't parse CHUNK_SIZE"))?;
    if strict && (!(48..=1_048_576).contains(&size) || !size.is_multiple_of(8)) {
        return Err(resp_error(CHUNK_SIZE_RANGE));
    }
    Ok(size)
}

fn option_policy(value: &[u8]) -> Result<DuplicatePolicy, Vec<u8>> {
    DuplicatePolicy::parse(std::str::from_utf8(value).unwrap_or(""))
        .ok_or_else(|| resp_error("ERR TSDB: Unknown DUPLICATE_POLICY"))
}

/// Whether `tokens[at]` starts an option, which ends a `LABELS` list: its
/// name, or the first of `CHUNK SIZE`, `ON DUPLICATE` and `DUPLICATE
/// POLICY` followed by the second (1.2.0 ended the list at the first word
/// alone).
///
/// Not RedisTimeSeries's way: it takes every word after `LABELS` as label
/// pairs and finds options anywhere, so its `LABELS a b RETENTION 5` has the
/// labels `a=b` and `RETENTION=5`, and a retention of 5. Here the list ends
/// at `RETENTION`, as in 1.2.0, which a log 1.2.0 wrote replays by.
fn ends_labels(tokens: &[&[u8]], at: usize, of: OptionsOf) -> bool {
    const NAMES: [&[u8]; 6] = [
        b"RETENTION",
        b"CHUNK_SIZE",
        b"ENCODING",
        b"DUPLICATE_POLICY",
        b"ON_DUPLICATE",
        b"IGNORE",
    ];
    let word = tokens[at];
    NAMES.iter().any(|name| word.eq_ignore_ascii_case(name))
        || (word.eq_ignore_ascii_case(b"CHUNK") && second_word(tokens, at, b"SIZE"))
        || (word.eq_ignore_ascii_case(b"ON") && second_word(tokens, at, b"DUPLICATE"))
        || (word.eq_ignore_ascii_case(b"DUPLICATE") && second_word(tokens, at, b"POLICY"))
        || (of == OptionsOf::IncrBy && word.eq_ignore_ascii_case(b"TIMESTAMP"))
}

/// Whether the checks 1.2.0 did not make apply: `CHUNK_SIZE`'s bounds, an
/// `ENCODING` value. Not to a command from a master, or replayed
/// from the AOF: one an older version accepted is applied, rather than
/// refused and the series it made lost.
fn strict_options(ctx: &Ctx) -> bool {
    !(ctx.apply_replication || crate::expiry::replaying())
}

/// Whether the word after `tokens[at]` is `second`: `CHUNK SIZE`, `ON
/// DUPLICATE`, `DUPLICATE POLICY`. Not followed by it, the first word is
/// one RedisTimeSeries does not know, and passed over.
fn second_word(tokens: &[&[u8]], at: usize, second: &[u8]) -> bool {
    tokens
        .get(at + 1)
        .is_some_and(|word| word.eq_ignore_ascii_case(second))
}

/// Parse the options of a TS command.
///
/// The spellings are RedisTimeSeries's: `RETENTION`, `CHUNK_SIZE`,
/// `ENCODING`, `UNCOMPRESSED`, `COMPRESSED`, `DUPLICATE_POLICY`,
/// `ON_DUPLICATE` (`TS.ADD`), `TIMESTAMP` (`TS.INCRBY`, `TS.DECRBY`) and
/// `LABELS`; and KiviDB's own of 1.2.0, `CHUNK SIZE`, `ON DUPLICATE` and
/// `DUPLICATE POLICY`. A word that is none of these is passed over and the
/// parse goes on, as RedisTimeSeries, which looks for each option by name,
/// passes it over. It used to end the parse, with no error, dropping the
/// options after it: `CHUNK_SIZE`, unknown then, dropped `LABELS` (#565).
/// Where a `LABELS` list ends is not as in RedisTimeSeries: see [`ends_labels`].
fn parse_ts_options(tokens: &[&[u8]], of: OptionsOf, strict: bool) -> Result<TsOptions, Vec<u8>> {
    let mut options = TsOptions::default();
    let mut i = 0;
    while i < tokens.len() {
        let word = tokens[i].to_ascii_uppercase();
        match word.as_slice() {
            b"RETENTION" => {
                let value = option_value(tokens, i + 1)?;
                options.retention = Some(
                    option_number(value)
                        .ok_or_else(|| resp_error("ERR TSDB: Couldn't parse RETENTION"))?,
                );
                i += 2;
            }
            b"CHUNK_SIZE" => {
                options.chunk_size = Some(option_chunk_size(option_value(tokens, i + 1)?, strict)?);
                i += 2;
            }
            // `CHUNK SIZE n`, `ON DUPLICATE policy` and `DUPLICATE POLICY
            // policy`: KiviDB's spellings, kept. 1.2.0 took any second word.
            b"CHUNK" if second_word(tokens, i, b"SIZE") => {
                options.chunk_size = Some(option_chunk_size(option_value(tokens, i + 2)?, strict)?);
                i += 3;
            }
            b"ON" | b"DUPLICATE"
                if second_word(
                    tokens,
                    i,
                    if word == b"ON" {
                        &b"DUPLICATE"[..]
                    } else {
                        &b"POLICY"[..]
                    },
                ) =>
            {
                options.duplicate_policy = Some(option_policy(option_value(tokens, i + 2)?)?);
                i += 3;
            }
            b"DUPLICATE_POLICY" => {
                options.duplicate_policy = Some(option_policy(option_value(tokens, i + 1)?)?);
                i += 2;
            }
            b"ON_DUPLICATE" if of == OptionsOf::Add => {
                options.on_duplicate = Some(option_policy(option_value(tokens, i + 1)?)?);
                i += 2;
            }
            // KiviDB stores every series one way: kept for `TS.INFO` to say.
            b"ENCODING" => {
                let value = option_value(tokens, i + 1)?;
                if strict
                    && !value.eq_ignore_ascii_case(b"COMPRESSED")
                    && !value.eq_ignore_ascii_case(b"UNCOMPRESSED")
                {
                    return Err(resp_error("ERR TSDB: unknown ENCODING parameter"));
                }
                options.uncompressed = Some(value.eq_ignore_ascii_case(b"UNCOMPRESSED"));
                i += 2;
            }
            b"UNCOMPRESSED" | b"COMPRESSED" => {
                options.uncompressed = Some(word == b"UNCOMPRESSED");
                i += 1;
            }
            b"TIMESTAMP" if of == OptionsOf::IncrBy => {
                let value = option_value(tokens, i + 1)?;
                let at = if value == b"*" {
                    TsInner::now_ms()
                } else {
                    sample_time(value, strict)
                        .ok_or_else(|| resp_error("ERR TSDB: invalid timestamp"))?
                };
                options.timestamp = Some(at);
                options.timestamp_at.push(i);
                i += 2;
            }
            b"LABELS" => {
                i += 1;
                let mut labels = Vec::new();
                // Pairs, up to the next option.
                while i + 1 < tokens.len() && !ends_labels(tokens, i, of) {
                    let text = |t: &[u8]| std::str::from_utf8(t).unwrap_or("").to_string();
                    labels.push((text(tokens[i]), text(tokens[i + 1])));
                    i += 2;
                }
                options.labels = Some(labels);
            }
            b"IGNORE" => {
                let parse_ignore = || -> Result<(u64, f64), Vec<u8>> {
                    let t_raw = tokens
                        .get(i + 1)
                        .ok_or_else(|| resp_error("ERR TSDB: Couldn't parse IGNORE"))?;
                    let v_raw = tokens
                        .get(i + 2)
                        .ok_or_else(|| resp_error("ERR TSDB: Couldn't parse IGNORE"))?;
                    let t_str = std::str::from_utf8(t_raw)
                        .map_err(|_| resp_error("ERR TSDB: Couldn't parse IGNORE"))?;
                    let v_str = std::str::from_utf8(v_raw)
                        .map_err(|_| resp_error("ERR TSDB: Couldn't parse IGNORE"))?;
                    if t_str.starts_with('-') || v_str.starts_with('-') {
                        return Err(resp_error("ERR TSDB: IGNORE arguments cannot be negative"));
                    }
                    let time_diff: u64 = t_str
                        .parse()
                        .map_err(|_| resp_error("ERR TSDB: Couldn't parse IGNORE"))?;
                    let val_diff: f64 = v_str
                        .parse()
                        .map_err(|_| resp_error("ERR TSDB: Couldn't parse IGNORE"))?;
                    if val_diff.is_nan() || val_diff < 0.0 {
                        return Err(resp_error("ERR TSDB: IGNORE arguments cannot be negative"));
                    }
                    Ok((time_diff, val_diff))
                };
                match parse_ignore() {
                    Ok(pair) => {
                        options.ignore = Some(pair);
                        i += 3;
                    }
                    Err(e) if strict => {
                        return Err(e);
                    }
                    Err(_) => {
                        i += 1;
                    }
                }
            }
            // Passed over, as RedisTimeSeries does.
            _ => i += 1,
        }
    }
    Ok(options)
}

/// A series made by a command: the options given, the defaults otherwise.
fn configure_new(ts: &mut TsInner, options: &TsOptions) {
    if let Some(retention) = options.retention {
        ts.retention = retention;
    }
    if let Some(chunk_size) = options.chunk_size {
        ts.chunk_size = chunk_size;
    }
    ts.uncompressed = options.uncompressed.unwrap_or(false);
    if let Some(policy) = &options.duplicate_policy {
        ts.duplicate_policy = policy.clone();
    }
    if let Some((time_diff, val_diff)) = options.ignore {
        ts.ignore_max_time_diff = time_diff;
        ts.ignore_max_val_diff = val_diff;
    }
    for (lk, lv) in options.labels.iter().flatten() {
        ts.labels.insert(lk.clone(), lv.clone());
    }
}

// What the `TS.ADD` or `TS.MADD` that ran last on this thread left out
// because of `IGNORE`: for the replication feed, `WATCH`, client tracking
// and the dirty counter, which read it right after the command, on the same
// thread (`handler::changed_nothing`, `script_feed::ts_add_feed`,
// `script_feed::ts_madd_feed`). Each of the two clears it first thing, and
// nothing else reads it: a mark an earlier command left must never be taken
// for another command's, or that command's write would not be propagated.
thread_local! {
    static TS_CHANGED_NOTHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TS_MADD_IGNORED: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

// The compactions the TS command that ran last on this thread changed, by
// key: for `WATCH` and client tracking, which know a command's keys by its
// arguments, and these are not among them (`handler::for_each_changed_key`,
// on the same thread right after the command). Every TS command clears it
// first ([`handle`]), and it is read for those alone.
thread_local! {
    static TS_COMPACTED: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn ts_compacted() -> Vec<Vec<u8>> {
    TS_COMPACTED.with_borrow(|v| v.clone())
}

pub(crate) fn ts_changed_nothing() -> bool {
    TS_CHANGED_NOTHING.get()
}

pub(crate) fn clear_ts_changed_nothing() {
    TS_CHANGED_NOTHING.set(false);
    TS_MADD_IGNORED.with_borrow_mut(|v| v.clear());
}

pub(crate) fn mark_ts_changed_nothing() {
    TS_CHANGED_NOTHING.set(true);
}

pub(crate) fn mark_ts_madd_ignored(idx: usize) {
    TS_MADD_IGNORED.with_borrow_mut(|v| v.push(idx));
}

pub(crate) fn ts_madd_ignored() -> Vec<usize> {
    TS_MADD_IGNORED.with_borrow(|v| v.clone())
}

/// The word 1.2.1 puts right after the value of every `TS.INCRBY` and
/// `TS.DECRBY` it sends to its replicas and its AOF, with the time the
/// command used: `TIMESTAMP` in lower case. It tells such a record from one
/// 1.2.0 sent, which must be read as 1.2.0 read it. 1.2.0 took every
/// `TIMESTAMP` out, in any case, and added `TIMESTAMP` (upper case) at the
/// end; so a record of 1.2.0 never has this word at that place: either
/// another word is there, or, with nothing else to send, the `TIMESTAMP` it
/// added, in upper case. Read as an option, it is `TIMESTAMP`, by any
/// version.
pub(crate) const INCRBY_MARK: &[u8] = b"timestamp";

/// A `TS.INCRBY` or `TS.DECRBY` (its options, `tokens`) as 1.2.0 sent it to
/// its replicas and its AOF, read as 1.2.0 read it: its time, the one at
/// the end, and no other option. 1.2.0 read no option but `TIMESTAMP`,
/// made a series with the defaults, and did not trim to the retention.
/// Read as 1.2.1 reads a command, the record's options were applied, and
/// the series trimmed, where 1.2.0 kept the samples: data lost on replay,
/// and a replica of 1.2.0 not the same as its master. And the end could be
/// taken by what came before it (`LABELS a`, or a `RETENTION` with no
/// value, took `TIMESTAMP`): the sample at the replay's time, or the record
/// refused. `None` for a record that does not end in `TIMESTAMP <time>`,
/// which 1.2.0 did not send.
fn written_by_1_2_0(tokens: &[&[u8]]) -> Option<TsOptions> {
    let [.., word, at] = tokens else {
        return None;
    };
    if !word.eq_ignore_ascii_case(b"TIMESTAMP") {
        return None;
    }
    // 1.2.0 sent the time it replied, as an `i64`: one above `i64::MAX` as
    // a negative number. It is the same 64 bits as the time it kept (#592).
    let at = std::str::from_utf8(at).ok()?;
    let at = at
        .parse::<u64>()
        .ok()
        .or_else(|| at.parse::<i64>().ok().map(|t| t as u64))?;
    Some(TsOptions {
        timestamp: Some(at),
        ..Default::default()
    })
}

/// A `TS.INCRBY` or `TS.DECRBY` (the whole command) that is read as 1.2.0
/// read it: from the AOF or a master, without 1.2.1's mark, and ending
/// `TIMESTAMP <time>` (`written_by_1_2_0`). Its options, `None` for any
/// other command.
fn record_of_1_2_0(ctx: &Ctx, cmd: &[&[u8]]) -> Option<TsOptions> {
    if strict_options(ctx) || cmd.get(3).is_some_and(|word| *word == INCRBY_MARK) {
        return None;
    }
    written_by_1_2_0(cmd.get(3..)?)
}

/// Whether the `TS.INCRBY` or `TS.DECRBY` `cmd` was applied as 1.2.0's
/// record: for the replication feed, which then logs it (a replica to its
/// AOF, and so to a backup taken from it) as 1.2.0 wrote it, so that it is
/// read again as it was here. Sent in 1.2.1's form, behind the mark, it was read
/// with its options, which 1.2.0 passed over.
pub(crate) fn applied_as_1_2_0(ctx: &Ctx, cmd: &[&[u8]]) -> bool {
    record_of_1_2_0(ctx, cmd).is_some()
}

/// Where a `TS.INCRBY` or `TS.DECRBY` (the whole command) has its
/// `TIMESTAMP` options, as the command reads them: for the replication
/// feed, which gives each the timestamp the command used. A `TIMESTAMP`
/// that is a label's value is not one.
pub(crate) fn incrby_timestamp_options(cmd: &[&[u8]]) -> Vec<usize> {
    match cmd
        .get(3..)
        .map(|tokens| parse_ts_options(tokens, OptionsOf::IncrBy, false))
    {
        Some(Ok(options)) => options.timestamp_at.iter().map(|at| 3 + at).collect(),
        _ => Vec::new(),
    }
}

/// Update the label index for a key. Clears old labels for this key and
/// inserts the new ones. Takes a write lock on the index.
fn update_label_index(
    ts_index: &SharedTsIndex,
    key: &[u8],
    old_labels: &crate::types::Labels,
    new_labels: &[(String, String)],
) {
    if old_labels.is_empty() && new_labels.is_empty() {
        return;
    }
    let mut idx = write_lock!(ts_index);
    // The index holds names (`key_bytes::text_of`), as its rebuild does.
    let name = crate::key_bytes::text_of(key);
    let key: &str = &name;

    // Remove key from all old label buckets
    for (lk, lv) in old_labels {
        let index_key = format!("{}={}", lk, lv);
        if let Some(set) = idx.get_mut(&index_key) {
            set.remove(key);
        }
    }

    // Insert key into new label buckets
    for (lk, lv) in new_labels {
        let index_key = format!("{}={}", lk, lv);
        idx.entry(index_key).or_default().insert(key.to_string());
    }
}

/// Collect all TS keys matching a set of label filters.
/// Uses the label index for the first Eq filter, then filters the rest in memory.
pub(super) fn keys_matching_filters(
    store: &Store,
    db_idx: usize,
    ts_index: &SharedTsIndex,
    filters: &[LabelFilter],
) -> Vec<String> {
    // Find the first Eq filter to use as a seed from the index
    let seed: Option<AHashSet<String>> = filters.iter().find_map(|f| {
        if let LabelFilter::Eq(l, v) = f {
            let idx = read_lock!(ts_index);
            let key = format!("{}={}", l, v);
            idx.get(&key).cloned()
        } else {
            None
        }
    });

    let db = &store[db_idx];

    // If we got a seed set, iterate only those keys; otherwise scan all shards
    let candidates: Vec<String> = match seed {
        Some(set) => set.into_iter().collect(),
        None => {
            let mut all = Vec::new();
            for shard in db.iter() {
                let map = read_lock!(shard);
                for (k, v) in map.iter() {
                    let series = match v {
                        ValueRef::TimeSeries(_) => true,
                        ValueRef::OnDisk(disk) => disk.at().kind == store::Kind::TimeSeries,
                        _ => false,
                    };
                    if series {
                        all.push(crate::key_bytes::text_of(k).into_owned());
                    }
                }
            }
            all
        }
    };

    // Apply all filters
    candidates
        .into_iter()
        .filter(|k| {
            // A name: the key is its bytes_of.
            let raw = crate::key_bytes::bytes_of(k);
            let shard = store::get_shard(db, &*raw);
            let map = read_lock!(shard);
            if let Some(ValueRef::TimeSeries(inner)) = map.get(&*raw) {
                // Clone just the labels AHashMap — cheap for small label sets
                let labels = inner.read().labels.clone();
                filters.iter().all(|f| f.matches(&labels))
            } else {
                false
            }
        })
        .collect()
}

const WRONGTYPE: &str = "WRONGTYPE Operation against a key holding the wrong kind of value";

type Series = Arc<RwLock<TsInner>>;

/// The series at `key`, created empty if there is nothing there. The flag
/// says whether it was created.
fn series_for_append(ctx: &Ctx, key: &[u8]) -> Result<(Series, bool), Vec<u8>> {
    let shard = store::get_shard(&ctx.store[*ctx.selected_db], key);
    let mut map = write_lock!(shard);
    match map.get(key) {
        Some(ValueRef::TimeSeries(inner)) => Ok((Arc::clone(inner), false)),
        Some(_) => Err(resp_error(WRONGTYPE)),
        None => {
            let mut fresh = TsInner::new();
            fresh.duplicate_policy = DuplicatePolicy::server_default();
            let series: Series = Arc::new(RwLock::new(fresh));
            map.insert(key, KiviDBValue::TimeSeries(Arc::clone(&series)));
            Ok((series, true))
        }
    }
}

/// The series named `name` (`key_bytes::text_of`), past its time to live
/// or not: what a link is checked against. A key past its time is hidden
/// from a command on a master and not on a replica or in a replay, which
/// hold expiry until the master's `DEL` comes; checked by the clock, a link
/// would be dead on one and alive on the other (#593).
fn series_named(ctx: &Ctx, name: &str) -> Option<Series> {
    let key = crate::key_bytes::bytes_of(name);
    let shard = store::get_shard(&ctx.store[*ctx.selected_db], &*key);
    match read_lock!(shard).peek_expiring(&*key) {
        Some((ValueRef::TimeSeries(inner), _)) => Some(Arc::clone(inner)),
        _ => None,
    }
}

/// Whether the series `source` has a compaction rule to `dest` (both names).
fn feeds(ctx: &Ctx, source: &str, dest: &str) -> bool {
    series_named(ctx, source)
        .is_some_and(|series| series.read().rules.iter().any(|r| r.dest_key == dest))
}

/// Whether the series `dest` names `source` as the series it is a
/// compaction of (both names).
fn fed_by(ctx: &Ctx, dest: &str, source: &str) -> bool {
    series_named(ctx, dest).is_some_and(|series| series.read().source.as_deref() == Some(source))
}

/// A series' links that hold, as RedisTimeSeries checks them where they are
/// used: its source, if that series has the rule back, and the destinations
/// of its rules that name it back. A link is left behind by a `DEL`, a
/// `RESTORE … REPLACE` or a `MIGRATE` of the other series (#593). A dead
/// rule stays in its source's list until `TS.CREATERULE` replaces it or
/// `RENAME` revives it: a rule list changes only by a command, which goes
/// to replicas and the AOF as it is.
fn live_links(ctx: &Ctx, key: &[u8], series: &Series) -> (Option<String>, Vec<String>) {
    let name = crate::key_bytes::text_of(key).into_owned();
    let (source, dests): (Option<String>, Vec<String>) = {
        let series = series.read();
        let dests = series.rules.iter().map(|r| r.dest_key.clone()).collect();
        (series.source.clone(), dests)
    };
    let source = source.filter(|source| feeds(ctx, source, &name));
    let dests = dests
        .into_iter()
        .filter(|dest| fed_by(ctx, dest, &name))
        .collect();
    (source, dests)
}

/// After `RENAME` or `RENAMENX` put the series at `from` at `to`: its links
/// follow it, as RedisTimeSeries's (`RenameSeriesTo`). The source of a
/// destination renamed has its rule renamed; the destinations of a source
/// renamed name it by its new name. And it is found by its labels under its
/// new name. The links used to stay on the old name, dead (#593).
pub(crate) fn renamed(ctx: &Ctx, from: &[u8], to: &[u8]) {
    let (from, to) = (
        crate::key_bytes::text_of(from).into_owned(),
        crate::key_bytes::text_of(to).into_owned(),
    );
    let Some(series) = series_named(ctx, &to) else {
        return;
    };
    let (source, dests, labels) = {
        let series = series.read();
        let dests: Vec<String> = series.rules.iter().map(|r| r.dest_key.clone()).collect();
        let labels: Vec<(String, String)> = series
            .labels
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        (series.source.clone(), dests, labels)
    };
    if let Some(source) = source
        && let Some(source) = series_named(ctx, &source)
    {
        let mut source = source.write();
        if source.rules.iter().any(|r| r.dest_key == from) {
            // A rule it had to the series the rename replaced goes: two
            // rules to one destination fed it twice (RedisTimeSeries
            // deletes the replaced series, and its links, first).
            source.rules.retain(|r| r.dest_key != to);
            if let Some(rule) = source.rules.iter_mut().find(|r| r.dest_key == from) {
                rule.dest_key = to.clone();
            }
        }
    }
    for dest in dests {
        if let Some(dest) = series_named(ctx, &dest) {
            let mut dest = dest.write();
            if dest.source.as_deref() == Some(from.as_str()) {
                dest.source = Some(to.clone());
            }
        }
    }
    update_label_index(
        ctx.ts_index,
        &crate::key_bytes::bytes_of(&to),
        &crate::types::Labels::default(),
        &labels,
    );
}

/// A series `COPY` made at `to`: without links to other series, as
/// RedisTimeSeries's (`CopySeries`), and found by its labels.
pub(crate) fn copied(ctx: &Ctx, to: &[u8], series: &Arc<RwLock<TsInner>>) {
    let labels: Vec<(String, String)> = {
        let mut series = series.write();
        // What was held for its compactions alone goes with them.
        let visible = series.visible_from();
        series.trim_before(visible);
        series.rules.clear();
        series.source = None;
        series
            .labels
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    update_label_index(ctx.ts_index, to, &crate::types::Labels::default(), &labels);
}

/// What follows every sample written to `series`: its compactions are brought
/// up to date, and anyone blocked in `TS.READ` on it is woken.
///
/// Each compaction rule's bucket containing `ts` is recomputed from the
/// source's samples and written to the destination. It used to be folded in
/// incrementally as `agg(previous bucket value, new sample)`, which is only
/// right for `min`, `max`, `sum`, `first` and `last`: an `avg` rule produced
/// the average of the running average and the newest sample, and a `count`
/// rule never got past 2. It also ran for `TS.ADD` alone — samples written
/// with `TS.MADD`, `TS.INCRBY` or `TS.DECRBY` never reached a compaction.
///
/// As RedisTimeSeries: a bucket is written to the destination once it has
/// closed, when the first sample of a later one arrives, and again if a
/// sample is added to it after; the bucket still open is reported only to
/// `LATEST` ([`ts_query::open_bucket`]). The open bucket was written as
/// samples came, so a reader saw partial values as final (#128).
///
/// The series is then trimmed to its retention (`trim`: not for a record of
/// 1.2.0's `TS.INCRBY`, which did not), and not before: the bucket this
/// sample closed is aggregated from all its samples, however long ago the
/// last of them was. A sample that took the place of one at its timestamp
/// (`replaced`) closed nothing, and the bucket before the open one may have
/// been trimmed since it closed.
fn after_append(ctx: &Ctx, key: &[u8], series: &Series, ts: u64, replaced: bool, trim: bool) {
    let mut has_rules = false;
    let updates: Vec<BucketUpdate> = {
        let source = series.read();
        let Some(&newest) = source.samples.keys().next_back() else {
            return;
        };
        let visible = source.visible_from();
        has_rules |= !source.rules.is_empty();
        source
            .rules
            .iter()
            .filter(|rule| {
                rule.bucket_duration > 0 && *rule.dest_key != *crate::key_bytes::text_of(key)
            })
            .filter_map(|rule| {
                let bucket_of =
                    |t: u64| ts_query::bucket_start(t, rule.align_timestamp, rule.bucket_duration);
                let (start, open) = (bucket_of(ts), bucket_of(newest));
                let closed = if start < open {
                    // A bucket that had closed, changed. One that is past
                    // the retention whole has been trimmed: the compaction
                    // keeps what it has.
                    if ts_query::bucket_bounds(start, rule.bucket_duration).1 < visible {
                        return None;
                    }
                    start
                } else if replaced {
                    return None;
                } else {
                    // The open one: if this is its first sample, the one
                    // before it has just closed.
                    let (first, last) = ts_query::bucket_bounds(start, rule.bucket_duration);
                    if source.samples.range(first..=last).nth(1).is_some() {
                        return None;
                    }
                    let (&before, _) = source.samples.range(..first).next_back()?;
                    bucket_of(before)
                };
                let (first, value) = ts_query::bucket_value(&source, rule, closed);
                Some(BucketUpdate {
                    dest: rule.dest_key.clone(),
                    set: vec![(first, value)],
                    remove: Vec::new(),
                    reopened: None,
                })
            })
            .collect()
    };
    update_compactions(ctx, key, updates);
    if trim && has_rules {
        trim_by_buckets(series, ts);
    }
    ctx.wait_table.notify_signal(key);
}

/// Trim a series that has compactions to its retention, with `newest` its
/// newest sample: up to the start of the first bucket that reaches into the
/// retention's window, of any of its rules. A bucket is held whole until all
/// of it is past the retention, the open one among them, whatever the
/// retention, so it is always aggregated from all its samples. Readers are
/// given what the retention keeps (`TsInner::visible_from`).
fn trim_by_buckets(series: &Series, newest: u64) {
    let (first, before) = {
        let series = series.read();
        let window = series.window_start(newest);
        if window == 0 {
            return;
        }
        let first = series
            .rules
            .iter()
            .filter(|rule| rule.bucket_duration > 0)
            .map(|rule| {
                let start =
                    ts_query::bucket_start(window, rule.align_timestamp, rule.bucket_duration);
                start.max(0) as u64
            })
            .min()
            .unwrap_or(window);
        let mut older = series.samples.range(..first).rev();
        let Some(last) = older.next() else {
            return;
        };
        // A time-weighted average starts from the sample before its bucket:
        // that one is kept, alone.
        let weighted = series
            .rules
            .iter()
            .any(|rule| rule.aggregation == TsAggregation::Twa);
        let before = if !weighted {
            None
        } else if !last.1.is_nan() {
            if older.next().is_none() {
                return;
            }
            Some(last)
        } else {
            older.find(|(_, value)| !value.is_nan())
        };
        (first, before.map(|(&at, &value)| (at, value)))
    };
    let mut series = series.write();
    series.trim_before(first);
    if let Some((at, value)) = before {
        series.samples.insert(at, value);
    }
}

/// What one compaction (`dest`, by name) takes from a change to its source.
struct BucketUpdate {
    dest: String,
    /// Closed buckets, by their first timestamp, and their values.
    set: Vec<(u64, f64)>,
    /// Buckets with no samples left.
    remove: Vec<u64>,
    /// The first timestamp of the source's open bucket, when an earlier
    /// bucket became the open one: it and all after it leave the compaction.
    reopened: Option<u64>,
}

/// Write `updates` to the compactions of the series at `key`, and wake who
/// waits in `TS.READ` on one that was given a bucket.
///
/// A rule whose destination is gone, or names another source (it was
/// replaced, by `RESTORE … REPLACE` among others), is dead: passed over,
/// and left in the list (see `live_links`) (#593).
fn update_compactions(ctx: &Ctx, key: &[u8], updates: Vec<BucketUpdate>) {
    let name = crate::key_bytes::text_of(key);
    for update in updates {
        let Some(dest) = series_named(ctx, &update.dest) else {
            continue;
        };
        if dest.read().source.as_deref() != Some(&*name) {
            continue;
        }
        let wrote = !update.set.is_empty();
        let mut changed = wrote;
        {
            let mut dest = dest.write();
            for at in update.remove {
                changed |= dest.samples.remove(&at).is_some();
            }
            if let Some(from) = update.reopened {
                changed |= !dest.samples.split_off(&from).is_empty();
            }
            dest.samples.extend(update.set);
            dest.last_ts = dest.samples.keys().next_back().copied();
        }
        // A rule names its destination (`key_bytes::text_of`).
        let dest_key = crate::key_bytes::bytes_of(&update.dest);
        if wrote {
            ctx.wait_table.notify_signal(&dest_key);
        }
        if changed {
            TS_COMPACTED.with_borrow_mut(|keys| keys.push(dest_key.to_vec()));
        }
    }
}

// ── Main dispatcher ───────────────────────────────────────────────────────────

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    if name.starts_with("TS.") {
        TS_COMPACTED.with_borrow_mut(|keys| keys.clear());
    }
    match name {
        "TS.CREATE" => ts_create(ctx),
        "TS.ALTER" => ts_alter(ctx),
        "TS.ADD" => ts_add(ctx),
        "TS.MADD" => ts_madd(ctx),
        "TS.INCRBY" => ts_incrby(ctx, 1.0),
        "TS.DECRBY" => ts_incrby(ctx, -1.0),
        "TS.DEL" => ts_del(ctx),
        "TS.GET" => ts_get(ctx),
        "TS.MGET" => ts_mget(ctx),
        "TS.RANGE" => ts_query::ts_range(ctx, false),
        "TS.REVRANGE" => ts_query::ts_range(ctx, true),
        "TS.MRANGE" => ts_query::ts_mrange(ctx, false),
        "TS.MREVRANGE" => ts_query::ts_mrange(ctx, true),
        "TS.NRANGE" => ts_query::ts_nrange(ctx, false),
        "TS.NREVRANGE" => ts_query::ts_nrange(ctx, true),
        "TS.READ" => ts_query::ts_read(ctx),
        "TS.QUERYLABELS" => ts_query::ts_querylabels(ctx),
        "TS.INFO" => ts_info(ctx),
        "TS.QUERYINDEX" => ts_queryindex(ctx),
        "TS.CREATERULE" => ts_createrule(ctx),
        "TS.DELETERULE" => ts_deleterule(ctx),
        _ => None,
    }
}

// ── TS.CREATE ─────────────────────────────────────────────────────────────────

fn ts_create(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let strict = strict_options(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.create' command",
        ));
    }
    let key: Vec<u8> = cmd[1].to_vec();

    let options = match parse_ts_options(&cmd[2..], OptionsOf::Create, strict) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };

    let db = &ctx.store[*ctx.selected_db];
    let shard = store::get_shard(db, &key);
    let mut map = write_lock!(shard);

    if map.contains_key(key.as_slice()) {
        return Some(resp_error("ERR TSDB: key already exists"));
    }

    let mut ts = TsInner::new();
    ts.duplicate_policy = DuplicatePolicy::server_default();
    configure_new(&mut ts, &options);

    map.insert(&*key, KiviDBValue::TimeSeries(Arc::new(RwLock::new(ts))));
    drop(map);

    let labels = options.labels.unwrap_or_default();
    update_label_index(
        ctx.ts_index,
        &key,
        &crate::types::Labels::default(),
        &labels,
    );
    Some(resp_simple("OK"))
}

// ── TS.ALTER ──────────────────────────────────────────────────────────────────

fn ts_alter(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let strict = strict_options(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.alter' command",
        ));
    }
    let key: Vec<u8> = cmd[1].to_vec();

    let options = match parse_ts_options(&cmd[2..], OptionsOf::Alter, strict) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };

    let db_ref = &ctx.store[*ctx.selected_db];
    let shard = store::get_shard(db_ref, &key);
    let map = write_lock!(shard);

    match map.get(key.as_slice()) {
        Some(ValueRef::TimeSeries(inner)) => {
            let mut ts = inner.write();

            // What was given, whatever the value: `RETENTION 0` takes the
            // retention away, `LABELS` alone the labels (#565).
            if let Some(retention) = options.retention {
                ts.retention = retention;
            }
            if let Some(chunk_size) = options.chunk_size {
                ts.chunk_size = chunk_size;
            }
            if let Some(dp) = options.duplicate_policy {
                ts.duplicate_policy = dp;
            }
            if let Some((time_diff, val_diff)) = options.ignore {
                ts.ignore_max_time_diff = time_diff;
                ts.ignore_max_val_diff = val_diff;
            }

            if let Some(new_labels) = options.labels {
                let old_labels = std::mem::take(&mut ts.labels);
                for (lk, lv) in &new_labels {
                    ts.labels.insert(lk.clone(), lv.clone());
                }
                drop(ts);
                drop(map);
                update_label_index(ctx.ts_index, &key, &old_labels, &new_labels);
            }

            Some(resp_simple("OK"))
        }
        Some(_) => Some(resp_error(
            "WRONGTYPE Operation against a key holding the wrong kind of value",
        )),
        None => Some(resp_error("ERR TSDB: the key does not exist")),
    }
}

// ── TS.ADD ────────────────────────────────────────────────────────────────────
//
// Key teaching point: TS.ADD auto-creates the key if it doesn't exist,
// applying any supplied options. This requires a write lock from the start —
// we can't do read-check then write-upgrade because that's a TOCTOU race.

fn ts_add(ctx: &mut Ctx) -> Option<Vec<u8>> {
    clear_ts_changed_nothing();
    let strict = strict_options(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 4 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.add' command",
        ));
    }

    let key: Vec<u8> = cmd[1].to_vec();

    // "*" means current time in milliseconds
    let timestamp: u64 = if cmd[2] == b"*" {
        TsInner::now_ms()
    } else {
        match sample_time(cmd[2], strict) {
            Some(n) => n,
            None => return Some(resp_error("ERR TSDB: invalid timestamp")),
        }
    };

    let value: f64 = match std::str::from_utf8(cmd[3])
        .ok()
        .and_then(|s| s.parse().ok())
    {
        Some(v) => v,
        None => return Some(resp_error("ERR TSDB: invalid value")),
    };

    let options = match parse_ts_options(&cmd[4..], OptionsOf::Add, strict) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };

    // Auto-create if missing, applying the options given.
    let (series, created) = match series_for_append(ctx, &key) {
        Ok(found) => found,
        Err(e) => return Some(e),
    };
    let mut replaced = false;
    let result = {
        let mut ts = series.write();
        // The policy the sample is added under: `ON_DUPLICATE`'s, or the
        // series' as the options leave it. A sample it refuses fails the
        // command before anything changes: a failed command is not sent to
        // replicas or the AOF, so the options must not stay applied.
        let policy = options
            .on_duplicate
            .clone()
            .or_else(|| options.duplicate_policy.clone())
            .unwrap_or_else(|| ts.duplicate_policy.clone());
        if policy == DuplicatePolicy::Block && ts.samples.contains_key(&timestamp) {
            return Some(resp_error(crate::types::BLOCKED_DUPLICATE));
        }
        if !created && let Some(existing_ts) = ts.should_ignore(timestamp, value, &policy) {
            mark_ts_changed_nothing();
            return Some(resp_integer(existing_ts as i64));
        }
        if created {
            configure_new(&mut ts, &options);
        } else {
            // As 1.2.0 did, which a log it wrote replays by: a retention, and
            // a duplicate policy (`DUPLICATE_POLICY`, `ON DUPLICATE`), given
            // to an existing series are its own from now on. RedisTimeSeries
            // passes them over there.
            if let Some(retention) = options.retention.filter(|&r| r > 0) {
                ts.retention = retention;
            }
            if let Some(dp) = &options.duplicate_policy {
                ts.duplicate_policy = dp.clone();
            }
        }
        replaced |= !ts.rules.is_empty() && ts.samples.contains_key(&timestamp);
        ts.add_sample_as(timestamp, value, &policy)
    };
    if created {
        let labels = options.labels.unwrap_or_default();
        update_label_index(
            ctx.ts_index,
            &key,
            &crate::types::Labels::default(),
            &labels,
        );
    }

    match result {
        Ok(crate::types::AddResult::Added(stored_ts)) => {
            after_append(ctx, &key, &series, stored_ts, replaced, true);
            Some(resp_integer(stored_ts as i64))
        }
        Ok(crate::types::AddResult::Ignored(existing_ts)) => {
            mark_ts_changed_nothing();
            Some(resp_integer(existing_ts as i64))
        }
        Err(e) => Some(resp_error(e)),
    }
}

// ── TS.MADD ───────────────────────────────────────────────────────────────────
//
// TS.MADD key ts val [key ts val ...]
// Teaching: we group insertions by shard to minimise lock acquisitions.
// Since different keys can land in different shards, we can't batch them
// under one lock. We process sequentially — each triplet is one write lock.

fn ts_madd(ctx: &mut Ctx) -> Option<Vec<u8>> {
    clear_ts_changed_nothing();
    let strict = strict_options(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 4 || !(cmd.len() - 1).is_multiple_of(3) {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.madd' command",
        ));
    }

    let mut added_any = false;
    // One reply per sample: its timestamp, or the error for that sample alone.
    let mut results: Vec<Vec<u8>> = Vec::with_capacity((cmd.len() - 1) / 3);
    for (sample_idx, triple) in cmd[1..].as_chunks::<3>().0.iter().enumerate() {
        let key: &[u8] = triple[0];
        let timestamp: u64 = if triple[1] == b"*" {
            TsInner::now_ms()
        } else {
            match sample_time(triple[1], strict) {
                Some(n) => n,
                None => {
                    results.push(resp_error("ERR TSDB: invalid timestamp"));
                    continue;
                }
            }
        };
        let Some(value) = std::str::from_utf8(triple[2])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
        else {
            results.push(resp_error("ERR TSDB: invalid value"));
            continue;
        };

        // TS.MADD adds to series that exist. A sample for a key that is
        // not there is an error — for that sample; the others are added.
        // (It used to create the series, with default settings.)
        let existing = {
            let shard = store::get_shard(&ctx.store[*ctx.selected_db], key);
            match read_lock!(shard).get(key) {
                Some(ValueRef::TimeSeries(inner)) => Ok(Arc::clone(inner)),
                Some(_) => Err(resp_error(WRONGTYPE)),
                None => Err(resp_error("ERR TSDB: the key does not exist")),
            }
        };
        let series = match existing {
            Ok(series) => series,
            Err(e) => {
                results.push(e);
                continue;
            }
        };
        let (replaced, added) = {
            let mut ts = series.write();
            let replaced = !ts.rules.is_empty() && ts.samples.contains_key(&timestamp);
            (replaced, ts.add_sample(timestamp, value))
        };
        results.push(match added {
            Ok(crate::types::AddResult::Added(stored_ts)) => {
                added_any = true;
                after_append(ctx, key, &series, stored_ts, replaced, true);
                resp_integer(stored_ts as i64)
            }
            Ok(crate::types::AddResult::Ignored(existing_ts)) => {
                mark_ts_madd_ignored(sample_idx);
                resp_integer(existing_ts as i64)
            }
            Err(e) => resp_error(e),
        });
    }

    if !added_any {
        mark_ts_changed_nothing();
    }

    Some(resp_array(results))
}

// ── TS.INCRBY / TS.DECRBY ────────────────────────────────────────────────────
//
// sign = 1.0 for INCRBY, -1.0 for DECRBY.
// The last sample's value is read, then incremented/decremented, then stored
// at the given (or current) timestamp.

fn ts_incrby(ctx: &mut Ctx, sign: f64) -> Option<Vec<u8>> {
    let strict = strict_options(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 3 {
        return Some(resp_error("ERR wrong number of arguments"));
    }

    let key: Vec<u8> = cmd[1].to_vec();

    let delta: f64 = match std::str::from_utf8(cmd[2])
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
    {
        Some(v) => v * sign,
        None => return Some(resp_error("ERR TSDB: invalid value")),
    };

    // TIMESTAMP, and the options a series it creates is made with, as in
    // RedisTimeSeries: RETENTION, CHUNK_SIZE, DUPLICATE_POLICY, LABELS. They
    // were passed over, and the series made with the defaults (#555).
    //
    // From the AOF or a master, a record without 1.2.1's mark is one 1.2.0
    // sent, and is read as 1.2.0 read it (`written_by_1_2_0`).
    let of_1_2_0 = record_of_1_2_0(ctx, cmd);
    let trim = of_1_2_0.is_none();
    let options = match of_1_2_0 {
        Some(v) => v,
        None => match parse_ts_options(&cmd[3..], OptionsOf::IncrBy, strict) {
            Ok(v) => v,
            Err(e) => return Some(e),
        },
    };
    let timestamp = options.timestamp.unwrap_or_else(TsInner::now_ms);

    let (series, created) = match series_for_append(ctx, &key) {
        Ok(found) => found,
        Err(e) => return Some(e),
    };
    let mut replaced = false;
    let added = {
        let mut ts = series.write();
        if created {
            configure_new(&mut ts, &options);
        }
        // A counter only moves forward: the new sample goes at or after the
        // latest one, building on its value (or on 0 for an empty series).
        if ts.last_ts.is_some_and(|last| timestamp < last) {
            return Some(resp_error(
                "ERR TSDB: timestamp must be equal to or higher than the maximum existing timestamp",
            ));
        }
        replaced |= ts.last_ts == Some(timestamp);
        let last_val = ts
            .last_ts
            .and_then(|lt| ts.samples.get(&lt))
            .copied()
            .unwrap_or(0.0);
        // `LAST` whatever the series' duplicate policy: at the latest
        // timestamp this replaces the value. Through `add_sample_as`, as
        // `TS.ADD`, so the retention trims the series (#555); not for a
        // record of 1.2.0, which did not trim.
        if trim {
            ts.add_sample_as(timestamp, last_val + delta, &DuplicatePolicy::Last)
        } else {
            ts.samples.insert(timestamp, last_val + delta);
            ts.last_ts = Some(timestamp);
            Ok(crate::types::AddResult::Added(timestamp))
        }
    };
    if created {
        let labels = options.labels.unwrap_or_default();
        update_label_index(
            ctx.ts_index,
            &key,
            &crate::types::Labels::default(),
            &labels,
        );
    }
    match added {
        Ok(
            crate::types::AddResult::Added(stored_ts) | crate::types::AddResult::Ignored(stored_ts),
        ) => {
            after_append(ctx, &key, &series, stored_ts, replaced, trim);
            Some(resp_integer(stored_ts as i64))
        }
        Err(e) => Some(resp_error(e)),
    }
}

// ── TS.DEL ────────────────────────────────────────────────────────────────────

/// `TS.DEL key from to`. The series' compactions follow, as in
/// RedisTimeSeries (#1249): each closed bucket samples were deleted from is
/// aggregated again from those it has left, or removed when it has none. If
/// the newest samples went, the bucket that holds the newest one left is
/// open again: it leaves the compaction until it closes.
///
/// A command that deletes from a bucket that starts before what the
/// retention keeps is refused, as RedisTimeSeries refuses it. So is one that
/// needs a sample that was trimmed: a bucket that overlaps the retention's
/// window is held whole ([`trim_by_buckets`]), so that takes a window that
/// has moved back since, or samples trimmed before the series had the rule.
/// A record of a version that did not refuse it (from the AOF, a master, or
/// the source of a slot migration) is applied, and leaves a bucket that
/// starts before what the retention keeps as it is, as that version did,
/// unless it is the open one now.
fn ts_del(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;
    if cmd.len() != 4 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.del' command",
        ));
    }
    let key: Vec<u8> = cmd[1].to_vec();
    let from: u64 = match std::str::from_utf8(cmd[2])
        .ok()
        .and_then(|s| s.parse().ok())
    {
        Some(v) => v,
        None => return Some(resp_error("ERR TSDB: wrong fromTimestamp")),
    };
    let to: u64 = match std::str::from_utf8(cmd[3])
        .ok()
        .and_then(|s| s.parse().ok())
    {
        Some(v) => v,
        None => return Some(resp_error("ERR TSDB: wrong toTimestamp")),
    };

    let series = match ts_query::series_at(ctx, &key) {
        Ok(Some(series)) => series,
        Ok(None) => return Some(resp_error("ERR TSDB: the key does not exist")),
        Err(e) => return Some(e),
    };
    // `BTreeMap::range` panics on a range that ends before it starts.
    if from > to {
        return Some(resp_integer(0));
    }
    let live = live_links(ctx, &key, &series).1;

    // The source of a slot migration has applied the command already.
    let may_refuse = strict_options(ctx) && !ctx.bypass_cluster_check;
    if may_refuse && needs_trimmed_samples(ctx, &series, &live, from, to) {
        return Some(resp_error(
            "ERR TSDB: When a series has compactions, deleting samples or compaction buckets \
             beyond the series retention period is not possible",
        ));
    }

    let mut ts = series.write();
    let window = ts.last_ts.map_or(0, |last| ts.window_start(last));
    let past_retention = |start: i128| start.max(0) < window as i128;
    let newest_goes = ts.last_ts.is_some_and(|last| last >= from && last <= to);
    // What is held for the compactions alone is not there to delete.
    let from = from.max(ts.visible_from());
    if from > to {
        return Some(resp_integer(0));
    }

    // BTreeMap has no retain-with-range, so we collect keys to remove first
    // Teaching: this is O(N) over the range — unavoidable for correctness
    let removed: Vec<u64> = ts.samples.range(from..=to).map(|(&k, _)| k).collect();
    for k in &removed {
        ts.samples.remove(k);
    }
    // Rebuild last_ts if it was in the deleted range
    if newest_goes {
        ts.last_ts = ts.samples.keys().next_back().copied();
    }

    let mut updates: Vec<BucketUpdate> = Vec::new();
    if !removed.is_empty() {
        let newest = ts.samples.keys().next_back().copied();
        for rule in &ts.rules {
            if rule.bucket_duration == 0 || !live.contains(&rule.dest_key) {
                continue;
            }
            let bucket_of =
                |t: u64| ts_query::bucket_start(t, rule.align_timestamp, rule.bucket_duration);
            let open = newest.map(bucket_of);
            let mut update = BucketUpdate {
                dest: rule.dest_key.clone(),
                set: Vec::new(),
                remove: Vec::new(),
                reopened: open
                    .filter(|_| newest_goes)
                    .map(|start| ts_query::bucket_bounds(start, rule.bucket_duration).0),
            };
            let mut before = None;
            for start in removed.iter().map(|&t| bucket_of(t)) {
                if before == Some(start) {
                    continue;
                }
                before = Some(start);
                if past_retention(start) {
                    continue;
                }
                let (first, last) = ts_query::bucket_bounds(start, rule.bucket_duration);
                if ts.samples.range(first..=last).next().is_none() {
                    update.remove.push(first);
                } else if open.is_some_and(|open| start < open) {
                    update.set.push(ts_query::bucket_value(&ts, rule, start));
                }
            }
            updates.push(update);
        }
    }
    drop(ts);
    update_compactions(ctx, &key, updates);
    Some(resp_integer(removed.len() as i64))
}

/// Whether `TS.DEL key from to` would aggregate a bucket again, for one of
/// the compactions `live`, that may have lost samples to the retention: one
/// it deletes from, or one it opens again.
fn needs_trimmed_samples(ctx: &Ctx, series: &Series, live: &[String], from: u64, to: u64) -> bool {
    let opened: Vec<(String, u64, f64)> = {
        let ts = series.read();
        let window = ts.last_ts.map_or(0, |last| ts.window_start(last));
        let newest_goes = ts.last_ts.is_some_and(|last| last >= from && last <= to);
        // The newest sample there will be, if the newest there is goes.
        let next_newest = ts.samples.range(..from).next_back().map(|(&at, _)| at);
        let mut opened = Vec::new();
        for rule in &ts.rules {
            if rule.bucket_duration == 0 || !live.contains(&rule.dest_key) {
                continue;
            }
            let bucket_of =
                |t: u64| ts_query::bucket_start(t, rule.align_timestamp, rule.bucket_duration);
            if bucket_of(from).max(0) < window.max(ts.trimmed_to) as i128 {
                return true;
            }
            let Some(at) = next_newest.filter(|_| newest_goes) else {
                continue;
            };
            let start = bucket_of(at);
            if start.max(0) < ts.trimmed_to as i128 {
                return true;
            }
            if start.max(0) < window as i128 {
                let (first, value) = ts_query::bucket_value(&ts, rule, start);
                opened.push((rule.dest_key.clone(), first, value));
            }
        }
        opened
    };
    // A series an earlier version saved may hold a part of the bucket, and
    // does not say so: the compaction has another value for it then.
    opened.iter().any(|(dest, first, value)| {
        series_named(ctx, dest)
            .and_then(|dest| dest.read().samples.get(first).copied())
            .is_some_and(|kept| kept.to_bits() != value.to_bits())
    })
}

// ── TS.GET ────────────────────────────────────────────────────────────────────

fn ts_get(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let resp = crate::commands::handler::effective_resp_for_reply(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.get' command",
        ));
    }
    let key: &[u8] = cmd[1];

    let latest = match cmd.get(2) {
        None => false,
        Some(arg) if arg.eq_ignore_ascii_case(b"LATEST") && cmd.len() == 3 => true,
        Some(_) => return Some(resp_error("ERR TSDB: wrong 3rd argument")),
    };
    let inner = match ts_query::series_read(ctx, key) {
        Ok(Some(inner)) => inner,
        Ok(None) => return Some(resp_error("ERR TSDB: the key does not exist")),
        Err(e) => return Some(e),
    };
    // A compaction's bucket still open, with `LATEST` (#128).
    if latest
        && let Some((at, value)) =
            ts_query::open_bucket(ctx, &inner, &crate::key_bytes::text_of(key))
    {
        return Some(ts_query::sample_reply(resp, at, value));
    }
    let ts = inner.read();
    match ts.last_ts {
        Some(lt) => {
            let val = ts.samples.get(&lt).copied().unwrap_or(0.0);
            Some(ts_query::sample_reply(resp, lt, val))
        }
        None => Some(resp_array(vec![])), // empty series
    }
}

// ── TS.MGET ───────────────────────────────────────────────────────────────────
//
// TS.MGET [LATEST] [WITHLABELS | SELECTED_LABELS l1 l2...] FILTER <filters>

fn ts_mget(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let resp = crate::commands::handler::effective_resp_for_reply(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 3 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.mget' command",
        ));
    }
    let is = |at: usize, word: &str| cmd[at].eq_ignore_ascii_case(word.as_bytes());
    let mut selection = LabelSelection::None;
    let mut filters: Vec<LabelFilter> = Vec::new();
    let mut latest = false;

    let mut i = 1;
    while i < cmd.len() {
        if is(i, "FILTER") {
            filters = match label_filters(&cmd[i + 1..]) {
                Ok(filters) => filters,
                Err(e) => return Some(e),
            };
            break;
        }
        let both = "ERR TSDB: cannot accept WITHLABELS and SELECT_LABELS together";
        if is(i, "LATEST") {
            latest = true;
        } else if is(i, "WITHLABELS") {
            if matches!(selection, LabelSelection::Selected(_)) {
                return Some(resp_error(both));
            }
            selection = LabelSelection::All;
        } else if is(i, "SELECTED_LABELS") {
            if matches!(selection, LabelSelection::All) {
                return Some(resp_error(both));
            }
            let mut names = Vec::new();
            while i + 1 < cmd.len() && !is(i + 1, "FILTER") && !is(i + 1, "WITHLABELS") {
                i += 1;
                names.push(std::str::from_utf8(cmd[i]).unwrap_or("").to_string());
            }
            if names.is_empty() {
                return Some(resp_error(
                    "ERR TSDB: SELECT_LABELS should have at least 1 parameter",
                ));
            }
            selection = LabelSelection::Selected(names);
        }
        i += 1;
    }
    if filters.is_empty() {
        return Some(resp_error("ERR FILTER is required for TS.MGET"));
    }

    // By key, as Redis lists them.
    let mut keys = keys_matching_filters(ctx.store, *ctx.selected_db, ctx.ts_index, &filters);
    keys.sort_by(|a, b| crate::key_bytes::bytes_of(a).cmp(&crate::key_bytes::bytes_of(b)));
    let mut results = Vec::new();
    for k in &keys {
        // The series, and no shard held while it is read: `LATEST` reads its
        // source's as well.
        let raw = crate::key_bytes::bytes_of(k);
        let Ok(Some(inner)) = ts_query::series_at(ctx, &raw) else {
            continue;
        };
        let open = if latest {
            ts_query::open_bucket(ctx, &inner, k)
        } else {
            None
        };
        let ts = inner.read();
        // Latest sample: with `LATEST`, a compaction's open bucket.
        let sample = match (open, ts.last_ts) {
            (Some((at, value)), _) => ts_query::sample_reply(resp, at, value),
            (None, Some(lt)) => {
                let val = ts.samples.get(&lt).copied().unwrap_or(0.0);
                ts_query::sample_reply(resp, lt, val)
            }
            (None, None) => resp_array(vec![]),
        };
        let labels = labels_reply(resp, selected_labels(&selection, &ts.labels));
        results.push((raw.into_owned(), vec![labels, sample]));
    }
    Some(series_reply(resp, results))
}

// ── TS.INFO ───────────────────────────────────────────────────────────────────

/// `TS.INFO key [DEBUG]`, in Redis's shapes: numbers as integers, and in
/// RESP3 a map, with maps for the labels and the rules.
///
/// The samples of a series are not kept in chunks. `chunkCount`, and the
/// `Chunks` of `DEBUG`, are the chunks Redis would keep them in uncompressed:
/// of `chunkSize` bytes, 16 to a sample. `chunkType` is the `ENCODING` the
/// series was made with.
fn ts_info(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let resp = crate::commands::handler::effective_resp_for_reply(ctx);
    let cmd = &ctx.cmd;
    if cmd.len() < 2 || cmd.len() > 3 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.info' command",
        ));
    }
    let key: &[u8] = cmd[1];
    let debug = cmd
        .get(2)
        .is_some_and(|word| word.eq_ignore_ascii_case(b"DEBUG"));

    // Its links that hold, read before the series is, with no lock held.
    let series = match ts_query::series_at(ctx, key) {
        Ok(Some(series)) => series,
        Ok(None) => return Some(resp_error("ERR TSDB: the key does not exist")),
        Err(e) => return Some(e),
    };
    let (live_source, live_dests) = live_links(ctx, key, &series);
    let ts = series.read();

    let number = |n: u64| resp_integer(n as i64);
    let real = |n: f64| {
        if resp >= 3 {
            resp_double_resp3(n)
        } else {
            resp_bulk_str(&n.to_string())
        }
    };
    let samples = ts.samples.len() - ts.held_back();
    let per_chunk = (ts.chunk_size / 16).max(1);
    let chunks = samples.div_ceil(per_chunk).max(1);
    let first = ts.samples.range(ts.visible_from()..).next();
    let all = LabelSelection::All;
    let rules = ts
        .rules
        .iter()
        .filter(|rule| live_dests.contains(&rule.dest_key))
        .map(|rule| {
            let dest = resp_bulk(&crate::key_bytes::bytes_of(&rule.dest_key));
            let fed = vec![
                number(rule.bucket_duration),
                resp_simple(&rule.aggregation.name().to_uppercase()),
                number(rule.align_timestamp),
            ];
            (dest, fed)
        });
    let rules = if resp >= 3 {
        resp_map(
            rules
                .flat_map(|(dest, fed)| [dest, resp_array(fed)])
                .collect(),
        )
    } else {
        resp_array(
            rules
                .map(|(dest, mut fed)| {
                    fed.insert(0, dest);
                    resp_array(fed)
                })
                .collect(),
        )
    };

    let mut fields = vec![
        ("totalSamples", number(samples as u64)),
        (
            "memoryUsage",
            number((ts.samples.len() * 16 + key.len() + 200) as u64),
        ),
        ("firstTimestamp", number(first.map_or(0, |(&at, _)| at))),
        ("lastTimestamp", number(ts.last_ts.unwrap_or(0))),
        ("retentionTime", number(ts.retention)),
        ("chunkCount", number(chunks as u64)),
        ("chunkSize", number(ts.chunk_size as u64)),
        (
            "chunkType",
            resp_simple(if ts.uncompressed {
                "uncompressed"
            } else {
                "compressed"
            }),
        ),
        (
            "duplicatePolicy",
            resp_simple(&ts.duplicate_policy.as_str().to_lowercase()),
        ),
        (
            "labels",
            labels_reply(resp, selected_labels(&all, &ts.labels)),
        ),
        (
            "sourceKey",
            live_source.as_ref().map_or_else(
                || resp_null_for(resp),
                |source| resp_bulk(&crate::key_bytes::bytes_of(source)),
            ),
        ),
        ("rules", rules),
        ("ignoreMaxTimeDiff", number(ts.ignore_max_time_diff)),
        ("ignoreMaxValDiff", real(ts.ignore_max_val_diff)),
    ];
    if debug {
        let times: Vec<u64> = ts
            .samples
            .range(ts.visible_from()..)
            .map(|(&at, _)| at)
            .collect();
        let chunk = |times: &[u64]| {
            let at = |time: Option<&u64>| resp_integer(time.map_or(-1, |&at| at as i64));
            let per_sample = if times.is_empty() {
                0.0
            } else {
                ts.chunk_size as f32 / times.len() as f32
            };
            let fields = [
                ("startTimestamp", at(times.first())),
                ("endTimestamp", at(times.last())),
                ("samples", number(times.len() as u64)),
                ("size", number(ts.chunk_size as u64)),
                ("bytesPerSample", real(f64::from(per_sample))),
            ];
            named(resp, fields)
        };
        let chunks = if times.is_empty() {
            vec![chunk(&[])]
        } else {
            times.chunks(per_chunk).map(chunk).collect()
        };
        fields.push(("keySelfName", resp_bulk(key)));
        fields.push(("Chunks", resp_array(chunks)));
    }
    Some(named(resp, fields))
}

/// Named values: a map in RESP3, else name after value in an array.
fn named(resp: u8, fields: impl IntoIterator<Item = (&'static str, Vec<u8>)>) -> Vec<u8> {
    resp_map_for(
        resp,
        fields
            .into_iter()
            .flat_map(|(name, value)| [resp_simple(name), value])
            .collect(),
    )
}

// ── TS.QUERYINDEX ─────────────────────────────────────────────────────────────

fn ts_queryindex(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;
    if cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.queryindex' command",
        ));
    }
    let filters = match label_filters(&cmd[1..]) {
        Ok(filters) => filters,
        Err(e) => return Some(e),
    };

    // Names: the keys are their bytes_of, sorted as bytes.
    let mut keys: Vec<Vec<u8>> =
        keys_matching_filters(ctx.store, *ctx.selected_db, ctx.ts_index, &filters)
            .iter()
            .map(|name| crate::key_bytes::bytes_of(name).into_owned())
            .collect();
    keys.sort();

    let items: Vec<Vec<u8>> = keys.iter().map(|k| resp_bulk(k)).collect();
    let resp = crate::commands::handler::effective_resp_for_reply(ctx);
    Some(resp_set_for(resp, items))
}

// ── TS.CREATERULE ─────────────────────────────────────────────────────────────
//
// TS.CREATERULE sourceKey destKey AGGREGATION <agg> bucketDuration [alignTimestamp]

fn ts_createrule(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;
    if cmd.len() < 6 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.createrule' command",
        ));
    }
    let src_key: Vec<u8> = cmd[1].to_vec();
    let dest_key: Vec<u8> = cmd[2].to_vec();
    // cmd[3] is "AGGREGATION"
    let agg = match TsAggregation::parse(std::str::from_utf8(cmd[4]).unwrap_or("")) {
        Some(a) => a,
        None => return Some(resp_error("ERR TSDB: Unknown aggregation type")),
    };
    if !cmd[3].eq_ignore_ascii_case(b"AGGREGATION") {
        return Some(resp_error("ERR syntax error"));
    }
    // Zero would be a division by zero on the next sample written.
    let bucket_duration: u64 = match std::str::from_utf8(cmd[5])
        .ok()
        .and_then(|s| s.parse().ok())
    {
        Some(b) if b > 0 => b,
        _ => return Some(resp_error("ERR TSDB: Couldn't parse bucketDuration")),
    };
    if src_key == dest_key {
        return Some(resp_error(
            "ERR TSDB: the source key and destination key should be different",
        ));
    }
    let dest = match ts_query::series_at(ctx, dest_key.as_slice()) {
        Ok(Some(dest)) => dest,
        Ok(None) => return Some(resp_error("ERR TSDB: the key does not exist")),
        Err(e) => return Some(e),
    };
    // As RedisTimeSeries: a compaction has one source, one that still has
    // the rule to it.
    let dest_name = crate::key_bytes::text_of(dest_key.as_slice()).into_owned();
    let src_name = crate::key_bytes::text_of(src_key.as_slice()).into_owned();
    let source = dest.read().source.clone();
    if source
        .as_deref()
        .is_some_and(|source| feeds(ctx, source, &dest_name))
    {
        return Some(resp_error(
            "ERR TSDB: the destination key already has a src rule",
        ));
    }
    let align: u64 = cmd
        .get(6)
        .and_then(|t| std::str::from_utf8(t).ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    // Names (`key_bytes::text_of`), as a snapshot keeps them.
    let rule = CompactionRule {
        dest_key: crate::key_bytes::text_of(dest_key.as_slice()).into_owned(),
        aggregation: agg,
        bucket_duration,
        align_timestamp: align,
    };

    let db = &ctx.store[*ctx.selected_db];
    let shard = store::get_shard(db, &src_key);
    let map = write_lock!(shard);

    match map.get(src_key.as_slice()) {
        Some(ValueRef::TimeSeries(inner)) => {
            let mut ts = inner.write();
            // A rule to this destination already: refused if it holds; a
            // dead one, whose destination names another source or none, is
            // replaced, as RedisTimeSeries drops dead links before it adds
            // one (#593).
            if let Some(at) = ts.rules.iter().position(|r| r.dest_key == rule.dest_key) {
                if source.as_deref() == Some(src_name.as_str()) {
                    return Some(resp_error("ERR TSDB: compaction rule already exists"));
                }
                ts.rules.remove(at);
            }
            ts.rules.push(rule);
            drop(ts);
            drop(map);
            dest.write().source = Some(src_name);
            Some(resp_simple("OK"))
        }
        Some(_) => Some(resp_error(
            "WRONGTYPE Operation against a key holding the wrong kind of value",
        )),
        None => Some(resp_error("ERR TSDB: the key does not exist")),
    }
}

// ── TS.DELETERULE ─────────────────────────────────────────────────────────────

fn ts_deleterule(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;
    if cmd.len() != 3 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'ts.deleterule' command",
        ));
    }
    let src_key: Vec<u8> = cmd[1].to_vec();
    let dest_key: Vec<u8> = cmd[2].to_vec();
    // A dead rule is not there, as RedisTimeSeries has it after dropping
    // dead links: refused, and left as it is (#593).
    let dest_name = crate::key_bytes::text_of(dest_key.as_slice()).into_owned();
    let live = fed_by(
        ctx,
        &dest_name,
        &crate::key_bytes::text_of(src_key.as_slice()),
    );

    let db = &ctx.store[*ctx.selected_db];
    let shard = store::get_shard(db, &src_key);
    let map = write_lock!(shard);

    match map.get(src_key.as_slice()) {
        Some(ValueRef::TimeSeries(inner)) => {
            let mut ts = inner.write();
            if !live {
                return Some(resp_error("ERR TSDB: compaction rule does not exist"));
            }
            let before = ts.rules.len();
            let visible = ts.visible_from();
            ts.rules.retain(|r| r.dest_key != dest_name);
            if ts.rules.is_empty() {
                // What was held for the compactions alone goes with them.
                ts.trim_before(visible);
            }
            if ts.rules.len() == before {
                Some(resp_error("ERR TSDB: compaction rule does not exist"))
            } else {
                drop(ts);
                drop(map);
                // Past its time or not, as on a replica (`series_named`).
                if let Some(dest) = series_named(ctx, &dest_name) {
                    let mut dest = dest.write();
                    if dest.source.as_deref()
                        == Some(&*crate::key_bytes::text_of(src_key.as_slice()))
                    {
                        dest.source = None;
                    }
                }
                Some(resp_simple("OK"))
            }
        }
        Some(_) => Some(resp_error(
            "WRONGTYPE Operation against a key holding the wrong kind of value",
        )),
        None => Some(resp_error("ERR TSDB: the key does not exist")),
    }
}
