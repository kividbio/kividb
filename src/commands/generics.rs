use crate::commands::ctx::Ctx;
use crate::commands::helpers::{
    ERR_INVALID_EXPIRE_EXPIREAT_CMD, ERR_INVALID_EXPIRE_PEXPIRE_CMD,
    ERR_INVALID_EXPIRE_PEXPIREAT_CMD, ExpireModifierFlags, TimeArg, applying_stream, db_index_arg,
    delete_key, delete_key_if_expired, expire_deadline, expire_modifier_allows_set, expire_on_read,
    from_unix_ms, get_expiry, integer_arg, is_expired, lazy_expire_on_read, ms_to_nearest_secs,
    parse_expire_modifier_flags, parse_utf8, set_expiry, take_key, ttl_remaining_ms,
};
use crate::keyspace_events::{KS_GENERIC, notify};
use crate::resp::write::*;
use crate::store;
use crate::store::ValueRef;
use crate::types::KiviDBValue;
use crate::{read_lock, write_lock};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// How many buckets of a shard's table `KEYS` goes through before it looks
/// whether a write waits for the shard ([`keys_of_shard`]): about 2,000 to
/// 3,500 keys, a few hundred microseconds with keys of 2 KB.
const KEYS_PART: usize = 4096;

/// What a `KEYS` has found so far ([`keys_of_shard`]).
#[derive(Default)]
pub(crate) struct KeysFound {
    /// The keys that match, each written as a bulk string of the reply.
    pub(crate) reply: Vec<u8>,
    /// How many are in `reply`.
    pub(crate) returned: usize,
    /// Keys that match but are past their time: not listed, expired once
    /// the walk is over.
    pub(crate) past: Vec<store::Key>,
}

#[cfg(test)]
thread_local! {
    /// Called by the walk, with the shard held, just before it looks whether
    /// a writer waits for the shard (tests).
    static BEFORE_LOOK: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

/// The keys of one shard that match `glob`, added to `found`: `KEYS`'s walk.
///
/// The shard is gone through [`KEYS_PART`] buckets at a time. Between two
/// parts the walk looks whether a writer waits for the shard (the lock
/// cannot be taken again for reading at once); if one does, the walk lets
/// go, and takes the lock again after it. Held for the whole shard, every
/// write to it waited for the walk of the shard: 5 ms a shard for 500,000
/// keys of 2 KB over 32 shards, and ten times that for ten times the keys.
/// With nobody waiting the walk keeps the lock, and costs one look a part.
///
/// A key moves between buckets only when the table grows, rehashes in
/// place, shrinks or takes a step of a growth, and each of those changes
/// `ShardMap::layout`: found changed once the lock is back, the shard is
/// gone through again from its start, what it had found taken back (after
/// two such tries, in one hold). While a table grows, every write changes the
/// layout, so the walk starts that shard again, and after two retries holds
/// it for one pass. Otherwise a key there, unchanged, the whole
/// time is found once, in its bucket. A key deleted and written again
/// while the lock was let go of can come back in a bucket not yet gone
/// through, so a shard whose walk let go of the lock is listed with each
/// key once ([`dedupe_keys`]).
///
/// `always_let_go` lets go between every two parts, and `between` is
/// called with no lock held each time (for tests).
pub(crate) fn keys_of_shard(
    shard: &store::Shard,
    glob: &super::glob_redis::Glob,
    found: &mut KeysFound,
    always_let_go: bool,
    between: &mut dyn FnMut(),
) {
    let (reply_at, returned_at, past_at) = (found.reply.len(), found.returned, found.past.len());
    let mut tries = 0;
    'shard: loop {
        let mut let_go = false;
        let mut map = read_lock!(shard);
        let layout = (map.buckets(), map.layout());
        let part = if tries < 2 { KEYS_PART } else { usize::MAX };
        let mut at = 0usize;
        loop {
            let end = layout.0.min(at.saturating_add(part));
            map.visit_buckets(at, end, &mut |entry| {
                let key = entry.key();
                if !glob.matches(key) {
                    return;
                }
                if entry
                    .expires()
                    .is_some_and(crate::commands::helpers::is_past)
                {
                    found.past.push(store::Key::new(key));
                    return;
                }
                write_bulk(&mut found.reply, key);
                found.returned += 1;
            });
            at = end;
            if at >= layout.0 {
                break;
            }
            #[cfg(test)]
            BEFORE_LOOK.with(|hook| {
                if let Some(hook) = hook.borrow_mut().as_mut() {
                    hook();
                }
            });
            if always_let_go || shard.try_read().is_none() {
                drop(map);
                between();
                let_go = true;
                map = read_lock!(shard);
                if (map.buckets(), map.layout()) != layout {
                    drop(map);
                    found.reply.truncate(reply_at);
                    found.returned = returned_at;
                    found.past.truncate(past_at);
                    tries += 1;
                    continue 'shard;
                }
            }
        }
        drop(map);
        if let_go {
            dedupe_keys(found, reply_at, returned_at);
        }
        return;
    }
}

/// The keys `found` has listed since `reply_at` (`returned_at` of them
/// before), each once: in the order first listed.
#[cold]
#[inline(never)]
fn dedupe_keys(found: &mut KeysFound, reply_at: usize, returned_at: usize) {
    // Each is `$<len>\r\n<key>\r\n`, as `write_bulk` wrote it.
    let mut keys: Vec<std::ops::Range<usize>> = Vec::new();
    let mut at = reply_at;
    let reply = &found.reply;
    while at < reply.len() {
        let digits = at + 1;
        let mut end = digits;
        while reply[end] != b'\r' {
            end += 1;
        }
        let len: usize = std::str::from_utf8(&reply[digits..end])
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0);
        keys.push(end + 2..end + 2 + len);
        at = end + 2 + len + 2;
    }
    let mut seen = std::collections::HashSet::with_capacity(keys.len());
    if keys.iter().all(|key| seen.insert(&reply[key.clone()])) {
        return;
    }
    let mut seen = std::collections::HashSet::with_capacity(keys.len());
    let mut once = Vec::with_capacity(reply.len() - reply_at);
    let mut returned = returned_at;
    for key in &keys {
        if seen.insert(&reply[key.clone()]) {
            write_bulk(&mut once, &reply[key.clone()]);
            returned += 1;
        }
    }
    found.reply.truncate(reply_at);
    found.reply.extend_from_slice(&once);
    found.returned = returned;
}

/// What `OBJECT ENCODING` says of a value.
///
/// Redis keeps a small value in a compact form and a large one in a general
/// one, and the name of the form is something clients look at — to tell an
/// integer from a string, or to check that a structure is still in its
/// small form. Values here are not kept in those forms; the answer is the
/// form Redis would be keeping this value in, by Redis's default limits.
pub(crate) fn encoding_of(value: ValueRef<'_>) -> &'static str {
    match value {
        ValueRef::String(bytes) => {
            let integer = bytes.len() <= 20
                && std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|text| text.parse::<i64>().ok())
                    .is_some_and(|n| n.to_string().as_bytes() == &bytes[..]);
            if integer {
                "int"
            } else if bytes.len() <= 44 {
                "embstr"
            } else {
                "raw"
            }
        }
        // The form it is really kept in: one chunk, or more.
        ValueRef::List(list) => list.read().encoding().name(),
        // The form it is really kept in (#297).
        ValueRef::Set(set) => set.read().encoding().name(),
        // With member TTLs, an array or a block is a `listpackex`, as Redis
        // 8.12 names it.
        ValueRef::SetEx(set) => match set.read().members.encoding() {
            crate::member_set::Encoding::Hashtable => "hashtable",
            _ => "listpackex",
        },
        // The form it is really kept in: a block, or a table and a tree.
        ValueRef::SortedSet(zset) => zset.read().encoding().name(),
        // The form it is really kept in: a block, or a table. With a field
        // TTL a block is a `listpackex`, as Redis names it.
        ValueRef::Hash(hash) => match hash.read().encoding() {
            crate::hash_fields::Encoding::Listpack => "listpack",
            crate::hash_fields::Encoding::Hashtable => "hashtable",
        },
        ValueRef::HashEx(hash) => match hash.read().fields.encoding() {
            crate::hash_fields::Encoding::Listpack => "listpackex",
            crate::hash_fields::Encoding::Hashtable => "hashtable",
        },
        ValueRef::Stream(_) => "stream",
        ValueRef::Array(_) => "sliced-array",
        _ => "raw",
    }
}

/// The end of `EXPIRE`, `PEXPIRE`, `EXPIREAT` and `PEXPIREAT`, once each has
/// read its arguments: `new_abs` is the deadline asked for, and `deletes`
/// whether it is one that deletes the key now (a time to live of zero or
/// less, a moment that has come).
///
/// The `NX` / `XX` / `GT` / `LT` condition is weighed first, as in Redis.
/// The deleting deadline was handled ahead of it, so `EXPIRE k 0 NX` on a
/// key with a time to live deleted it and answered 1, where Redis answers 0
/// and leaves the key as it was (#270). An answer of 0 propagates nothing
/// (`script_feed::expire_feed`); a deletion goes as a `DEL`.
///
/// While the AOF is replayed (`expiry::replaying`) a moment that has come
/// deletes nothing: it is set, as Redis sets it while it loads. The log's
/// `PEXPIREAT k t` was written while `t` was ahead, and the writes after it
/// were made to the key that had it: deleted here, the replayed `HSET k …`
/// that followed made a new key of what came after, with no time to live,
/// for good. Set, the key keeps its deadline, the writes go into it, and
/// expiry takes it out once the load is done, with its `DEL` logged.
///
/// The same on a replica applying its master's stream (`applying_stream`),
/// as Redis's `checkAlreadyExpired` is false there (`server.masterhost`):
/// the master's `PEXPIREAT k t` arrives with `t` past whenever the replica
/// lags, or the master set the time to live inside a transaction or script
/// that ran longer than it. Deleted here, the key was gone on the replica
/// while the master still had it, and the master's next writes to it
/// (`INCR`, `PERSIST`) made a different key on the replica, for good
/// (#665). Set, the replica keeps the key, hidden from reads past its
/// time, until the master's `DEL` or its next writes say what it is.
pub(crate) fn apply_expire(
    ctx: &Ctx,
    key: &[u8],
    new_abs: SystemTime,
    deletes: bool,
    flags: &ExpireModifierFlags,
) -> Vec<u8> {
    let deletes = deletes && !crate::commands::helpers::applying_stream(ctx);
    let db = &ctx.store[*ctx.selected_db];
    let shard = store::get_shard(db, key);
    if !read_lock!(shard).contains_key(key) {
        return resp_integer(0);
    }
    let current = get_expiry(ctx.store, *ctx.selected_db, key);
    if !expire_modifier_allows_set(flags, current, new_abs) {
        return resp_integer(0);
    }
    if deletes {
        let removed = delete_key(ctx.store, *ctx.selected_db, key);
        if removed {
            crate::vector::maybe_request_compaction(ctx.index_store, ctx.compaction_tx, key);
        }
        return resp_integer(if removed { 1 } else { 0 });
    }
    // Past its time since it was looked at: gone, and deleted (#628).
    if !set_expiry(ctx.store, *ctx.selected_db, key, new_abs) {
        return resp_integer(0);
    }
    notify(ctx.pubsub, *ctx.selected_db, KS_GENERIC, "expire", key);
    resp_integer(1)
}

/// A `SORT` `BY` or `GET` pattern taken apart (`sort_pattern_parts`).
struct SortPattern<'a> {
    /// Where its first `*` is.
    star: usize,
    /// What follows the `*` in the key's name.
    suffix: &'a [u8],
    /// The hash field it names after `->`, if any.
    field: Option<&'a [u8]>,
}

/// A `SORT` `BY` or `GET` pattern taken apart. `None` when it has no `*`:
/// it names no key.
fn sort_pattern_parts(pat: &[u8]) -> Option<SortPattern<'_>> {
    let star = memchr::memchr(b'*', pat)?;
    let rest = &pat[star + 1..];
    let (suffix, field) = match memchr::memmem::find(rest, b"->") {
        Some(at) if at + 2 < rest.len() => (&rest[..at], Some(&rest[at + 2..])),
        _ => (rest, None),
    };
    Some(SortPattern {
        star,
        suffix,
        field,
    })
}

/// Whether `SORT` `cmd` reads a field of a hash it does not name, by a `BY`
/// or `GET` pattern. Such a read can find the field past its time, and on a
/// master removes it and sends its `HDEL` (`sort_pattern_value`). That is a
/// write to a key the command holds no order of: its own order, of the keys
/// it names, is held, and a write made inside it takes none more
/// (`write_order`). Another client's write to the hash could then fall
/// between the removal and its `HDEL`, and reach the replicas and the AOF
/// ahead of it, as `HINCRBY h f 1` then `HDEL h f` (#415 review). So such a
/// `SORT` takes the command gate alone, as a script does, which reads keys
/// it does not name too (`handler::takes_the_gate_alone`). Options are read
/// as `keyspec`'s `SORT` reads them.
pub(crate) fn sort_reads_hash_fields(cmd: &[&[u8]]) -> bool {
    sort_patterns(cmd).any(|pat| sort_pattern_parts(pat).is_some_and(|p| p.field.is_some()))
}

/// The `BY` and `GET` patterns of `SORT` or `SORT_RO` `cmd`, read as
/// `keyspec`'s `SORT` reads its options: a `LIMIT`'s two numbers and a
/// `STORE`'s destination are none. Case does not matter.
fn sort_patterns<'a>(cmd: &'a [&'a [u8]]) -> impl Iterator<Item = &'a [u8]> + 'a {
    let mut i = 2;
    std::iter::from_fn(move || {
        while i < cmd.len() {
            let option = cmd[i];
            i += 1;
            if option.eq_ignore_ascii_case(b"LIMIT") {
                i += 2;
            } else if option.eq_ignore_ascii_case(b"BY") || option.eq_ignore_ascii_case(b"GET") {
                let pat = cmd.get(i).copied();
                i += 1;
                if pat.is_some() {
                    return pat;
                }
            } else if option.eq_ignore_ascii_case(b"STORE") {
                i += 1;
            }
        }
        None
    })
}

/// Whether `SORT` or `SORT_RO` `cmd` reads keys it does not name: it has a
/// `BY` or `GET` pattern with a `*` (`tag_locks::walks`).
pub(crate) fn sort_reads_keys_it_does_not_name(cmd: &[&[u8]]) -> bool {
    sort_pattern_outside(cmd, |_| false).is_some()
}

/// For `SORT` or `SORT_RO` `cmd` called by a script held to a hash tag
/// (`lua-parallel-scripts`): the first `BY` or `GET` pattern that can name
/// a key outside the tag, which `may_touch` tells (`tag_locks`). Such a key
/// is one the script does not name and holds no lock of: a client's write
/// to it does not wait for the script, and a field of it the `SORT` finds
/// past its time would be removed and its `HDEL` sent with another write to
/// it in between (#415 review). The command gate taken alone for a `SORT`
/// (`sort_reads_hash_fields`) is no help here, as the script holds the gate
/// already.
///
/// A pattern names keys when it has a `*`; `#` and one without a `*` name
/// none. One that names keys is kept to the tag only when what comes before
/// its `*` holds the whole tag: then every key it names carries that tag,
/// whatever the element (`{q}:w_*`, `{q}:obj:*->w`). Otherwise the element
/// decides the key, and so the tag. String keys count as hashes do: a read
/// of one outside the tag is as much outside it as a `GET` of it would be.
pub(crate) fn sort_pattern_outside<'a>(
    cmd: &'a [&'a [u8]],
    may_touch: impl Fn(&[u8]) -> bool,
) -> Option<&'a [u8]> {
    sort_patterns(cmd).find(|pat| {
        sort_pattern_parts(pat).is_some_and(|p| {
            let prefix = &pat[..p.star];
            crate::tag_locks::tag_of(prefix).is_none() || !may_touch(prefix)
        })
    })
}

/// What the elements of a `SORT` are ordered by.
enum SortKeys {
    Elements,
    /// What a `BY` pattern found for each, or nothing there.
    Texts(Vec<Option<Vec<u8>>>),
    /// The same as numbers, what was not found as 0. `None` if one is no number.
    Numbers(Option<Vec<f64>>),
}

/// Sorts as Redis does: with `alpha` by bytes, what was not found first; otherwise
/// by number, and equal numbers by the bytes of the elements. `descending` turns
/// all of that round. `false` when something to be read as a number is none.
fn sort_elements(
    elements: &mut Vec<Arc<[u8]>>,
    keys: SortKeys,
    alpha: bool,
    descending: bool,
) -> bool {
    let turned = |order: std::cmp::Ordering| if descending { order.reverse() } else { order };
    let scores = match keys {
        SortKeys::Texts(texts) => {
            let mut paired: Vec<_> = texts.into_iter().zip(std::mem::take(elements)).collect();
            paired.sort_by(|a, b| turned(a.0.cmp(&b.0)));
            elements.extend(paired.into_iter().map(|(_, element)| element));
            return true;
        }
        SortKeys::Elements if alpha => {
            elements.sort_unstable_by(|a, b| turned(a.cmp(b)));
            return true;
        }
        SortKeys::Elements => elements
            .iter()
            .map(|element| crate::commands::zset::parse_score(element))
            .collect(),
        SortKeys::Numbers(numbers) => numbers,
    };
    let Some(scores) = scores else {
        return false;
    };
    let mut paired: Vec<_> = scores.into_iter().zip(std::mem::take(elements)).collect();
    paired.sort_unstable_by(|a, b| {
        let by_score = a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal);
        turned(by_score.then_with(|| a.1.cmp(&b.1)))
    });
    elements.extend(paired.into_iter().map(|(_, element)| element));
    true
}

/// What a `SORT ... STORE` leaves at `dst`: the list, or nothing when it is
/// empty, with the event of each; and its reply.
fn store_sorted(ctx: &Ctx, dst: &[u8], list: crate::types::ListValues) -> Vec<u8> {
    let db = *ctx.selected_db;
    let count = list.len() as i64;
    let shard = store::get_shard(&ctx.store[db], dst);
    if count > 0 {
        let list = std::sync::Arc::new(parking_lot::RwLock::new(list));
        write_lock!(shard).insert_expiring(dst, KiviDBValue::List(list), None);
        let class = crate::keyspace_events::KS_LIST;
        notify(ctx.pubsub, db, class, "sortstore", dst);
        return resp_integer(count);
    }
    let removed = write_lock!(shard).remove(dst);
    if removed.is_some() {
        notify(ctx.pubsub, db, KS_GENERIC, "del", dst);
    } else {
        // None there, none made: a transaction watching it goes on.
        crate::watch::unchanged(db, dst);
    }
    resp_integer(0)
}

/// Sorts for a `SORT … STORE` of a log or a stream, which only 1.3.0 and earlier
/// write (later ones write what was stored): by the rules those had, as every
/// other copy of the list was made by them. A `BY` orders by number whatever
/// `ALPHA` says, and what is no number counts as 0.
fn sort_as_logged(
    elements: &mut Vec<Arc<[u8]>>,
    by: Option<&[u8]>,
    weight: impl Fn(&[u8], &[u8]) -> Option<Vec<u8>>,
    sorted_set: bool,
    alpha: bool,
    descending: bool,
) -> bool {
    let number = |text: &[u8]| std::str::from_utf8(text).ok()?.parse::<f64>().ok();
    let turned = |order: std::cmp::Ordering| if descending { order.reverse() } else { order };
    let by_bytes = |elements: &mut Vec<Arc<[u8]>>| {
        elements.sort_unstable_by(|a, b| turned(a.cmp(b)));
    };
    match by {
        Some(by) if by.eq_ignore_ascii_case(b"nosort") => {
            if sorted_set && descending {
                elements.reverse();
            }
            return true;
        }
        Some(by) if !by.contains(&b'*') => {
            by_bytes(elements);
            return true;
        }
        Some(by) => {
            let weights: Vec<_> = elements
                .iter()
                .map(|element| weight(by, element).and_then(|found| number(&found)))
                .collect();
            if weights.iter().any(Option::is_some) {
                let mut paired: Vec<_> = weights
                    .into_iter()
                    .map(|weight| weight.unwrap_or(0.0))
                    .zip(std::mem::take(elements))
                    .collect();
                paired.sort_unstable_by(|a, b| turned(a.0.total_cmp(&b.0)));
                elements.extend(paired.into_iter().map(|(_, element)| element));
                return true;
            }
        }
        None => {}
    }
    if alpha {
        by_bytes(elements);
        return true;
    }
    let all_numbers = std::cell::Cell::new(true);
    elements.sort_unstable_by(|a, b| match (number(a), number(b)) {
        (Some(a), Some(b)) => turned(a.total_cmp(&b)),
        _ => {
            all_numbers.set(false);
            std::cmp::Ordering::Equal
        }
    });
    all_numbers.get()
}

/// What a `SORT` `BY` or `GET` pattern names for `elem`, read as Redis reads
/// it (`lookupKeyByPattern`): the first `*` stands for the element's bytes,
/// and a `->field` after it, with a field name, names a field of the hash
/// at that key. `None` when the pattern has no `*`, or names nothing there.
fn sort_pattern_value(ctx: &Ctx, pat: &[u8], elem: &[u8]) -> Option<Vec<u8>> {
    let SortPattern {
        star,
        suffix,
        field,
    } = sort_pattern_parts(pat)?;
    let mut key = Vec::with_capacity(star + elem.len() + suffix.len());
    key.extend_from_slice(&pat[..star]);
    key.extend_from_slice(elem);
    key.extend_from_slice(suffix);
    let shard = store::get_shard(&ctx.store[*ctx.selected_db], &key);
    let now = crate::types::field_now();
    let mut tried = false;
    loop {
        let map = read_lock!(shard);
        let found = map.peek(&key);
        if !tried {
            // A key a pattern names is a read, counted as Redis counts it.
            crate::stats::record_lookup(found.is_some());
        }
        return match (found, field) {
            (Some(ValueRef::String(s)), None) => Some(s.to_vec()),
            (Some(ValueRef::Hash(h)), Some(field)) => h.read().get_bytes(field).map(|v| v.to_vec()),
            // A field past its deadline is what a hash command makes of it
            // (#415): removed first where this node removes fields, its
            // `HDEL` sent ahead of this `SORT`; kept where the stream or the
            // AOF being applied says when it goes, so that a `STORE` comes
            // out there as it did on the master; hidden from a reader
            // otherwise.
            (Some(ValueRef::HashEx(h)), Some(field)) => {
                let inner = h.read();
                let value = inner.fields.get_bytes(field)?;
                if inner
                    .expiries
                    .get(field)
                    .is_none_or(|at| !crate::types::field_due(*at, now))
                {
                    return Some(value.to_vec());
                }
                match crate::field_expiry::policy(ctx.store) {
                    crate::field_expiry::Policy::Keep => Some(value.to_vec()),
                    crate::field_expiry::Policy::Expire if !tried => {
                        drop(inner);
                        drop(map);
                        tried = true;
                        crate::field_expiry::expire_due(
                            ctx.store,
                            ctx.index_store,
                            *ctx.selected_db,
                            &key,
                            now,
                        );
                        continue;
                    }
                    _ => None,
                }
            }
            _ => None,
        };
    }
}

/// Whether `key`'s value is on disk and an index may want it under the name or
/// in the database it is about to get: it is read back before anything
/// changes, and the command runs again (`store::promote`). A time series is in
/// the index of labels, under its key's name.
fn an_index_needs(ctx: &Ctx, db: usize, key: &[u8]) -> bool {
    if !store::promote::on() {
        return false;
    }
    let map = read_lock!(store::get_shard(&ctx.store[db], key));
    let series = matches!(map.look(key), Some((ValueRef::OnDisk(disk), _))
        if disk.at().kind == store::Kind::TimeSeries);
    (series || !ctx.index_store.none()) && map.want(key)
}

/// What `RENAME` took from one key, put under `dst` in the same database:
/// the value, its time to live, and whether the key is kept out of eviction
/// (`BLESS`), as in Redis; what `dst` had of them goes. A value on disk stays
/// there. Returns whether it is a time series.
fn put_renamed(store: &store::Store, db: usize, taken: store::Taken, dst: &[u8]) -> bool {
    let expires = taken.expires();
    let blessed = taken.blessed();
    let src: Box<[u8]> = taken.key().into();
    let shard = store::get_shard(&store[db], dst);
    let mut series = false;
    let replaced = match taken.into_on_disk() {
        Ok(at) => {
            let at = store::promote::handed_over(at, (&src, db), (dst, db));
            let mut map = write_lock!(shard);
            let replaced = map.insert_on_disk(dst, at, expires);
            if map.is_blessed(dst).unwrap_or(false) != blessed {
                map.set_blessed(dst, blessed);
            }
            replaced
        }
        Err(taken) => {
            let value = taken.into_value();
            series = matches!(value, KiviDBValue::TimeSeries(_));
            let mut map = write_lock!(shard);
            let replaced = map.insert_expiring(dst, value, expires);
            if map.is_blessed(dst).unwrap_or(false) != blessed {
                map.set_blessed(dst, blessed);
            }
            replaced
        }
    };
    // With the shard unlocked.
    drop(replaced);
    series
}

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;

    match name {
        "SCAN" => {
            // SCAN cursor [MATCH pattern] [COUNT count] [TYPE type]
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'scan' command",
                ));
            }
            let (cursor, options) =
                match crate::commands::helpers::scan_arguments(cmd, 1, &["TYPE"]) {
                    Ok(parsed) => parsed,
                    Err(e) => return Some(e),
                };

            // The keyspace is gone through a shard at a time, and each
            // shard in the order of its keys' positions (see
            // `ShardMap::scan`): the cursor is the shard, and the position
            // to go on from in it. Keys written or deleted while a scan is
            // under way do not move the others, and neither does a shard's
            // table growing or shrinking.
            const POSITION_BITS: u32 = crate::store::SCAN_POSITIONS.trailing_zeros();
            let db = &ctx.store[*ctx.selected_db];
            let num_shards = db.len() as u64;
            let mut shard_idx = cursor >> POSITION_BITS;
            let mut position = cursor & (crate::store::SCAN_POSITIONS - 1);
            let pattern = options.pattern.as_deref().map(super::glob_redis::Glob::new);
            let of_type = options.of_type.as_deref();

            // As Redis does, a key is told whether it matches before it is
            // asked whether it is past its time, and only the ones that
            // match are copied (#754): here straight into the reply.
            let walk = || {
                let mut found = Vec::new();
                let mut returned = 0usize;
                // Keys past their time: expired once the shard is let go of.
                let mut past: Vec<crate::store::Key> = Vec::new();
                let mut looked_at = 0usize;
                let mut next_cursor: u64 = 0;
                while shard_idx < num_shards {
                    let map = read_lock!(db[shard_idx as usize]);
                    // A shard is a small part of the keyspace: it is gone
                    // through in a few pages whatever `COUNT` says.
                    let want = options
                        .count
                        .saturating_sub(looked_at)
                        .max(map.len() / 16)
                        .max(1);
                    let next = map.scan(position, want, |entry| {
                        // `COUNT` is how many keys to look at, not how many
                        // to return: the ones of another type count too.
                        looked_at += 1;
                        let key = entry.key();
                        if pattern.as_ref().is_some_and(|glob| !glob.matches(key)) {
                            return;
                        }
                        if of_type
                            .is_some_and(|t| !entry.value().type_name().eq_ignore_ascii_case(t))
                        {
                            return;
                        }
                        if entry
                            .expires()
                            .is_some_and(crate::commands::helpers::is_past)
                        {
                            past.push(crate::store::Key::new(key));
                            return;
                        }
                        write_bulk(&mut found, key);
                        returned += 1;
                    });
                    drop(map);
                    if next != 0 {
                        next_cursor = (shard_idx << POSITION_BITS) | next;
                        break;
                    }
                    shard_idx += 1;
                    position = 0;
                    if looked_at >= options.count {
                        if shard_idx < num_shards {
                            next_cursor = shard_idx << POSITION_BITS;
                        }
                        break;
                    }
                }
                // Falling out of the loop with shard_idx == num_shards means
                // every shard was gone through: next_cursor stays 0 (done).

                // A key past its time is not returned, and is expired as a
                // read of it would expire it. (A key written again since the
                // shard was let go of is not: it was not there all along.)
                for key in &past {
                    lazy_expire_on_read(ctx.store, *ctx.selected_db, key);
                }
                (found, returned, next_cursor)
            };
            // The keys it looks at: no more than `COUNT`, nor than there are.
            // Counted only for a `COUNT` that could be long work.
            let units = if options.count >= crate::commands::helpers::LONG_WORK {
                options.count.min(crate::commands::helpers::db_len(db))
            } else {
                options.count
            };
            // On an io_uring worker, long work is run again on a thread of
            // its own, while this one serves its other connections (#762).
            if crate::deferred::run_elsewhere(&mut ctx.blocking, cmd, units) {
                return Some(crate::pause::HELD_IN_GATE.to_vec());
            }
            let (found, returned, next_cursor) = crate::commands::helpers::long_work(units, walk);

            let cursor = next_cursor.to_string();
            let mut reply = Vec::with_capacity(found.len() + 32);
            reply.extend_from_slice(b"*2\r\n");
            write_bulk(&mut reply, cursor.as_bytes());
            reply.push(b'*');
            reply.extend_from_slice(returned.to_string().as_bytes());
            reply.extend_from_slice(b"\r\n");
            reply.extend_from_slice(&found);
            Some(reply)
        }

        "KEYS" => {
            if cmd.len() != 2 {
                return Some(resp_error("ERR wrong number of arguments for cmd 'keys'"));
            }

            // Any bytes, as Redis's `stringmatchlen` matches them.
            let pattern = cmd[1];

            // On an io_uring worker, long work is run again on a thread of
            // its own, while this one serves its other connections (#762).
            let units = crate::commands::helpers::db_len(&ctx.store[*ctx.selected_db]);
            if crate::deferred::run_elsewhere(&mut ctx.blocking, cmd, units) {
                return Some(crate::pause::HELD_IN_GATE.to_vec());
            }
            let db = &ctx.store[*ctx.selected_db];
            // A shard at a time, and within a shard a part at a time
            // (`keys_of_shard`): nothing waits for the whole walk (#754),
            // and a write waits for no more than a part of a shard's
            // (#1018). Unlike Redis's, which runs alone, the answer is not
            // the keyspace at one instant: a key written or deleted
            // meanwhile may be in it or not. A key there, unchanged, for
            // the whole walk is in it, and no key is in it twice. Only the
            // keys that match are copied.
            //
            // As `SCAN` does: the pattern is made ready once (`schedule:*`
            // is a comparison of bytes, `*/api/*` a search for them, not the
            // matcher's walk through the pattern for each key), a key that
            // matches is told whether it is past its time from its own
            // entry, and is written straight into the reply (#789).
            let glob = super::glob_redis::Glob::new(pattern);
            let walk = || {
                let mut found = KeysFound::default();
                for shard in db.iter() {
                    keys_of_shard(shard, &glob, &mut found, false, &mut || {});
                }
                // A key past its time is not listed, and goes. (A key
                // written again since its shard was let go of is not: it was
                // not there all along.)
                for key in &found.past {
                    lazy_expire_on_read(ctx.store, *ctx.selected_db, key);
                }
                (found.reply, found.returned)
            };
            let (found, returned) = crate::commands::helpers::long_work(units, walk);

            let mut buf = Vec::with_capacity(found.len() + 16);
            buf.push(b'*');
            buf.extend_from_slice(returned.to_string().as_bytes());
            buf.extend_from_slice(b"\r\n");
            buf.extend_from_slice(&found);
            Some(buf)
        }

        "OBJECT" => {
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'object' command",
                ));
            }

            let subcommand = String::from_utf8_lossy(cmd[1]).to_ascii_uppercase();

            match subcommand.as_str() {
                "ENCODING" => {
                    if cmd.len() != 3 {
                        return Some(resp_error(
                            "ERR wrong number of arguments for 'object|encoding' command",
                        ));
                    }
                    let key: &[u8] = cmd[2];
                    let db = *ctx.selected_db;
                    let gone = lazy_expire_on_read(ctx.store, db, key);
                    let map = read_lock!(store::get_shard(&ctx.store[db], key));
                    Some(match map.get(key).filter(|_| !gone) {
                        Some(value) => {
                            crate::stats::record_hit();
                            resp_bulk_str(encoding_of(value))
                        }
                        None => {
                            crate::stats::record_miss();
                            resp_null_bulk()
                        }
                    })
                }
                // What is known of a key's use is known while an eviction
                // policy that goes by it is selected. Redis, which always
                // keeps one or the other, refuses the one it is not keeping.
                "IDLETIME" | "FREQ" => {
                    if cmd.len() != 3 {
                        return Some(resp_error(&format!(
                            "ERR wrong number of arguments for 'object|{}' command",
                            subcommand.to_lowercase()
                        )));
                    }
                    let key: &[u8] = cmd[2];
                    let db = *ctx.selected_db;
                    let gone = lazy_expire_on_read(ctx.store, db, key);
                    // The key's access word, read without counting as a use.
                    let word = if gone {
                        None
                    } else {
                        read_lock!(store::get_shard(&ctx.store[db], key)).access(key)
                    };
                    let Some(word) = word else {
                        crate::stats::record_miss();
                        return Some(resp_null_bulk());
                    };
                    crate::stats::record_hit();
                    let lfu = crate::eviction::policy().is_lfu();
                    let recording = crate::eviction::recording();
                    Some(match (subcommand.as_str(), lfu) {
                        ("FREQ", false) => resp_error(
                            "ERR An LFU maxmemory policy is not selected, access frequency \
                             not tracked. Please note that when switching between policies at \
                             runtime LRU and LFU data will take some time to adjust.",
                        ),
                        ("IDLETIME", true) => resp_error(
                            "ERR An LFU maxmemory policy is selected, idle time not tracked. \
                             Please note that when switching between policies at runtime LRU \
                             and LFU data will take some time to adjust.",
                        ),
                        ("FREQ", true) => resp_integer(crate::eviction::frequency(word) as i64),
                        _ if recording => resp_integer(crate::eviction::idle_seconds(word) as i64),
                        // Nothing is recorded: with `noeviction` and the
                        // policies that do not go by use, keys are not
                        // watched.
                        _ => resp_integer(0),
                    })
                }
                "HELP" => Some(resp_array(
                    [
                        "OBJECT <subcommand> [<arg> [value] [opt] ...]. Subcommands are:",
                        "ENCODING <key>",
                        "    Return the kind of internal representation used in order to store the value",
                        "    associated with a <key>.",
                        "FREQ <key>",
                        "    Return the access frequency index of the <key>. The returned integer is",
                        "    proportional to the logarithm of the recent access frequency of the key.",
                        "IDLETIME <key>",
                        "    Return the idle time of the <key>, that is the approximated number of",
                        "    seconds elapsed since the last access to the key.",
                        "REFCOUNT <key>",
                        "    Return the number of references of the value associated with the specified",
                        "    <key>.",
                        "HELP",
                        "    Print this help.",
                    ]
                    .iter()
                    .map(|line| resp_simple(line))
                    .collect(),
                )),
                "REFCOUNT" => {
                    // Always 1 — every KiviDBValue is behind an Arc but we expose 1
                    // because from Redis's perspective the "object" is referenced once.
                    // Returning the actual Arc::strong_count would expose internal details
                    // and would confuse clients that use REFCOUNT to detect shared objects.
                    if cmd.len() != 3 {
                        return Some(resp_error(
                            "ERR wrong number of arguments for 'object|refcount' command",
                        ));
                    }
                    let key: &[u8] = cmd[2];
                    if is_expired(ctx.store, *ctx.selected_db, key) {
                        expire_on_read(ctx.store, *ctx.selected_db, key);
                        crate::stats::record_miss();
                        return Some(resp_null_bulk());
                    }
                    let db = &ctx.store[*ctx.selected_db];
                    let shard = store::get_shard(db, key);
                    let map = read_lock!(shard);
                    let found = map.contains_key(key);
                    crate::stats::record_lookup(found);
                    if found {
                        Some(resp_integer(1))
                    } else {
                        Some(resp_null_bulk())
                    }
                }
                _ => Some(resp_error("ERR unknown subcommand")),
            }
        }

        "TTL" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'ttl' command",
                ));
            }
            let key: &[u8] = cmd[1];

            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
                crate::stats::record_miss();
                return Some(resp_integer(-2));
            }

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let expires = match read_lock!(shard).look(key) {
                None => {
                    crate::stats::record_miss();
                    return Some(resp_integer(-2)); // key does not exist
                }
                Some((_, expires)) => {
                    crate::stats::record_hit();
                    expires
                }
            };
            match expires {
                None => Some(resp_integer(-1)), // key exists but no TTL
                Some(at) => Some(resp_integer(ms_to_nearest_secs(ttl_remaining_ms(at)))),
            }
        }

        "PERSIST" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'persist' command",
                ));
            }
            let key: &[u8] = cmd[1];

            if crate::commands::helpers::clear_expiry(ctx.store, *ctx.selected_db, key) {
                notify(ctx.pubsub, *ctx.selected_db, KS_GENERIC, "persist", key);
                Some(resp_integer(1))
            } else {
                Some(resp_integer(0))
            }
        }

        "TYPE" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'type' command",
                ));
            }
            let key: &[u8] = cmd[1];

            // Expired keys are invisible — report as "none"
            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
                crate::stats::record_miss();
                return Some(resp_simple("none"));
            }

            let db = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db, key);
            let map = read_lock!(shard);
            match map.look(key) {
                Some((v, _)) => {
                    crate::stats::record_hit();
                    Some(resp_simple(v.type_name()))
                }
                None => {
                    crate::stats::record_miss();
                    Some(resp_simple("none"))
                }
            }
        }

        // ── PEXPIRE ───────────────────────────────────────────────────────────────────
        // Like EXPIRE but the TTL is given in milliseconds.
        // Returns 1 if the key exists and the TTL was set, 0 if the key doesn't exist.
        "PEXPIRE" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'pexpire' command",
                ));
            }
            let key: &[u8] = cmd[1];
            // The options are read before the time, as in Redis.
            let flags = match parse_expire_modifier_flags(cmd.as_slice(), 3) {
                Ok(f) => f,
                Err(msg) => return Some(resp_error(&msg)),
            };
            // The clock is read once, here.
            let (ms, new_exp) = match expire_deadline(
                cmd[2],
                TimeArg::Millis,
                ERR_INVALID_EXPIRE_PEXPIRE_CMD,
                applying_stream(ctx),
            ) {
                Ok(t) => t,
                Err(e) => return Some(resp_error(e)),
            };
            // Only a time to live of zero or less deletes the key here, as
            // `expire_feed` propagates it. `PEXPIRE k 1` found the clock a
            // millisecond on, as it does about once in 650 calls, and deleted
            // the key with nothing propagated: the replica kept it for good.
            // A positive one goes the way every expired key goes, with its
            // `DEL`.
            Some(apply_expire(ctx, key, new_exp, ms <= 0, &flags))
        }

        // ── EXPIREAT ──────────────────────────────────────────────────────────────────
        // Like EXPIRE but the argument is an absolute Unix timestamp in seconds.
        "EXPIREAT" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'expireat' command",
                ));
            }
            let key: &[u8] = cmd[1];
            // Every option, and checked against the others, before anything
            // is touched: only `cmd[3]` was read, and an unknown one was
            // refused after a moment that had come had deleted the key.
            let flags = match parse_expire_modifier_flags(cmd.as_slice(), 3) {
                Ok(f) => f,
                Err(msg) => return Some(resp_error(&msg)),
            };
            // As Redis's `expireGenericCommand`: not an integer, then a
            // time in seconds past `LLONG_MAX / 1000` either way, refused.
            let (_, new_exp) = match expire_deadline(
                cmd[2],
                TimeArg::UnixSecs,
                ERR_INVALID_EXPIRE_EXPIREAT_CMD,
                applying_stream(ctx),
            ) {
                Ok(t) => t,
                Err(e) => return Some(resp_error(e)),
            };
            let now = crate::script_clock::wall_system_time_now();
            Some(apply_expire(ctx, key, new_exp, new_exp <= now, &flags))
        }

        // ── PEXPIREAT ─────────────────────────────────────────────────────────────────
        // Like EXPIREAT but the timestamp is in milliseconds.
        "PEXPIREAT" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'pexpireat' command",
                ));
            }
            let key: &[u8] = cmd[1];
            // As `EXPIREAT`.
            let flags = match parse_expire_modifier_flags(cmd.as_slice(), 3) {
                Ok(f) => f,
                Err(msg) => return Some(resp_error(&msg)),
            };
            // From a stream, 1.2.0's `PEXPIREAT` up to `u64::MAX` is taken
            // as the latest (`applying_stream`).
            let (_, new_exp) = match expire_deadline(
                cmd[2],
                TimeArg::UnixMillis,
                ERR_INVALID_EXPIRE_PEXPIREAT_CMD,
                applying_stream(ctx),
            ) {
                Ok(t) => t,
                Err(e) => return Some(resp_error(e)),
            };
            let now = crate::script_clock::wall_system_time_now();
            Some(apply_expire(ctx, key, new_exp, new_exp <= now, &flags))
        }

        // ── PTTL ──────────────────────────────────────────────────────────────────────
        // Like TTL but returns the remaining time in milliseconds.
        // Returns -1 if no TTL, -2 if key doesn't exist.
        "PTTL" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'pttl' command",
                ));
            }
            let key: &[u8] = cmd[1];

            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
                crate::stats::record_miss();
                return Some(resp_integer(-2));
            }

            let db = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db, key);
            let expires = match read_lock!(shard).look(key) {
                None => {
                    crate::stats::record_miss();
                    return Some(resp_integer(-2));
                }
                Some((_, expires)) => {
                    crate::stats::record_hit();
                    expires
                }
            };
            match expires {
                None => Some(resp_integer(-1)),
                Some(at) => Some(resp_integer(ttl_remaining_ms(at))),
            }
        }

        "RENAME" => {
            if cmd.len() != 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'rename' command",
                ));
            }
            let src: Vec<u8> = cmd[1].to_vec();
            let dst: Vec<u8> = cmd[2].to_vec();

            let db = *ctx.selected_db;
            let db_ref = &ctx.store[db];
            // `remove` takes a key past its time too.
            if is_expired(ctx.store, db, &src) {
                delete_key_if_expired(ctx.store, db, &src);
            }
            // A key renamed to itself stays as it is, as in Redis: it was
            // taken out and put back, a new entry with a new LFU count.
            if src == dst {
                let there = read_lock!(store::get_shard(db_ref, &src)).contains_key(&src);
                return Some(if there {
                    resp_simple("OK")
                } else {
                    resp_error("ERR no such key")
                });
            }

            if an_index_needs(ctx, db, &src) {
                return Some(resp_null_bulk());
            }
            // The number src's document has in each index, for dst's to
            // keep its place (`vector::renamed`).
            crate::vector::renaming(ctx.index_store, db, &src);
            // Remove from src, with its time to live
            let removed = write_lock!(store::get_shard(db_ref, &src)).remove(src.as_slice());
            let Some(taken) = removed else {
                return Some(resp_error("ERR no such key"));
            };
            if put_renamed(ctx.store, db, taken, &dst) {
                crate::commands::ts::renamed(ctx, &src, &dst);
            }
            notify(ctx.pubsub, db, KS_GENERIC, "rename_from", &src);
            notify(ctx.pubsub, db, KS_GENERIC, "rename_to", &dst);
            Some(resp_simple("OK"))
        }

        "RENAMENX" => {
            if cmd.len() != 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'renamenx' command",
                ));
            }
            let src: Vec<u8> = cmd[1].to_vec();
            let dst: Vec<u8> = cmd[2].to_vec();

            let db = *ctx.selected_db;
            let db_ref = &ctx.store[db];

            // Check src exists
            if !read_lock!(store::get_shard(db_ref, &src)).contains_key(&src) {
                return Some(resp_error("ERR no such key"));
            }

            // Check dst does NOT exist
            {
                let shard = store::get_shard(db_ref, &dst);
                let map = read_lock!(shard);
                if map.contains_key(dst.as_slice()) {
                    return Some(resp_integer(0));
                }
            }

            if an_index_needs(ctx, db, &src) {
                return Some(resp_null_bulk());
            }
            // Remove src, write dst; the number src's document has in each
            // index goes to dst's (`vector::renamed`).
            crate::vector::renaming(ctx.index_store, db, &src);
            let removed = write_lock!(store::get_shard(db_ref, &src)).remove(src.as_slice());
            let Some(taken) = removed else {
                return Some(resp_error("ERR no such key"));
            };
            if put_renamed(ctx.store, db, taken, &dst) {
                crate::commands::ts::renamed(ctx, &src, &dst);
            }
            notify(ctx.pubsub, db, KS_GENERIC, "rename_from", &src);
            notify(ctx.pubsub, db, KS_GENERIC, "rename_to", &dst);
            Some(resp_integer(1))
        }

        "COPY" => {
            // COPY source destination [DB destination-db] [REPLACE]
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'copy' command",
                ));
            }
            let src_key: Vec<u8> = cmd[1].to_vec();
            let dst_key: Vec<u8> = cmd[2].to_vec();

            let src_db = *ctx.selected_db;
            let mut dst_db = src_db;
            let mut replace = false;

            let mut i = 3;
            while i < cmd.len() {
                let opt = String::from_utf8_lossy(cmd[i]).to_ascii_uppercase();
                match opt.as_str() {
                    "DB" => {
                        i += 1;
                        // A cluster node has database 0 alone (#484): any
                        // other is out of range, as in Redis 8, where it is
                        // the one database a cluster node has.
                        let stream = applying_stream(ctx);
                        if ctx.cluster.enabled
                            && db_index_arg(cmd.get(i).copied().unwrap_or(b""), stream)
                                .is_some_and(|n| n != 0)
                        {
                            return Some(resp_error("ERR DB index is out of range"));
                        }
                        dst_db = match db_index_arg(cmd.get(i).copied().unwrap_or(b""), stream) {
                            Some(n) if n >= 0 => n as usize,
                            Some(_) => return Some(resp_error("ERR DB index is out of range")),
                            None => {
                                return Some(resp_error(
                                    "ERR value is not an integer or out of range",
                                ));
                            }
                        };
                    }
                    "REPLACE" => replace = true,
                    _ => return Some(resp_error("ERR syntax error")),
                }
                i += 1;
            }

            if dst_db >= ctx.store.len() {
                return Some(resp_error("ERR invalid DB index"));
            }

            // Read source value, and its time to live
            let (value, expiry, blessed) = {
                let db_ref = &ctx.store[src_db];
                let shard = store::get_shard(db_ref, &src_key);
                let map = read_lock!(shard);
                match map.get_expiring(src_key.as_slice()) {
                    // Read back first; the answer is not sent.
                    Some((ValueRef::OnDisk(_), _)) => return Some(resp_integer(0)),
                    // A copy of its own, not another name for the same
                    // value. See `deep_clone`.
                    Some((v, expiry)) => {
                        crate::stats::record_hit();
                        let blessed = map.is_blessed(src_key.as_slice()).unwrap_or(false);
                        (v.deep_clone(), expiry, blessed)
                    }
                    None => {
                        crate::stats::record_miss();
                        return Some(resp_integer(0));
                    }
                }
            };

            // Check destination
            let dst_db_ref = &ctx.store[dst_db];
            {
                let shard = store::get_shard(dst_db_ref, &dst_key);
                let map = read_lock!(shard);
                if map.contains_key(dst_key.as_slice()) && !replace {
                    return Some(resp_integer(0));
                }
            }

            if let KiviDBValue::TimeSeries(series) = &value {
                crate::commands::ts::copied(ctx, &dst_key, series);
            }
            // Write to destination, with the source's time to live (the
            // key replaced may have had one: the copy has the source's, or
            // none).
            // The copy is kept out of eviction if the source is (`BLESS`),
            // and only then, as in Redis.
            {
                let shard = store::get_shard(dst_db_ref, &dst_key);
                let mut map = write_lock!(shard);
                map.insert_expiring(&*dst_key, value, expiry);
                if map.is_blessed(dst_key.as_slice()).unwrap_or(false) != blessed {
                    map.set_blessed(dst_key.as_slice(), blessed);
                }
            }
            notify(ctx.pubsub, dst_db, KS_GENERIC, "copy_to", &dst_key);
            Some(resp_integer(1))
        }

        // `UNLINK` is `DEL` that frees the value somewhere else. Values here
        // are freed where they are dropped, so the two are one command.
        "DEL" | "UNLINK" => {
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'del' command",
                ));
            }

            let mut removed = 0i64;
            // `UNLINK` frees a large value in the background (`lazyfree`);
            // `DEL` frees it here, as Redis does with `lazyfree-lazy-user-del
            // no`, and as `UNLINK` does with `yes` (`lazyfree::release_deleted`).
            let unlink = cmd[0].eq_ignore_ascii_case(b"UNLINK");

            // Any bytes: what a master expires, evicts or migrates away is
            // deleted on its replicas, and in its AOF, by the DEL or UNLINK
            // it sends, whatever its key (#437). A key that is not text was
            // skipped.
            for (at, &key) in cmd.iter().enumerate().skip(1) {
                // Redis: expireIfNeeded deletes volatile keys first; that removal does not add
                // to the DEL count (see redis `delGenericCommand`).
                if is_expired(ctx.store, *ctx.selected_db, key) {
                    if delete_key_if_expired(ctx.store, *ctx.selected_db, key) {
                        crate::vector::maybe_request_compaction(
                            ctx.index_store,
                            ctx.compaction_tx,
                            key,
                        );
                    }
                    continue;
                }
                let deleted = take_key(ctx.store, *ctx.selected_db, key)
                    .map(|value| {
                        if unlink {
                            crate::lazyfree::release(value)
                        } else if !matches!(value, KiviDBValue::String(_)) {
                            // A string is one allocation: freed here, as
                            // it is dropped, with nothing to weigh.
                            crate::lazyfree::release_deleted(&mut ctx.blocking, value)
                        }
                    })
                    .is_some();
                // A document that was deleted left its indexes when the
                // shard was let go of (`ShardMap::remove`).
                if deleted {
                    crate::vector::maybe_request_compaction(
                        ctx.index_store,
                        ctx.compaction_tx,
                        key,
                    );
                    notify(ctx.pubsub, *ctx.selected_db, KS_GENERIC, "del", key);
                    removed += 1;
                } else if (ctx.watch_registry.has_watchers()
                    || crate::tracking::TRACKING_CLIENT_COUNT
                        .load(std::sync::atomic::Ordering::Relaxed)
                        != 0)
                    && !cmd[1..at].contains(&key)
                {
                    // There was nothing to delete: a client watching the key,
                    // or caching it, has seen no change. Unless the key was
                    // named before in this command, and deleted then: `DEL a
                    // a` changes `a`.
                    crate::watch::unchanged(*ctx.selected_db, key);
                }
            }

            Some(resp_integer(removed))
        }

        "MOVE" => {
            // MOVE key db — move key to another database
            if cmd.len() != 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'move' command",
                ));
            }
            // A cluster node has database 0 alone: a key moved to another
            // would be out of every client's reach, and would stop the node
            // from starting again (#484). A test has it moved as before, to
            // give a replica a master holding keys there.
            if ctx.cluster.enabled && !crate::aof::test_behaves_as_before("cluster-move") {
                return Some(resp_error("ERR MOVE is not allowed in cluster mode"));
            }
            let key: Vec<u8> = cmd[1].to_vec();
            let target_db: usize = match db_index_arg(cmd[2], applying_stream(ctx)) {
                Some(n) if n >= 0 => n as usize,
                Some(_) => return Some(resp_error("ERR DB index is out of range")),
                None => return Some(resp_error("ERR value is not an integer or out of range")),
            };

            let src_db = *ctx.selected_db;

            if target_db >= ctx.store.len() || target_db == src_db {
                return Some(resp_integer(0));
            }

            // `remove` takes a key past its time too.
            if is_expired(ctx.store, src_db, &key) {
                delete_key_if_expired(ctx.store, src_db, &key);
            }

            // As in Redis, the key is looked up, a use of it, and the target
            // looked at before anything is taken: a key the target already
            // has is left where it was. It was taken out and put back, a new
            // entry with a new LFU count.
            let src_shard = store::get_shard(&ctx.store[src_db], &key);
            let dst_shard = store::get_shard(&ctx.store[target_db], &key);
            if !read_lock!(src_shard).contains_key(&key) || read_lock!(dst_shard).contains_key(&key)
            {
                return Some(resp_integer(0));
            }
            if an_index_needs(ctx, src_db, &key) {
                return Some(resp_null_bulk());
            }
            let Some(taken) = write_lock!(src_shard).remove(&key) else {
                return Some(resp_integer(0));
            };
            // The entry itself moves: the key's value, time to live and
            // access word go with it, as its object does in Redis. If the
            // target has been given the key meanwhile, it goes back.
            // Its record, if it is on disk, stays as it was written.
            let taken = taken.with_record(|at| {
                store::promote::handed_over(at, (&key, src_db), (&key, target_db))
            });
            let moved = write_lock!(dst_shard).put_back(taken);
            match moved {
                Ok(written_over) => {
                    drop(written_over);
                    Some(resp_integer(1))
                }
                Err(taken) => {
                    let taken = taken.with_record(|at| {
                        store::promote::handed_over(at, (&key, target_db), (&key, src_db))
                    });
                    let back = write_lock!(src_shard).put_back(taken);
                    drop(back);
                    Some(resp_integer(0))
                }
            }
        }

        "SWAPDB" => {
            // SWAPDB db1 db2 — atomically swap two databases
            if cmd.len() != 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'swapdb' command",
                ));
            }
            // As `MOVE`: it would put the dataset in a database a cluster
            // node does not serve (#484).
            if ctx.cluster.enabled {
                return Some(resp_error("ERR SWAPDB is not allowed in cluster mode"));
            }
            let stream = applying_stream(ctx);
            let db1: usize = match db_index_arg(cmd[1], stream) {
                Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
                None => return Some(resp_error("ERR invalid first DB index")),
            };
            let db2: usize = match db_index_arg(cmd[2], stream) {
                Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
                None => return Some(resp_error("ERR invalid second DB index")),
            };

            if db1 >= ctx.store.len() || db2 >= ctx.store.len() {
                return Some(resp_error("ERR invalid DB index"));
            }

            if db1 == db2 {
                return Some(resp_simple("OK"));
            }

            // Each database's indexes cover the other's documents after it.
            if store::promote::on() && !ctx.apply_replication {
                // The lock is let go before the shards are read.
                let indexes: Vec<_> = ctx.index_store.read().values().cloned().collect();
                let covers = |def: &crate::vector::IndexDef| match def.db_index {
                    db if db == db1 => Some(db2),
                    db if db == db2 => Some(db1),
                    _ => None,
                };
                let after: Vec<_> = indexes
                    .iter()
                    .filter_map(|def| Some((&ctx.store[covers(def)?], def)))
                    .collect();
                if let Err(e) = crate::vector::documents_fit(&after) {
                    return Some(resp_error(&e));
                }
            }

            // Swap all shards between db1 and db2
            // We lock each shard pair in ascending index order to avoid deadlock
            let db1_ref = &ctx.store[db1];
            let db2_ref = &ctx.store[db2];

            // With values on disk each pair stays locked until the databases'
            // identities have changed places too: a read of one, which holds
            // its shard, finds the two in step.
            let tiered = store::promote::on();
            let mut held = Vec::new();
            for (shard1, shard2) in db1_ref.iter().zip(db2_ref.iter()) {
                let mut map1 = write_lock!(shard1);
                let mut map2 = write_lock!(shard2);
                std::mem::swap(&mut *map1, &mut *map2);
                if tiered {
                    held.push((map1, map2));
                }
            }
            if tiered {
                store::promote::swap_identities(db1, db2);
            }
            drop(held);

            Some(resp_simple("OK"))
        }

        "RANDOMKEY" => {
            // A key picked at random: from a shard picked at random in
            // proportion to its keys, so that every key is as likely as any
            // other (in cluster mode one busy hash tag fills one shard, and
            // picked evenly its keys came up far less often than the rest,
            // #294), and, if that one is empty by now, from the ones after
            // it. A key whose time has run out is not a key: it is removed,
            // and another picked, for as long as it takes, as in Redis
            // (#566): each pick that removes one leaves one fewer to pick.
            //
            // An expired key that stays (on a replica, while writes are
            // paused, or while loading) could be picked again and again:
            // after 100 of those, as in Redis, the answer is one of them.
            //
            // Whether expired keys stay is asked again at every pick, as
            // Redis does: a pause that begins while this looks must not
            // leave it looking for ever.
            let db = *ctx.selected_db;
            let shards = ctx.store[db].len();
            let expired_keys_stay = || {
                crate::pause::expiry_deferred()
                    || crate::expiry::held()
                    || crate::expiry::of(ctx.store)
                        .as_ref()
                        .is_some_and(crate::expiry::Target::on_replica)
            };
            let mut kept_expired = 0;
            loop {
                let mut weights = Vec::with_capacity(shards);
                crate::store::shard_weights(&ctx.store[db], false, &mut weights);
                let start = crate::store::pick_weighted(&weights, rand::random::<usize>())
                    .unwrap_or_else(|| rand::random::<usize>() % shards.max(1));
                let picked = (0..shards).find_map(|step| {
                    let map = read_lock!(ctx.store[db][(start + step) % shards]);
                    map.random_entry(rand::random::<usize>)
                        .map(|(key, _)| crate::store::Key::new(key))
                });
                match picked {
                    None => break Some(resp_null_bulk()),
                    Some(key) if lazy_expire_on_read(ctx.store, db, &key) => {
                        if expired_keys_stay() {
                            kept_expired += 1;
                            if kept_expired == 100 {
                                break Some(resp_bulk(&key));
                            }
                        }
                    }
                    Some(key) => break Some(resp_bulk(&key)),
                }
            }
        }

        "TOUCH" => {
            // TOUCH key [key ...]
            // Returns the count of keys that exist (expired keys count as absent).
            // What it is for — marking the keys as used — the lookup below
            // does, as every command's lookups of its keys do: see
            // `store::AccessScope`.
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'touch' command",
                ));
            }
            let db = &ctx.store[*ctx.selected_db];
            let mut count = 0i64;
            for raw_key in cmd.iter().skip(1) {
                let key: &[u8] = raw_key;
                if is_expired(ctx.store, *ctx.selected_db, key) {
                    expire_on_read(ctx.store, *ctx.selected_db, key);
                    crate::stats::record_miss();
                    continue;
                }
                let shard = store::get_shard(db, key);
                if read_lock!(shard).contains_key(key) {
                    crate::stats::record_hit();
                    count += 1;
                } else {
                    crate::stats::record_miss();
                }
            }
            Some(resp_integer(count))
        }

        "DUMP" => {
            // DUMP key
            // Serializes the value at key to a binary string in KiviDB's snapshot
            // format, wrapped in a 10-byte envelope (2-byte version + 8-byte CRC64).
            // Returns nil if the key does not exist.
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'dump' command",
                ));
            }
            let key: &[u8] = cmd[1];
            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
                crate::stats::record_miss();
                return Some(resp_null_bulk());
            }
            let db = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db, key);
            let map = read_lock!(shard);
            let value = match map.get(key) {
                // Read back first; the answer is not sent.
                Some(ValueRef::OnDisk(_)) => return Some(resp_null_bulk()),
                Some(v) => {
                    crate::stats::record_hit();
                    v.to_value()
                }
                None => {
                    crate::stats::record_miss();
                    return Some(resp_null_bulk());
                }
            };
            drop(map);

            // The value in our snapshot encoding, followed by a 10-byte
            // trailer: 2-byte version + CRC64 of the encoding.
            match crate::snapshot::dump_payload(&value) {
                Ok(out) => Some(resp_bulk(&out)),
                Err(e) => Some(resp_error(&format!("ERR serialization failed: {e}"))),
            }
        }

        "RESTORE" => {
            // RESTORE key ttl serialized-value [REPLACE] [ABSTTL]
            // [IDLETIME seconds] [FREQ frequency]
            if cmd.len() < 4 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'restore' command",
                ));
            }
            let key: Vec<u8> = cmd[1].to_vec();
            let stream = applying_stream(ctx);
            let ttl_ms: u64 = match integer_arg(cmd[2], stream) {
                Some(n) if n >= 0 => n as u64,
                Some(_) => return Some(resp_error("ERR Invalid TTL value, must be >= 0")),
                None => return Some(resp_error("ERR value is not an integer or out of range")),
            };
            let payload = &cmd[3];

            // Parse options
            let mut replace = false;
            let mut absttl = false;
            let mut idle: Option<u64> = None;
            let mut freq: Option<u8> = None;
            let mut i = 4usize;
            while i < cmd.len() {
                let option = parse_utf8(cmd[i]).map(|s| s.to_ascii_uppercase());
                let value = cmd.get(i + 1).and_then(|v| parse_utf8(v));
                match option.as_deref() {
                    Some("REPLACE") => replace = true,
                    Some("ABSTTL") => absttl = true,
                    Some("IDLETIME") if value.is_some() && freq.is_none() => {
                        match integer_arg(cmd[i + 1], stream) {
                            Some(seconds) if seconds >= 0 => idle = Some(seconds as u64),
                            Some(_) => {
                                return Some(resp_error(
                                    "ERR Invalid IDLETIME value, must be >= 0",
                                ));
                            }
                            None => {
                                return Some(resp_error(
                                    "ERR value is not an integer or out of range",
                                ));
                            }
                        }
                        i += 1;
                    }
                    Some("FREQ") if value.is_some() && idle.is_none() => {
                        match integer_arg(cmd[i + 1], stream) {
                            Some(count @ 0..=255) => freq = Some(count as u8),
                            Some(_) => {
                                return Some(resp_error(
                                    "ERR Invalid FREQ value, must be >= 0 and <= 255",
                                ));
                            }
                            None => {
                                return Some(resp_error(
                                    "ERR value is not an integer or out of range",
                                ));
                            }
                        }
                        i += 1;
                    }
                    Some("IDLETIME") | Some("FREQ") if value.is_some() => {
                        return Some(resp_error(
                            "ERR IDLETIME and FREQ cannot be set at the same time.",
                        ));
                    }
                    _ => return Some(resp_error("ERR syntax error")),
                }
                i += 1;
            }

            // Redis checks BUSYKEY before validating the serialized payload (invalid DUMP must
            // still report an existing key).
            let db_idx = *ctx.selected_db;
            if !replace {
                let db = &ctx.store[db_idx];
                let shard = store::get_shard(db, &key);
                let map = read_lock!(shard);
                if map.contains_key(key.as_slice()) {
                    return Some(resp_error("BUSYKEY Target key name already exists."));
                }
            }

            // Verify the trailer (version + checksum) and decode. A
            // probabilistic value is held to `maxmemory` for a client by
            // the size its payload declares, before that is allocated
            // (room for it was made before the command took its key:
            // `sketch::room`).
            let longest = longest_compressed(stream);
            let (value, no_room) = crate::sketch::room::loading_for_client(ctx, || {
                crate::snapshot::lzf::at_most(longest, || {
                    crate::snapshot::restore_payload_checked(payload)
                })
            });
            let value = match value {
                Ok(v) => v,
                Err(_) if no_room => {
                    return Some(resp_error(
                        "OOM command not allowed when used memory > 'maxmemory'.",
                    ));
                }
                Err(e) => return Some(resp_error(&e.message())),
            };

            // A series restored has no links to other series, as in
            // RedisTimeSeries (`RestoreKey`): a payload of 1.2.0, or
            // `MIGRATE` from a node of 1.2.0, carries its compaction rules
            // and source, by key name (#593). An atomic slot migration sends
            // the rules among the keys it moves as `TS.CREATERULE`s.
            if let KiviDBValue::TimeSeries(series) = &value {
                let mut series = series.write();
                series.rules.clear();
                series.source = None;
            }

            // A restored series has to be findable by its labels, the same as
            // one made with TS.CREATE.
            let ts_labels: Vec<(String, String)> = match &value {
                KiviDBValue::TimeSeries(series) => series
                    .read()
                    .labels
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                _ => Vec::new(),
            };

            // Store it, with its time to live: at most `i64::MAX` ms after
            // the epoch, the latest any command sets. One past it read back
            // negative, and its `PEXPIREAT` was refused where it was sent on.
            let expires_at = (ttl_ms > 0).then(|| {
                let at_ms = if absttl {
                    ttl_ms
                } else {
                    (crate::script_clock::ttl_wall_ms_now() as u64).saturating_add(ttl_ms)
                };
                from_unix_ms(at_ms.min(i64::MAX as u64))
            });
            crate::commands::helpers::store_value_expiring(
                ctx.store, db_idx, &key, value, expires_at,
            );
            if !ts_labels.is_empty() {
                let mut index = write_lock!(ctx.ts_index);
                for (label, label_value) in ts_labels {
                    // The index holds names (`key_bytes::text_of`).
                    index
                        .entry(format!("{label}={label_value}"))
                        .or_default()
                        .insert(crate::key_bytes::text_of(&key).into_owned());
                }
            }

            if crate::eviction::recording() {
                crate::eviction::restored(ctx.store, db_idx, key.as_slice(), idle, freq);
            }

            crate::keyspace_events::notify(
                ctx.pubsub,
                db_idx,
                crate::keyspace_events::KS_GENERIC,
                "restore",
                &key,
            );
            Some(resp_simple("OK"))
        }

        "SORT" | "SORT_RO" => {
            // SORT key [BY pattern] [LIMIT offset count] [GET pattern [...]]
            //          [ASC|DESC] [ALPHA] [STORE destination]
            // SORT_RO is identical but rejects STORE.
            let is_ro = name == "SORT_RO";
            if cmd.len() < 2 {
                return Some(resp_error(&format!(
                    "ERR wrong number of arguments for '{}' command",
                    name.to_ascii_lowercase()
                )));
            }
            let key: &[u8] = cmd[1];

            // A source past its time is a missing one: an empty array, or with
            // STORE, the destination deleted and 0, as for any missing key.
            // It returned the empty array here, STORE or not, and left the
            // destination as it was.
            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
            }

            // ── Parse options ──────────────────────────────────────────────────
            let mut alpha = false;
            let mut descending = false;
            let mut limit_offset: usize = 0;
            let mut limit_count: Option<usize> = None;
            // The destination and the patterns are bytes, as keys are.
            let mut store_dst: Option<Vec<u8>> = None;
            let mut by_pattern: Option<Vec<u8>> = None;
            let mut get_patterns: Vec<Vec<u8>> = Vec::new();

            let mut i = 2usize;
            while i < cmd.len() {
                let tok = match parse_utf8(cmd[i]) {
                    Some(s) => s.to_ascii_uppercase(),
                    None => return Some(resp_error("ERR syntax error")),
                };
                match tok.as_str() {
                    "ALPHA" => alpha = true,
                    "ASC" => descending = false,
                    "DESC" => descending = true,
                    "LIMIT" => {
                        if i + 2 >= cmd.len() {
                            return Some(resp_error("ERR syntax error"));
                        }
                        // Before the first element is the first element.
                        limit_offset = match integer_arg(cmd[i + 1], applying_stream(ctx)) {
                            Some(n) => n.max(0) as usize,
                            None => {
                                return Some(resp_error(
                                    "ERR value is not an integer or out of range",
                                ));
                            }
                        };
                        limit_count = match integer_arg(cmd[i + 2], applying_stream(ctx)) {
                            Some(n) if n >= 0 => Some(n as usize),
                            Some(_) => None, // -1 means all
                            None => {
                                return Some(resp_error(
                                    "ERR value is not an integer or out of range",
                                ));
                            }
                        };
                        i += 2;
                    }
                    "STORE" => {
                        if is_ro {
                            return Some(resp_error("ERR syntax error"));
                        }
                        i += 1;
                        store_dst = match cmd.get(i) {
                            Some(b) => Some(b.to_vec()),
                            None => return Some(resp_error("ERR syntax error")),
                        };
                    }
                    "BY" => {
                        i += 1;
                        by_pattern = match cmd.get(i) {
                            Some(b) => Some(b.to_vec()),
                            None => return Some(resp_error("ERR syntax error")),
                        };
                    }
                    "GET" => {
                        i += 1;
                        match cmd.get(i) {
                            Some(b) => get_patterns.push(b.to_vec()),
                            None => return Some(resp_error("ERR syntax error")),
                        };
                    }
                    _ => return Some(resp_error("ERR syntax error")),
                }
                i += 1;
            }

            // A `BY` pattern with a `*`, and a `GET` pattern other than `#`,
            // read keys named by the elements. As in Redis, they need read
            // access to every key. A `BY` with no `*` reads no key: it only
            // skips the sort.
            let by_reads_keys = by_pattern.as_deref().is_some_and(|p| p.contains(&b'*'));
            let get_reads_keys = get_patterns.iter().any(|p| p.as_slice() != b"#");
            if by_reads_keys || get_reads_keys {
                let acl = ctx.acl_store.read();
                let restricted = acl
                    .get(ctx.authenticated_user)
                    .is_some_and(|user| !user.reads_all_keys());
                if restricted {
                    let option = if by_reads_keys { "BY" } else { "GET" };
                    return Some(resp_error(&format!(
                        "ERR {option} option of SORT denied due to insufficient ACL permissions."
                    )));
                }
            }

            // ── Collect elements ───────────────────────────────────────────────
            let db = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db, key);
            // A set with member TTLs whose members are due is settled first
            // where this node removes them: the members removed, and their
            // `SREM` sent, ahead of this command.
            let due = matches!(
                read_lock!(shard).get(key),
                Some(ValueRef::SetEx(s)) if super::set_card::due_first(ctx, s)
            );
            if due {
                super::set_card::expire_members(ctx, &[key]);
            }
            let map = read_lock!(shard);
            let missing = !map.contains_key(key);

            // Millions of elements, on an io_uring worker: run again on a
            // thread of its own, while this one serves its other
            // connections (#762). Not with `STORE`, which writes; nor in
            // cluster mode, where it would be routed again (`deferred`).
            if store_dst.is_none() && !ctx.cluster.enabled {
                let len = match map.get(key) {
                    Some(ValueRef::List(l)) => l.read().len(),
                    Some(ValueRef::Set(s)) => s.read().len(),
                    Some(ValueRef::SetEx(s)) => s.read().len(),
                    Some(ValueRef::SortedSet(z)) => z.read().len(),
                    _ => 0,
                };
                if len >= crate::commands::helpers::LONG_WORK
                    && crate::deferred::run_elsewhere(&mut ctx.blocking, cmd, len)
                {
                    return Some(crate::pause::HELD_IN_GATE.to_vec());
                }
            }

            // Counted here, after the move to a thread of its own, which runs
            // the command again.
            crate::stats::record_lookup(!missing);
            let mut elements: Vec<Arc<[u8]>> = match map.get(key) {
                None => vec![], // ← don't return, just give empty vec
                Some(ValueRef::List(l)) => l.read().iter().map(|e| e.to_shared()).collect(),
                Some(ValueRef::Set(s)) => s.read().iter().map(|m| m.to_shared()).collect(),
                // A reply leaves out the members due that this node does
                // not show, as in Redis 8.12. `STORE` takes every member, as
                // a replica or an AOF replay applying it finds the set.
                Some(ValueRef::SetEx(s)) => {
                    let inner = s.read();
                    let now = crate::types::field_now();
                    inner
                        .members
                        .iter()
                        .filter(|m| store_dst.is_some() || !inner.hides(m, now))
                        .map(|m| m.to_shared())
                        .collect()
                }
                Some(ValueRef::SortedSet(z)) => {
                    z.read().iter().map(|(m, _)| m.to_shared()).collect()
                }
                Some(_) => {
                    return Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ));
                }
            };
            // A list and a sorted set have an order of their own, which a `BY`
            // without a `*` (`BY nosort`) keeps — backwards, with `DESC`.
            let has_an_order = matches!(
                map.get(key),
                Some(ValueRef::List(_) | ValueRef::SortedSet(_))
            );
            let in_score_order = matches!(map.get(key), Some(ValueRef::SortedSet(_)));
            let alpha_given = alpha;
            drop(map);

            // ── BY <pattern>: resolve sort keys via external key lookups ──────────────
            //
            // Pattern syntax: "weight_*" → replace * with the element value.
            // For Hash fields: "obj_*->field" → look up key obj_{elem}, read field.
            // Missing keys sort as 0.0 (numeric) or "" (alpha), matching Redis.
            //
            // A pattern with no `*` skips this entirely.
            let unsorted = by_pattern.as_deref().is_some_and(|p| !p.contains(&b'*'));
            // What is stored, or given to a script, has an order in any case: that
            // of the bytes.
            let order_matters =
                store_dst.is_some() || crate::replication::script_feed::in_script_call();
            let (unsorted, alpha) = match unsorted && !has_an_order && order_matters {
                true => (false, true),
                false => (unsorted, alpha),
            };
            // What each element is ordered by, where that is not the element.
            let logged = applying_stream(ctx);
            let found = elements.iter();
            let sort_keys = match by_pattern.as_deref().filter(|p| p.contains(&b'*')) {
                _ if logged => SortKeys::Elements,
                None => SortKeys::Elements,
                Some(pat) if alpha => {
                    SortKeys::Texts(found.map(|e| sort_pattern_value(ctx, pat, e)).collect())
                }
                // Read as they are found: only the numbers are kept.
                Some(pat) => SortKeys::Numbers(
                    found
                        .map(|e| match sort_pattern_value(ctx, pat, e) {
                            Some(weight) => super::zset::parse_score(&weight),
                            None => Some(0.0),
                        })
                        .collect(),
                ),
            };

            if missing {
                if let Some(ref dst) = store_dst {
                    return Some(store_sorted(ctx, dst, Default::default()));
                }
                return Some(resp_array(vec![]));
            }

            // ── Sort ───────────────────────────────────────────────────────────
            // On Tokio, the sort of millions of elements is long work: run
            // as such (`long_work`). `false` for a value that is no number.
            let units = elements.len();
            let sorted = crate::commands::helpers::long_work(units, || {
                if logged {
                    return sort_as_logged(
                        &mut elements,
                        by_pattern.as_deref(),
                        |pat, elem| sort_pattern_value(ctx, pat, elem),
                        in_score_order,
                        alpha_given,
                        descending,
                    );
                }
                if !unsorted {
                    return sort_elements(&mut elements, sort_keys, alpha, descending);
                }
                if has_an_order && descending {
                    elements.reverse();
                }
                true
            });
            if !sorted {
                return Some(resp_error(
                    "ERR One or more scores can't be converted into double",
                ));
            }

            // ── Apply LIMIT ────────────────────────────────────────────────────
            let total = elements.len();
            let start = limit_offset.min(total);
            let elements: Vec<Arc<[u8]>> = match limit_count {
                Some(count) => elements.into_iter().skip(start).take(count).collect(),
                None => elements.into_iter().skip(start).collect(),
            };

            // Build raw output values (before RESP encoding) — used for both
            // the client response AND STORE.
            // `None` is a lookup that found nothing: nil in the reply, an
            // empty string in a `STORE`d list (as in Redis). An empty string
            // that was found is an empty string, not a nil.
            let raw_output: Vec<Option<Vec<u8>>> = if get_patterns.is_empty() {
                elements.iter().map(|e| Some(e.to_vec())).collect()
            } else {
                let mut out = Vec::with_capacity(elements.len() * get_patterns.len());
                for elem in &elements {
                    for pat in &get_patterns {
                        if pat.as_slice() == b"#" {
                            out.push(Some(elem.to_vec()));
                        } else {
                            out.push(sort_pattern_value(ctx, pat, elem));
                        }
                    }
                }
                out
            };

            // A value a pattern names is on disk: read back before anything is
            // stored. This answer is not sent.
            if store::promote::met() {
                return Some(resp_null_bulk());
            }

            // ── STORE → write result as List, return count ─────────────────────
            if let Some(ref dst) = store_dst {
                let new_list: crate::types::ListValues = raw_output
                    .iter()
                    .map(|v| v.as_deref().unwrap_or_default())
                    .collect();
                return Some(store_sorted(ctx, dst, new_list));
            }
            // SORT ... GET pattern yields a nil per unresolved lookup, nested
            // inside the result array.
            let nil = resp_null_for(crate::commands::handler::effective_resp_for_reply(ctx));
            let resp_output: Vec<Vec<u8>> = raw_output
                .iter()
                .map(|v| match v {
                    Some(v) => resp_bulk(v),
                    None => nil.clone(),
                })
                .collect();
            Some(resp_array(resp_output))
        }

        // ── EXPIRETIME ────────────────────────────────────────────────────────────────
        // Returns the absolute Unix timestamp (seconds) at which the key will expire.
        //   -1 if the key exists but has no TTL
        //   -2 if the key does not exist or is already expired
        //
        // Stored expiry is absolute wall time (`SystemTime`).
        "EXPIRETIME" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'expiretime' command",
                ));
            }
            let key: &[u8] = cmd[1];

            // Lazy-evict expired keys, same as TTL/PTTL do.
            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
                crate::stats::record_miss();
                return Some(resp_integer(-2));
            }

            let db = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db, key);
            let exp = match read_lock!(shard).look(key) {
                None => {
                    crate::stats::record_miss();
                    return Some(resp_integer(-2));
                }
                Some((_, None)) => {
                    crate::stats::record_hit();
                    return Some(resp_integer(-1));
                }
                Some((_, Some(at))) => {
                    crate::stats::record_hit();
                    from_unix_ms(at)
                }
            };

            Some(resp_integer(system_time_to_unix(exp, TimeUnit::Secs)))
        }

        // ── PEXPIRETIME ───────────────────────────────────────────────────────────────
        // Same as EXPIRETIME but returns the Unix timestamp in milliseconds.
        "PEXPIRETIME" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'pexpiretime' command",
                ));
            }
            let key: &[u8] = cmd[1];

            if is_expired(ctx.store, *ctx.selected_db, key) {
                expire_on_read(ctx.store, *ctx.selected_db, key);
                crate::stats::record_miss();
                return Some(resp_integer(-2));
            }

            let db = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db, key);
            let exp = match read_lock!(shard).look(key) {
                None => {
                    crate::stats::record_miss();
                    return Some(resp_integer(-2));
                }
                Some((_, None)) => {
                    crate::stats::record_hit();
                    return Some(resp_integer(-1));
                }
                Some((_, Some(at))) => {
                    crate::stats::record_hit();
                    from_unix_ms(at)
                }
            };

            Some(resp_integer(system_time_to_unix(exp, TimeUnit::Millis)))
        }

        _ => None, // ← tells the router this module doesn't handle it
    }
}

// ── Time conversion helper ────────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum TimeUnit {
    Secs,
    Millis,
}

fn system_time_to_unix(exp: SystemTime, unit: TimeUnit) -> i64 {
    // Saturated: cut to 64 bits, a far deadline read back negative.
    let d = exp.duration_since(UNIX_EPOCH).unwrap_or_default();
    match unit {
        // To the nearest second, as `TTL` (Redis's `(ms + 500) / 1000`).
        TimeUnit::Secs => ms_to_nearest_secs(i64::try_from(d.as_millis()).unwrap_or(i64::MAX)),
        TimeUnit::Millis => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
    }
}

/// `RESTORE`, only asked what it wants (`sketch::room`): a payload that may
/// hold a probabilistic value is decoded as far as the size the value
/// declares, which its reader then says (`sketch::room::declared`), and no
/// further; any other payload is not decoded, and wants nothing beyond
/// what every write is given room for.
pub(crate) fn restore_wanted(ctx: &Ctx) {
    let Some(payload) = ctx.cmd.get(3) else {
        return;
    };
    // Refused `BUSYKEY` when it runs: it wants nothing.
    let replace = ctx.cmd[4..]
        .iter()
        .any(|a| a.eq_ignore_ascii_case(b"REPLACE"));
    if !replace {
        let key = ctx.cmd[1];
        let shard = store::get_shard(&ctx.store[*ctx.selected_db], key);
        if read_lock!(shard).contains_key(key) {
            return;
        }
    }
    if crate::snapshot::payload_may_hold_sketch(payload) {
        let _ = crate::snapshot::lzf::at_most(longest_compressed(applying_stream(ctx)), || {
            crate::snapshot::restore_payload_checked(payload)
        });
    }
}

/// How long a compressed string in a `RESTORE` or `FUNCTION RESTORE`
/// payload may be once decompressed: as long as a client can write one, from a client; a master's
/// stream or the AOF (`stream`) is applied as it is.
pub(crate) fn longest_compressed(stream: bool) -> usize {
    if stream {
        usize::MAX
    } else {
        crate::snapshot::lzf::CLIENT_MAX_LEN
    }
}

#[cfg(test)]
mod restore_limit_tests {
    #[test]
    fn a_client_s_payload_is_held_to_a_client_s_string_length() {
        assert_eq!(super::longest_compressed(false), 512 << 20);
        assert_eq!(super::longest_compressed(true), usize::MAX);
    }
}

#[cfg(test)]
mod sort_gate_tests {
    use super::sort_reads_hash_fields;

    fn reads(args: &[&str]) -> bool {
        let cmd: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        sort_reads_hash_fields(&cmd)
    }

    /// Only a `BY` or `GET` pattern that names a hash field of another key
    /// takes the command gate alone; nothing that merely looks like one.
    #[test]
    fn only_a_pattern_naming_a_hash_field_counts() {
        assert!(reads(&["SORT", "ids", "BY", "obj:*->w"]));
        assert!(reads(&[
            "SORT", "ids", "GET", "#", "GET", "obj:*->w", "STORE", "dst"
        ]));
        assert!(reads(&["sort", "ids", "by", "w_*", "get", "o_*->n"]));
        assert!(!reads(&["SORT", "ids"]));
        assert!(!reads(&["SORT", "ids", "BY", "nosort", "STORE", "dst"]));
        assert!(!reads(&[
            "SORT", "ids", "BY", "weight_*", "GET", "#", "GET", "name_*"
        ]));
        // No `*`: names no key. `->` with nothing after: no field.
        assert!(!reads(&["SORT", "ids", "BY", "obj->w"]));
        assert!(!reads(&["SORT", "ids", "GET", "obj:*->"]));
        // A destination or a LIMIT argument is no pattern.
        assert!(!reads(&["SORT", "ids", "STORE", "x:*->y"]));
        assert!(!reads(&["SORT", "ids", "LIMIT", "0", "x:*->y"]));
        assert!(!reads(&["SORT", "ids", "BY"]));
    }

    /// The first pattern of `args` that can name a key outside the tag `q`.
    fn outside(args: &[&str]) -> Option<String> {
        let cmd: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        super::sort_pattern_outside(&cmd, |key| crate::tag_locks::tag_of(key) == Some(&b"q"[..]))
            .map(|pat| String::from_utf8_lossy(pat).into_owned())
    }

    /// A pattern is kept to a tag only when what comes before its `*`
    /// holds the whole tag; string keys count as hashes do; `#`, no `*`, a
    /// destination and a `LIMIT` name nothing.
    #[test]
    fn only_a_pattern_whose_prefix_holds_the_tag_keeps_to_it() {
        let out = |args: &[&str]| outside(args).unwrap_or_default();
        assert_eq!(out(&["SORT", "{q}:ids", "BY", "obj:*->w"]), "obj:*->w");
        assert_eq!(
            out(&["SORT_RO", "{q}:ids", "GET", "#", "GET", "o:*->n"]),
            "o:*->n"
        );
        assert_eq!(out(&["sort", "{q}:ids", "bY", "w_*"]), "w_*");
        assert_eq!(out(&["sort", "{q}:ids", "gEt", "{r}:*"]), "{r}:*");
        // The element would close the tag, or there is none before the `*`.
        assert_eq!(out(&["SORT", "{q}:ids", "BY", "{q*}->w"]), "{q*}->w");
        assert_eq!(out(&["SORT", "{q}:ids", "BY", "*{q}->w"]), "*{q}->w");
        assert_eq!(out(&["SORT", "{q}:ids", "BY", "{}*{q}"]), "{}*{q}");
        // The first `*` is the element's, whatever follows.
        assert_eq!(out(&["SORT", "{q}:ids", "BY", "a*{q}*"]), "a*{q}*");
        assert_eq!(outside(&["SORT", "{q}:ids", "BY", "{q}:obj:*->w"]), None);
        assert_eq!(outside(&["SORT", "{q}:ids", "GET", "x{q}y*"]), None);
        assert_eq!(
            outside(&["SORT", "{q}:ids", "BY", "{q}*", "GET", "#"]),
            None
        );
        assert_eq!(outside(&["SORT", "{q}:ids"]), None);
        assert_eq!(outside(&["SORT", "{q}:ids", "BY", "nosort"]), None);
        assert_eq!(outside(&["SORT", "{q}:ids", "BY", "obj->w"]), None);
        assert_eq!(outside(&["SORT", "{q}:ids", "STORE", "x:*->y"]), None);
        assert_eq!(outside(&["SORT", "{q}:ids", "LIMIT", "0", "x:*->y"]), None);
        assert_eq!(outside(&["SORT", "{q}:ids", "GET"]), None);
        // Each pattern is asked, not only the first.
        assert_eq!(
            out(&[
                "SORT", "{q}:ids", "BY", "{q}:*", "LIMIT", "0", "1", "GET", "{q}:*", "GET", "o*"
            ]),
            "o*"
        );
    }
}

#[cfg(test)]
mod keys_walk_tests {
    use super::{BEFORE_LOOK, KEYS_PART, KeysFound, keys_of_shard};
    use crate::commands::glob_redis::Glob;
    use std::collections::HashMap;
    use std::sync::Arc;

    fn shard_of(keys: impl Iterator<Item = String>) -> crate::store::Shard {
        let shard: crate::store::Shard = Arc::new(crate::store::ShardLock::default());
        {
            let mut map = shard.write();
            for key in keys {
                let _ = map.set_str(key, "v");
            }
        }
        shard
    }

    /// The keys a reply lists, each with how many times.
    fn listed(found: &KeysFound) -> HashMap<String, usize> {
        let mut out = HashMap::new();
        let mut at = 0;
        let reply = &found.reply;
        while at < reply.len() {
            let end = at + reply[at..].iter().position(|&b| b == b'\r').unwrap();
            let len: usize = std::str::from_utf8(&reply[at + 1..end])
                .unwrap()
                .parse()
                .unwrap();
            let key = String::from_utf8(reply[end + 2..end + 2 + len].to_vec()).unwrap();
            *out.entry(key).or_insert(0) += 1;
            at = end + 2 + len + 2;
        }
        assert_eq!(out.values().sum::<usize>(), found.returned);
        out
    }

    fn walk(shard: &crate::store::Shard, pattern: &str, between: &mut dyn FnMut()) -> KeysFound {
        let mut found = KeysFound::default();
        keys_of_shard(
            shard,
            &Glob::new(pattern.as_bytes()),
            &mut found,
            true,
            between,
        );
        found
    }

    /// In parts, with nothing written between them: what one hold finds.
    #[test]
    fn the_walk_in_parts_finds_what_one_hold_finds() {
        let shard = shard_of((0..20_000).map(|i| format!("k:{i}:{}", i % 7)));
        assert!(shard.read().buckets() > 2 * KEYS_PART);
        let mut parts = 0;
        let found = walk(&shard, "*:3", &mut || parts += 1);
        assert!(parts >= 2);
        let mut one = KeysFound::default();
        keys_of_shard(&shard, &Glob::new(b"*:3"), &mut one, false, &mut || {});
        assert_eq!(found.reply, one.reply, "the same keys in the same order");
        let keys = listed(&found);
        let want = (0..20_000).filter(|i| i % 7 == 3).count();
        assert_eq!(keys.len(), want);
        let map = shard.read();
        let mut all = Vec::new();
        map.visit_buckets(0, usize::MAX, &mut |e| all.push(e.key().to_vec()));
        let mut entries: Vec<Vec<u8>> = map.entries().map(|e| e.key().to_vec()).collect();
        assert_eq!(all, entries, "the buckets in the order of the table's walk");
        entries.sort();
        assert_eq!(entries.len(), 20_000);
    }

    /// Keys written and deleted between the parts, with room in the table,
    /// and every key that was deleted written again at once: each key
    /// there all along is listed once, and no key twice.
    #[test]
    fn keys_there_all_along_are_listed_once_under_writes() {
        let shard = shard_of(
            (0..8_000)
                .map(|i| format!("stay{i}"))
                .chain((0..400).map(|i| format!("back{i}"))),
        );
        let (buckets, room) = {
            let map = shard.read();
            (map.buckets(), map.capacity() - map.len())
        };
        let parts = buckets.div_ceil(KEYS_PART);
        let per_part = (room / parts).min(50);
        assert!(parts >= 2 && per_part > 0);
        let mut call = 0;
        let found = walk(&shard, "*", &mut || {
            let mut map = shard.write();
            for i in 0..per_part {
                let _ = map.set_str(format!("new{call}-{i}"), "x");
            }
            // Out and in again: it may come back in a bucket not yet
            // gone through.
            for i in 0..400 {
                drop(map.remove(&format!("back{i}")));
                let _ = map.set_str(format!("back{i}"), "again");
            }
            call += 1;
        });
        assert_eq!(
            shard.read().buckets(),
            buckets,
            "no resize: the case under test"
        );
        let keys = listed(&found);
        assert!(keys.values().all(|&n| n == 1), "a key listed twice");
        assert!((0..8_000).all(|i| keys.contains_key(&format!("stay{i}"))));
    }

    /// The table grown between two parts: the shard is gone through again,
    /// and what it lists is the shard as it is.
    #[test]
    fn a_shard_resized_between_parts_is_gone_through_again() {
        let shard = shard_of((0..8_000).map(|i| format!("stay{i}")));
        let before = shard.read().buckets();
        let mut calls = 0;
        let found = walk(&shard, "*", &mut || {
            calls += 1;
            if calls == 1 {
                let mut map = shard.write();
                for i in 0..40_000 {
                    let _ = map.set_str(format!("new{i}"), "x");
                }
            }
        });
        assert!(shard.read().buckets() > before);
        let keys = listed(&found);
        assert!(keys.values().all(|&n| n == 1));
        assert_eq!(keys.len(), 48_000);
    }

    /// Heavy churn between every two parts, which can resize or rehash the
    /// table each time: the walk ends (in one hold after two tries), and
    /// lists each key at most once and every key there all along.
    #[test]
    fn the_walk_ends_under_churn() {
        let shard = shard_of((0..8_000).map(|i| format!("stay{i}")));
        let mut call = 0;
        let found = walk(&shard, "stay*", &mut || {
            let mut map = shard.write();
            for i in 0..6_000 {
                let _ = map.set_str(format!("churn{call}-{i}"), "x");
            }
            for i in 0..6_000 {
                drop(map.remove(&format!("churn{call}-{i}")));
            }
            call += 1;
        });
        let keys = listed(&found);
        assert_eq!(keys.len(), 8_000);
        assert!(keys.values().all(|&n| n == 1));
    }

    /// A writer that comes while the walk holds the shard gets it between
    /// two parts. The walk is held between the first two parts, with the
    /// shard, until the writer waits for it: then it lets go, and the writer
    /// writes before the walk ends.
    #[test]
    fn a_waiting_writer_gets_the_shard_between_parts() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        let shard = shard_of((0..200_000).map(|i| format!("k{i}")));
        let walking = Arc::new(AtomicBool::new(false));
        let wrote = Arc::new(AtomicBool::new(false));
        let (held, flag) = (Arc::clone(&shard), Arc::clone(&walking));
        let mut first = true;
        BEFORE_LOOK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                if !std::mem::take(&mut first) {
                    return;
                }
                flag.store(true, SeqCst);
                // A reader is refused once a writer waits.
                let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while held.try_read().is_some() {
                    assert!(std::time::Instant::now() < until, "the writer never waited");
                    std::thread::yield_now();
                }
            }));
        });
        let mut let_go = 0;
        let mut found = KeysFound::default();
        std::thread::scope(|s| {
            let writer = s.spawn(|| {
                while !walking.load(SeqCst) {
                    std::hint::spin_loop();
                }
                let _ = shard.write().set_str("late", "x");
                wrote.store(true, SeqCst);
            });
            keys_of_shard(&shard, &Glob::new(b"k*"), &mut found, false, &mut || {
                let_go += 1;
                // With no lock held: the writer, which was waiting, has the
                // shard and writes before the walk goes on.
                let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while !wrote.load(SeqCst) {
                    assert!(
                        std::time::Instant::now() < until,
                        "the writer was not served"
                    );
                    std::thread::yield_now();
                }
            });
            writer.join().unwrap();
        });
        BEFORE_LOOK.with(|hook| *hook.borrow_mut() = None);
        assert!(let_go > 0);
        assert!(shard.read().contains_key("late"));
        let keys = listed(&found);
        assert!(keys.values().all(|&n| n == 1));
        assert!((0..200_000).all(|i| keys.contains_key(&format!("k{i}"))));
    }
}
