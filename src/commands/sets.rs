use crate::commands::ctx::Ctx;
use crate::commands::helpers::{applying_stream, integer_arg, lazy_expire_on_read};
use crate::commands::random_picks;
use crate::commands::set_card::{
    Merge, Set, again, collect_set, diff_each, due_first, inter_each, merged_deadlines, sets_at,
    sets_at_for, union_of,
};
use crate::keyspace_events::{KS_SET, notify};
use crate::member_set::{MemberSet, after_write, after_write_ex};
use crate::resp::write::*;
use crate::store;
use crate::store::ValueRef;
use crate::types::{Expiries, KiviDBValue, SetInner, field_now};
use crate::{read_lock, write_lock};
use parking_lot::{RwLock, RwLockReadGuard};
use std::sync::Arc;

/// A set's members as a reader is shown them: a plain set's, or those of a
/// set with member TTLs, less the members due that this node does not show
/// (`SetInner::shown`): those are copied out of it only then.
enum Members<'a> {
    Plain(RwLockReadGuard<'a, MemberSet>),
    Ex(RwLockReadGuard<'a, SetInner>),
    Live(MemberSet),
}

impl<'a> Members<'a> {
    /// The members of `value`, read-locked; `None` for a value that is not
    /// a set.
    fn of(value: ValueRef<'a>) -> Option<Self> {
        Some(match value {
            ValueRef::Set(s) => Members::Plain(s.read()),
            ValueRef::SetEx(s) => {
                let inner = s.read();
                let now = field_now();
                if inner.has_due(now) && !crate::field_expiry::due_fields_kept() {
                    Members::Live(inner.live_members(now))
                } else {
                    Members::Ex(inner)
                }
            }
            _ => return None,
        })
    }

    /// The members of `value` as the set holds them, read-locked, those
    /// this node does not show included (`hides` tells them); `None` for a
    /// value that is not a set.
    fn whole(value: ValueRef<'a>) -> Option<Self> {
        Some(match value {
            ValueRef::Set(s) => Members::Plain(s.read()),
            ValueRef::SetEx(s) => Members::Ex(s.read()),
            _ => return None,
        })
    }

    /// Whether `member` is one a reader is not shown at `now`.
    #[inline]
    fn hides(&self, member: &[u8], now: crate::types::FieldDeadline) -> bool {
        match self {
            Members::Ex(set) => set.hides(member, now),
            Members::Plain(_) | Members::Live(_) => false,
        }
    }

    /// How many members a reader is not shown at `now`.
    fn hidden(&self, now: crate::types::FieldDeadline) -> usize {
        match self {
            Members::Ex(set) => set.members.len() - set.shown_len(now),
            Members::Plain(_) | Members::Live(_) => 0,
        }
    }

    /// A member picked at random among those shown, `hidden` of the set's
    /// being not shown: drawn from the whole set until one is shown, and
    /// picked in one pass over the set when draws keep landing on hidden
    /// ones.
    fn random_shown(
        &self,
        hidden: usize,
        now: crate::types::FieldDeadline,
        rng: &mut impl rand::Rng,
    ) -> Option<crate::member_set::Member<'_>> {
        if hidden == 0 {
            return self.random(rng);
        }
        if hidden >= self.len() {
            return None;
        }
        for _ in 0..64 {
            let member = self.random(rng)?;
            if !self.hides(&member, now) {
                return Some(member);
            }
        }
        use rand::seq::IteratorRandom;
        self.iter().filter(|m| !self.hides(m, now)).choose(rng)
    }
}

impl std::ops::Deref for Members<'_> {
    type Target = MemberSet;

    #[inline]
    fn deref(&self) -> &MemberSet {
        match self {
            Members::Plain(set) => set,
            Members::Ex(set) => &set.members,
            Members::Live(set) => set,
        }
    }
}

/// Whether `member` is in `set` as a reader is shown it.
#[inline]
fn shows(set: &SetInner, member: &[u8], now: crate::types::FieldDeadline) -> bool {
    !set.hides(member, now) && set.members.contains(member)
}

/// Effective protocol for the reply being built (honours `redis.setresp`).
///
/// RESP3 gives set-valued replies a dedicated type (`~`), which clients use to
/// hand back a native unordered set instead of a list. SMEMBERS / SINTER /
/// SUNION / SDIFF and `SPOP key <count>` all use it; SRANDMEMBER and SSCAN do
/// not — see their call sites for why.
#[inline]
fn reply_resp(ctx: &Ctx) -> u8 {
    crate::commands::handler::effective_resp_for_reply(ctx)
}

// ── set algebra ───────────────────────────────────────────────────────────────
// The sets are read where they are stored, under their read locks, and
// nothing is copied out first. SINTER and SDIFF lock their sets together, in
// one global order (see `set_card::distinct`); SUNION one at a time. A missing or expired key is an empty set; a key of another
// type is a WRONGTYPE error wherever it is.
//
// SINTER walks the smallest set and looks its members up in the others, so
// it costs the smallest set's size however big the others are (#759): it used
// to copy every set out of the store first, 20M members to intersect with
// 4,096. SDIFF walks only the first set.

// The replies are written as the members are found, straight from the sets:
// no member is copied into a shared block or a reply of its own first.

/// A member as a bulk string, at the end of the reply being built.
#[inline]
fn push_bulk(buf: &mut Vec<u8>, member: &[u8]) {
    push_header(buf, b'$', member.len());
    buf.extend_from_slice(member);
    buf.extend_from_slice(b"\r\n");
}

/// The reply of `count` members whose bulk strings are `body`: RESP3's set
/// type (`~`), or RESP2's array.
fn set_reply(resp: u8, count: usize, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 16);
    push_header(&mut out, if resp >= 3 { b'~' } else { b'*' }, count);
    out.extend_from_slice(body);
    out
}

/// What a store command writes: the members, and their deadlines if any has
/// one ([`merged_deadlines`]).
type Stored = (MemberSet, Option<Expiries>);

/// The members in the first set that are absent from all subsequent sets.
fn set_diff(ctx: &Ctx, key_args: &[&[u8]]) -> Result<Stored, Vec<u8>> {
    // A write reads the sets as they are (`set_card::sets_at_for`).
    let sets = sets_at_for(ctx, key_args, false)?;
    let len = |set: &Option<crate::commands::set_card::Set>| {
        set.as_ref().map_or(0, |set| set.read().len())
    };
    let bound = sets.first().map_or(0, len);
    // The first set's members less as many as the others hold, at least:
    // all of the first set's but a few when the others are small.
    let at_least = sets[1..]
        .iter()
        .fold(bound, |left, set| left.saturating_sub(len(set)));
    let result = collect_set(bound, at_least, |each| {
        diff_each(&sets, 0, each);
    });
    let deadlines = merged_deadlines(&sets, &result, Merge::First);
    Ok((result, deadlines))
}

/// The members present in every set.
fn set_inter(ctx: &Ctx, key_args: &[&[u8]]) -> Result<Stored, Vec<u8>> {
    let sets = sets_at_for(ctx, key_args, false)?;
    let bound = sets
        .iter()
        .map(|set| set.as_ref().map_or(0, |set| set.read().len()))
        .min()
        .unwrap_or(0);
    let result = collect_set(bound, 0, |each| {
        inter_each(&sets, 0, each);
    });
    let deadlines = merged_deadlines(&sets, &result, Merge::Earliest);
    Ok((result, deadlines))
}

/// All the distinct members of every set: for `SUNION`, as a reader is
/// shown them, with no deadlines; for `SUNIONSTORE` (`store`), as they are,
/// with theirs.
fn set_union(ctx: &Ctx, key_args: &[&[u8]], store: bool) -> Result<Stored, Vec<u8>> {
    let sets = sets_at_for(ctx, key_args, !store)?;
    let result = union_of(&sets);
    let deadlines = if store {
        merged_deadlines(&sets, &result, Merge::Latest)
    } else {
        None
    };
    Ok((result, deadlines))
}

// ── store_set ─────────────────────────────────────────────────────────────────
// Writes a set made of others into the store as a KiviDBValue::Set.
// Overwrites whatever was at dst_key — this is the correct behaviour for
// SDIFFSTORE / SINTERSTORE / SUNIONSTORE which always replace the destination:
// the value, and with it any TTL the old one had. (An empty result leaves no
// key at all; the dispatcher removes it — see `settle_written_keys`.)
//
// With no `maxmemory`, the value replaced is freed as `UNLINK` frees one, as
// Redis does with `lazyfree-lazy-server-del yes`: a big one in the
// background (a 20M-member set takes half a second to free). With a limit,
// it is freed here, before the reply: until the background frees it, it is
// counted in `used_memory`, and eviction counts only the values it evicts
// itself as on their way back, so other clients' writes would meet the old
// value and the new one together.
//
// A result whose members have deadlines is stored as a set with member TTLs,
// and its key watched for them (`field_expiry`).
fn store_set(ctx: &mut Ctx, dst_key: &[u8], (set, deadlines): Stored) {
    let db = *ctx.selected_db;
    let db_ref = &ctx.store[db];
    let shard = store::get_shard(db_ref, dst_key);
    let timed = deadlines.is_some();
    let value = match deadlines {
        None => KiviDBValue::Set(crate::member_set::shared(set)),
        Some(expiries) => KiviDBValue::SetEx(crate::member_set::shared_ex(SetInner {
            members: set,
            expiries,
        })),
    };
    let replaced = write_lock!(shard).insert_expiring(dst_key, value, None);
    if let Some(replaced) = replaced {
        let value = replaced.into_value_to_free();
        if crate::RUNTIME_MAXMEMORY.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            crate::lazyfree::release(value);
        }
    }
    if timed {
        crate::field_expiry::track_key(ctx.store, db, dst_key);
    }
}

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;

    match name {
        "SADD" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sadd' command",
                ));
            }

            // The key and the members as they stand in the command. The key
            // was copied to a string of its own, and every member to a shared
            // copy in a vector, whether or not the set had it already.
            let key: &[u8] = cmd[1];

            // The set is written with its shard held: for reading when it is
            // there, which keeps a command that empties it from taking it out
            // of the keyspace meanwhile; for writing when it is made, and
            // then made with its members, never empty. Found, then let go of
            // and written, the members went into a set a `SREM` had just
            // removed (#271).
            let insert = |set: &mut crate::member_set::MemberSet| {
                cmd[2..]
                    .iter()
                    .filter(|member| set.insert_bytes(member))
                    .count() as i64
            };
            let shard = store::get_shard(&ctx.store[*ctx.selected_db], key);
            // A resize the adds leave in progress is the background's to
            // finish (`member_set::after_write`).
            let insert_into = |s: &Arc<RwLock<MemberSet>>| {
                let mut inner = s.write();
                let added = insert(&mut inner);
                after_write(s, &mut inner);
                added
            };
            // A member there already keeps its deadline, as in Redis 8.12.
            let insert_into_ex = |s: &Arc<RwLock<SetInner>>| {
                let mut inner = s.write();
                let added = insert(&mut inner.members);
                after_write_ex(s, &mut inner);
                added
            };
            let mut settle = false;
            let found = match read_lock!(shard).get(key) {
                Some(ValueRef::Set(s)) => Some(insert_into(s)),
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    settle = true;
                    None
                }
                Some(ValueRef::SetEx(s)) => Some(insert_into_ex(s)),
                Some(_) => {
                    return Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ));
                }
                None => None,
            };
            if settle {
                // The members due go first, as in Redis 8.12.
                let key = key.to_vec();
                return again(ctx, name, &[key]);
            }
            let added = match found {
                Some(added) => added,
                None => {
                    let mut map = write_lock!(shard);
                    // Looked for again: it may have been made since.
                    match map.get(key) {
                        Some(ValueRef::Set(s)) => insert_into(s),
                        Some(ValueRef::SetEx(s)) => insert_into_ex(s),
                        Some(_) => {
                            return Some(resp_error(
                                "WRONGTYPE Operation against a key holding the wrong kind of value",
                            ));
                        }
                        None => {
                            let mut set = crate::member_set::MemberSet::new();
                            let added = insert(&mut set);
                            map.insert(key, KiviDBValue::Set(crate::member_set::shared(set)));
                            added
                        }
                    }
                }
            };
            if added > 0 {
                notify(ctx.pubsub, *ctx.selected_db, KS_SET, "sadd", key);
            }
            Some(resp_integer(added))
        }

        "SCARD" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'scard' command",
                ));
            }
            let key: &[u8] = cmd[1];

            if lazy_expire_on_read(ctx.store, *ctx.selected_db, key) {
                crate::stats::record_miss();
                return Some(resp_integer(0));
            }

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => {
                    crate::stats::record_miss();
                    Some(resp_integer(0))
                }
                Some(ValueRef::Set(s)) => {
                    crate::stats::record_hit();
                    Some(resp_integer(s.read().len() as i64))
                }
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    let key = key.to_vec();
                    drop(map);
                    again(ctx, name, &[key])
                }
                Some(ValueRef::SetEx(s)) => {
                    crate::stats::record_hit();
                    Some(resp_integer(s.read().shown_len(field_now()) as i64))
                }
                Some(_) => {
                    crate::stats::record_hit();
                    Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ))
                }
            }
        }

        "SISMEMBER" => {
            if cmd.len() != 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sismember' command",
                ));
            }
            let key: &[u8] = cmd[1];
            let member = &cmd[2];

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => {
                    crate::stats::record_miss();
                    Some(resp_integer(0))
                }
                Some(ValueRef::Set(s)) => {
                    let inner = s.read();
                    let found = inner.contains(member);
                    crate::stats::record_hit();
                    Some(resp_integer(found as i64))
                }
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    let key = key.to_vec();
                    drop(map);
                    again(ctx, name, &[key])
                }
                Some(ValueRef::SetEx(s)) => {
                    let found = shows(&s.read(), member, field_now());
                    crate::stats::record_hit();
                    Some(resp_integer(found as i64))
                }
                Some(_) => {
                    crate::stats::record_hit();
                    Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ))
                }
            }
        }

        "SMISMEMBER" => {
            // SMISMEMBER key member [member ...]  — returns array of 1/0
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'smismember' command",
                ));
            }
            let key: &[u8] = cmd[1];

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => {
                    crate::stats::record_miss();
                    // key missing: all zeroes
                    let zeros = vec![resp_integer(0); cmd.len() - 2];
                    Some(resp_array(zeros))
                }
                Some(ValueRef::Set(s)) => {
                    let inner = s.read();
                    let results: Vec<Vec<u8>> = cmd[2..]
                        .iter()
                        .map(|m| resp_integer(inner.contains(m) as i64))
                        .collect();
                    crate::stats::record_hit();
                    Some(resp_array(results))
                }
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    let key = key.to_vec();
                    drop(map);
                    again(ctx, name, &[key])
                }
                Some(ValueRef::SetEx(s)) => {
                    let inner = s.read();
                    let now = field_now();
                    let results: Vec<Vec<u8>> = cmd[2..]
                        .iter()
                        .map(|m| resp_integer(shows(&inner, m, now) as i64))
                        .collect();
                    crate::stats::record_hit();
                    Some(resp_array(results))
                }
                Some(_) => {
                    crate::stats::record_hit();
                    Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ))
                }
            }
        }
        "SMEMBERS" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'smembers' command",
                ));
            }
            let key: &[u8] = cmd[1];

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => {
                    crate::stats::record_miss();
                    // Missing key is an empty *set* under RESP3
                    // (`shared.emptyset[c->resp]`), not an empty array.
                    Some(resp_set_for(reply_resp(ctx), vec![]))
                }
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    let key = key.to_vec();
                    drop(map);
                    again(ctx, name, &[key])
                }
                Some(value @ (ValueRef::Set(_) | ValueRef::SetEx(_))) => {
                    let inner = Members::of(value).expect("a set");
                    // Millions of members, on an io_uring worker: run again
                    // on a thread of its own, while this one serves its
                    // other connections (#762). Not in cluster mode
                    // (`deferred`).
                    if inner.len() >= crate::commands::helpers::LONG_WORK
                        && !ctx.cluster.enabled
                        && crate::deferred::run_elsewhere(&mut ctx.blocking, cmd, inner.len())
                    {
                        return Some(crate::pause::HELD_IN_GATE.to_vec());
                    }
                    // RESP3 has a real set type (`~`); RESP2 only has arrays.
                    // Identical payload, one byte of header difference — this
                    // keeps the single-pass build instead of collecting into a
                    // Vec just to re-encode it.
                    let kind = if reply_resp(ctx) >= 3 { b'~' } else { b'*' };
                    // On Tokio, as long work.
                    let buf = crate::commands::helpers::long_work(inner.len(), || {
                        let mut buf = Vec::with_capacity(16 + inner.len() * 24);
                        push_header(&mut buf, kind, inner.len());
                        inner.for_each(|v| push_bulk(&mut buf, v));
                        buf
                    });
                    crate::stats::record_hit();
                    Some(buf)
                }
                Some(_) => {
                    crate::stats::record_hit();
                    Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ))
                }
            }
        }
        "SREM" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'srem' command",
                ));
            }
            let key: &[u8] = cmd[1];

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => Some(resp_integer(0)),
                Some(ValueRef::Set(s)) => {
                    let mut inner = s.write();
                    let mut removed = 0i64;
                    for m in cmd.iter().skip(2) {
                        // remove() on crate::member_set::MemberSet accepts &[u8] via Borrow
                        if inner.remove(m) {
                            removed += 1;
                        }
                    }
                    after_write(s, &mut inner);
                    drop(inner);
                    if removed > 0 {
                        notify(ctx.pubsub, *ctx.selected_db, KS_SET, "srem", key);
                    }
                    Some(resp_integer(removed))
                }
                // A member past its deadline that is still there is removed
                // and counted, as in Redis 8.12, with its deadline.
                Some(ValueRef::SetEx(s)) => {
                    let mut inner = s.write();
                    let mut removed = 0i64;
                    for m in cmd.iter().skip(2) {
                        if inner.remove(m) {
                            removed += 1;
                        }
                    }
                    after_write_ex(s, &mut inner);
                    drop(inner);
                    if removed > 0 {
                        notify(ctx.pubsub, *ctx.selected_db, KS_SET, "srem", key);
                    }
                    Some(resp_integer(removed))
                }
                Some(_) => Some(resp_error(
                    "WRONGTYPE Operation against a key holding the wrong kind of value",
                )),
            }
        }
        "SPOP" => {
            if cmd.len() < 2 || cmd.len() > 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'spop' command",
                ));
            }
            let key: &[u8] = cmd[1];
            let count: Option<usize> = match cmd.get(2) {
                None => None,
                Some(raw) => match integer_arg(raw, applying_stream(ctx)) {
                    Some(n) if n >= 0 => Some(n as usize),
                    _ => {
                        return Some(resp_error("ERR value is out of range, must be positive"));
                    }
                },
            };

            let resp = reply_resp(ctx);
            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => match count {
                    None => Some(resp_null_bulk()),
                    // With a count, a missing key is an empty set under RESP3.
                    Some(_) => Some(resp_set_for(resp, vec![])),
                },
                Some(ValueRef::Set(s)) => {
                    let mut inner = s.write();
                    // Which members go is random, as the command's name
                    // says, and each is found without looking at the rest:
                    // see `MemberSet`.
                    let mut rng = rand::thread_rng();
                    let wanted = count.unwrap_or(1).min(inner.len());
                    // Each written into its reply as it goes: a member of a
                    // block or an array is never copied out on its own.
                    let mut popped: Vec<Vec<u8>> = Vec::with_capacity(wanted);
                    while popped.len() < wanted {
                        if !inner
                            .pop_random_with(&mut rng, |member| popped.push(resp_bulk(&member)))
                        {
                            break;
                        }
                    }
                    after_write(s, &mut inner);
                    drop(inner);
                    if !popped.is_empty() {
                        notify(ctx.pubsub, *ctx.selected_db, KS_SET, "spop", key);
                    }
                    match count {
                        None => Some(popped.pop().unwrap_or_else(resp_null_bulk)),
                        // SPOP with a count replies with the RESP3 set type
                        // (`addReplySetLen` in spopWithCountCommand). Note
                        // SRANDMEMBER below deliberately stays an array: a
                        // negative count there may repeat members, which a
                        // set cannot represent.
                        Some(_) => Some(resp_set_for(resp, popped)),
                    }
                }
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    let key = key.to_vec();
                    drop(map);
                    again(ctx, name, &[key])
                }
                Some(ValueRef::SetEx(s)) => {
                    let mut inner = s.write();
                    let mut rng = rand::thread_rng();
                    let wanted = count.unwrap_or(1).min(inner.len());
                    let mut popped: Vec<Vec<u8>> = Vec::with_capacity(wanted);
                    // Their deadlines go with them.
                    let mut taken: Vec<Vec<u8>> = Vec::with_capacity(wanted);
                    while popped.len() < wanted {
                        if !inner.members.pop_random_with(&mut rng, |member| {
                            let member = member.to_vec();
                            popped.push(resp_bulk(&member));
                            taken.push(member);
                        }) {
                            break;
                        }
                    }
                    for member in &taken {
                        inner.expiries.remove(&member[..]);
                    }
                    after_write_ex(s, &mut inner);
                    drop(inner);
                    if !popped.is_empty() {
                        notify(ctx.pubsub, *ctx.selected_db, KS_SET, "spop", key);
                    }
                    match count {
                        None => Some(popped.pop().unwrap_or_else(resp_null_bulk)),
                        Some(_) => Some(resp_set_for(resp, popped)),
                    }
                }
                Some(_) => Some(resp_error(
                    "WRONGTYPE Operation against a key holding the wrong kind of value",
                )),
            }
        }

        "SRANDMEMBER" => {
            if cmd.len() < 2 || cmd.len() > 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'srandmember' command",
                ));
            }
            let key: &[u8] = cmd[1];
            let count: Option<i64> = match cmd.get(2) {
                None => None,
                Some(raw) => match crate::commands::login::strict_integer(raw) {
                    // The magnitude has to be a count.
                    Some(i64::MIN) => return Some(resp_error("ERR value is out of range")),
                    Some(n) => Some(n),
                    None => return Some(resp_error("ERR value is not an integer or out of range")),
                },
            };

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let ceiling = random_picks::ceiling(ctx);

            // Everything is answered under the lock but more picks than the
            // set has members: those are made from a copy of its members,
            // once the lock is let go (`random_picks`).
            let (copy, picks) = {
                let map = read_lock!(shard);
                match map.get(key) {
                    None => {
                        crate::stats::record_miss();
                        return Some(match count {
                            None => resp_null_bulk(),
                            Some(_) => resp_array(vec![]),
                        });
                    }
                    Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                        let key = key.to_vec();
                        drop(map);
                        return again(ctx, name, &[key]);
                    }
                    Some(value @ (ValueRef::Set(_) | ValueRef::SetEx(_))) => {
                        // Read-only, no removal. Picks are made from the set
                        // as it is held; a member due that this node does
                        // not show yet is passed over where it comes up.
                        let inner = Members::whole(value).expect("a set");
                        let now = field_now();
                        let hidden = inner.hidden(now);
                        let mut rng = rand::thread_rng();
                        crate::stats::record_hit();
                        match count {
                            None => {
                                return Some(match inner.random_shown(hidden, now, &mut rng) {
                                    Some(member) => resp_bulk(&member),
                                    None => resp_null_bulk(),
                                });
                            }
                            // A count: that many distinct members, or all of them.
                            Some(n) if n >= 0 => {
                                let n = n as usize;
                                let mut picked =
                                    inner.random_distinct(n.saturating_add(hidden), &mut rng);
                                if hidden > 0 {
                                    picked.retain(|m| !inner.hides(m, now));
                                    if picked.len() > n {
                                        use rand::seq::SliceRandom;
                                        picked.shuffle(&mut rng);
                                        picked.truncate(n);
                                    }
                                }
                                return Some(resp_array(
                                    picked.iter().map(|member| resp_bulk(member)).collect(),
                                ));
                            }
                            // A negative count: that many picks, each from the
                            // whole set, so a member may come up more than once.
                            Some(n) => {
                                let picks = n.unsigned_abs();
                                let len = inner.len() - hidden;
                                if len == 0 {
                                    return Some(resp_array(vec![]));
                                }
                                // With more members hidden than shown, a pick
                                // from the set mostly lands on a hidden one:
                                // the picks are made from a copy of the shown.
                                if !random_picks::from_copy(picks, len) && hidden <= len {
                                    return Some(random_picks::build(
                                        random_picks::start(picks),
                                        picks,
                                        ceiling,
                                        |out| {
                                            let member = inner
                                                .random_shown(hidden, now, &mut rng)
                                                .expect("not empty");
                                            random_picks::push_bulk(out, &member);
                                        },
                                    ));
                                }
                                let mut copy = random_picks::Elements::with_capacity(len);
                                for member in inner.iter() {
                                    if hidden == 0 || !inner.hides(&member, now) {
                                        copy.add(|out| random_picks::push_bulk(out, &member));
                                    }
                                }
                                (copy, picks)
                            }
                        }
                    }
                    Some(_) => {
                        crate::stats::record_hit();
                        return Some(resp_error(
                            "WRONGTYPE Operation against a key holding the wrong kind of value",
                        ));
                    }
                }
            };
            Some(copy.picks(random_picks::start(picks), picks, ceiling))
        }

        "SMOVE" => {
            // SMOVE source destination member
            if cmd.len() != 4 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'smove' command",
                ));
            }
            let src_key: Vec<u8> = cmd[1].to_vec();
            let dst_key: Vec<u8> = cmd[2].to_vec();
            let member: &[u8] = cmd[3];
            let db = *ctx.selected_db;
            let db_ref = &ctx.store[db];
            const WRONGTYPE: &str =
                "WRONGTYPE Operation against a key holding the wrong kind of value";

            // Both keys are looked at before either is changed: a
            // destination of another type is an error that moves nothing.
            let source =
                match read_lock!(store::get_shard(db_ref, &src_key)).get(src_key.as_slice()) {
                    None => None,
                    Some(ValueRef::Set(s)) => Some(Set::Plain(Arc::clone(s))),
                    Some(ValueRef::SetEx(s)) => Some(Set::Ex(Arc::clone(s))),
                    Some(_) => return Some(resp_error(WRONGTYPE)),
                };
            let dst_due =
                match read_lock!(store::get_shard(db_ref, &dst_key)).get(dst_key.as_slice()) {
                    None | Some(ValueRef::Set(_)) => false,
                    Some(ValueRef::SetEx(s)) => due_first(ctx, s),
                    Some(_) => return Some(resp_error(WRONGTYPE)),
                };
            if dst_due || matches!(&source, Some(Set::Ex(s)) if due_first(ctx, s)) {
                // The members due of both go first, as in Redis 8.12: one
                // due in the source is not moved.
                drop(source);
                return again(ctx, name, &[src_key, dst_key]);
            }
            let Some(source) = source else {
                return Some(resp_integer(0));
            };
            if src_key == dst_key {
                // Moving it to where it is: it is there or it is not.
                let there = match &source {
                    Set::Plain(s) => s.read().contains(member),
                    Set::Ex(s) => shows(&s.read(), member, field_now()),
                };
                return Some(resp_integer(there as i64));
            }
            // Taken out of the source with its deadline, which it has in the
            // destination too, as in Redis 8.12: a member that has none there
            // has none in the destination either.
            let deadline = match &source {
                Set::Plain(s) => {
                    let mut inner = s.write();
                    let removed = inner.remove(member);
                    after_write(s, &mut inner);
                    if !removed {
                        return Some(resp_integer(0));
                    }
                    None
                }
                Set::Ex(s) => {
                    let mut inner = s.write();
                    let at = inner.deadline(member);
                    let removed = inner.remove(member);
                    after_write_ex(s, &mut inner);
                    if !removed {
                        return Some(resp_integer(0));
                    }
                    at
                }
            };

            enum Dest {
                Absent,
                Plain(Arc<RwLock<MemberSet>>),
                Ex(Arc<RwLock<SetInner>>),
            }
            let (added, retimed) = {
                let shard = store::get_shard(db_ref, &dst_key);
                let mut map = write_lock!(shard);
                let dest = match map.get(dst_key.as_slice()) {
                    Some(ValueRef::Set(s)) => Dest::Plain(Arc::clone(s)),
                    Some(ValueRef::SetEx(s)) => Dest::Ex(Arc::clone(s)),
                    _ => Dest::Absent,
                };
                let set_deadline = |inner: &mut SetInner| match deadline {
                    Some(at) => inner.expiries.insert(member, at) != Some(at),
                    None => inner.expiries.remove(member).is_some(),
                };
                match dest {
                    Dest::Ex(s) => {
                        let mut inner = s.write();
                        let added = inner.members.insert_bytes(member);
                        let retimed = set_deadline(&mut inner);
                        after_write_ex(&s, &mut inner);
                        (added, retimed)
                    }
                    Dest::Plain(s) if deadline.is_none() => {
                        let mut inner = s.write();
                        let added = inner.insert_bytes(member);
                        after_write(&s, &mut inner);
                        (added, false)
                    }
                    Dest::Plain(s) => {
                        // Its first member with a deadline: the set is made
                        // one with member TTLs, under its shard's lock.
                        let members = super::set_expiry::members_to_move(&s);
                        let mut inner = SetInner::from_members(members);
                        let added = inner.members.insert_bytes(member);
                        let retimed = set_deadline(&mut inner);
                        map.insert(
                            &*dst_key,
                            KiviDBValue::SetEx(crate::member_set::shared_ex(inner)),
                        );
                        (added, retimed)
                    }
                    Dest::Absent => {
                        let mut new_set = crate::member_set::MemberSet::new();
                        new_set.insert_bytes(member);
                        let value = match deadline {
                            None => KiviDBValue::Set(crate::member_set::shared(new_set)),
                            Some(at) => {
                                let mut inner = SetInner::from_members(new_set);
                                inner.expiries.insert(member, at);
                                KiviDBValue::SetEx(crate::member_set::shared_ex(inner))
                            }
                        };
                        map.insert(&*dst_key, value);
                        (true, false)
                    }
                }
            };
            if deadline.is_some() {
                crate::field_expiry::track_key(ctx.store, db, &dst_key);
            }

            notify(ctx.pubsub, db, KS_SET, "srem", &src_key);
            // Emptied by it: gone, and said so, before the destination's
            // event, as in Redis.
            crate::commands::handler::drop_if_empty(ctx, db, &src_key);
            if added {
                notify(ctx.pubsub, db, KS_SET, "sadd", &dst_key);
            }
            if deadline.is_some() {
                notify(ctx.pubsub, db, KS_SET, "sexpire", &dst_key);
            } else if !added && !retimed {
                // It was in the destination already, which is as it was: a
                // transaction watching it has nothing to be aborted for.
                crate::watch::unchanged(db, &dst_key);
            }
            Some(resp_integer(1))
        }
        "SDIFF" => {
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sdiff' command",
                ));
            }
            let resp = reply_resp(ctx);
            let sets = match sets_at(ctx, &cmd[1..]) {
                Ok(sets) => sets,
                Err(e) => return Some(e),
            };
            let mut body = Vec::new();
            let count = diff_each(&sets, 0, |member| push_bulk(&mut body, &member));
            Some(set_reply(resp, count, &body))
        }

        "SDIFFSTORE" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sdiffstore' command",
                ));
            }
            let dst_key: Vec<u8> = cmd[1].to_vec();
            let result = match set_diff(ctx, &cmd[2..]) {
                Ok(result) => result,
                Err(e) => return Some(e),
            };
            let len = result.0.len() as i64;
            // An empty difference into a destination that is not there
            // writes nothing and deletes nothing: Redis fails no watch on
            // it, and so must we, as for an empty `SINTERSTORE` (#674). A
            // destination that is there goes, and fails its watch either
            // way.
            let absent = len == 0
                && ctx.watch_registry.has_watchers()
                && read_lock!(store::get_shard(&ctx.store[*ctx.selected_db], &dst_key))
                    .get(dst_key.as_slice())
                    .is_none();
            store_set(ctx, &dst_key, result);
            if absent {
                crate::watch::unchanged(*ctx.selected_db, &dst_key);
            }
            notify(ctx.pubsub, *ctx.selected_db, KS_SET, "sdiffstore", &dst_key);
            Some(resp_integer(len))
        }

        "SINTER" => {
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sinter' command",
                ));
            }
            let resp = reply_resp(ctx);
            let sets = match sets_at(ctx, &cmd[1..]) {
                Ok(sets) => sets,
                Err(e) => return Some(e),
            };
            let mut body = Vec::new();
            let count = inter_each(&sets, 0, |member| push_bulk(&mut body, &member));
            Some(set_reply(resp, count, &body))
        }

        "SINTERSTORE" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sinterstore' command",
                ));
            }
            let dst_key: Vec<u8> = cmd[1].to_vec();
            let result = match set_inter(ctx, &cmd[2..]) {
                Ok(result) => result,
                Err(e) => return Some(e),
            };
            let len = result.0.len() as i64;
            // An empty intersection into a destination that is not there
            // writes nothing and deletes nothing: Redis fails no watch on
            // it, and so must we (#674). A destination that is there goes,
            // and fails its watch either way.
            let absent = len == 0
                && ctx.watch_registry.has_watchers()
                && read_lock!(store::get_shard(&ctx.store[*ctx.selected_db], &dst_key))
                    .get(dst_key.as_slice())
                    .is_none();
            store_set(ctx, &dst_key, result);
            if absent {
                crate::watch::unchanged(*ctx.selected_db, &dst_key);
            }
            notify(
                ctx.pubsub,
                *ctx.selected_db,
                KS_SET,
                "sinterstore",
                &dst_key,
            );
            Some(resp_integer(len))
        }

        "SINTERCARD" => {
            // SINTERCARD numkeys key [key ...] [LIMIT limit]
            let numkeys = match crate::commands::login::strict_integer(cmd[1]) {
                Some(n) if n > 0 => n as usize,
                _ => return Some(resp_error("ERR numkeys should be greater than 0")),
            };
            let keys_end = 2 + numkeys;
            if cmd.len() < keys_end {
                return Some(resp_error(
                    "ERR Number of keys can't be greater than number of args",
                ));
            }
            // 0: no limit.
            let limit: usize = match &cmd[keys_end..] {
                [] => 0,
                [word, n] if word.eq_ignore_ascii_case(b"LIMIT") => {
                    match crate::commands::login::strict_integer(n) {
                        Some(n) if n >= 0 => n as usize,
                        _ => return Some(resp_error("ERR LIMIT can't be negative")),
                    }
                }
                _ => return Some(resp_error("ERR syntax error")),
            };

            // Counted without building the intersection, and stopped at
            // `limit`.
            let sets = match sets_at(ctx, &cmd[2..keys_end]) {
                Ok(sets) => sets,
                Err(e) => return Some(e),
            };
            let count = inter_each(&sets, limit, |_| {});
            Some(resp_integer(count as i64))
        }

        "SUNION" => {
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sunion' command",
                ));
            }
            let resp = reply_resp(ctx);
            let (union, _) = match set_union(ctx, &cmd[1..], false) {
                Ok(union) => union,
                Err(e) => return Some(e),
            };
            let mut body = Vec::new();
            union.for_each(|member| push_bulk(&mut body, member));
            Some(set_reply(resp, union.len(), &body))
        }

        "SUNIONSTORE" => {
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sunionstore' command",
                ));
            }
            let dst_key: Vec<u8> = cmd[1].to_vec();
            let result = match set_union(ctx, &cmd[2..], true) {
                Ok(result) => result,
                Err(e) => return Some(e),
            };
            let len = result.0.len() as i64;
            // An empty union into a destination that is not there writes
            // nothing and deletes nothing: Redis fails no watch on it, and
            // so must we, as for an empty `SINTERSTORE` (#674). A
            // destination that is there goes, and fails its watch either
            // way.
            let absent = len == 0
                && ctx.watch_registry.has_watchers()
                && read_lock!(store::get_shard(&ctx.store[*ctx.selected_db], &dst_key))
                    .get(dst_key.as_slice())
                    .is_none();
            store_set(ctx, &dst_key, result);
            if absent {
                crate::watch::unchanged(*ctx.selected_db, &dst_key);
            }
            notify(
                ctx.pubsub,
                *ctx.selected_db,
                KS_SET,
                "sunionstore",
                &dst_key,
            );
            Some(resp_integer(len))
        }

        "SSCAN" => {
            // SSCAN key cursor [MATCH pattern] [COUNT count]
            if cmd.len() < 3 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'sscan' command",
                ));
            }
            let key: &[u8] = cmd[1];
            let cursor = match crate::commands::helpers::scan_cursor(cmd, 2) {
                Ok(cursor) => cursor,
                Err(e) => return Some(e),
            };

            let db_ref = &ctx.store[*ctx.selected_db];
            let shard = store::get_shard(db_ref, key);
            let map = read_lock!(shard);

            match map.get(key) {
                None => {
                    crate::stats::record_miss();
                    Some(resp_array(vec![resp_bulk_str("0"), resp_array(vec![])]))
                }
                Some(ValueRef::SetEx(s)) if due_first(ctx, s) => {
                    let key = key.to_vec();
                    drop(map);
                    again(ctx, name, &[key])
                }
                Some(value @ (ValueRef::Set(_) | ValueRef::SetEx(_))) => {
                    // The options are read once the key is known to be a set,
                    // as Redis does: a missing key is an empty scan whatever
                    // they say.
                    let options = match crate::commands::helpers::scan_options(cmd, 3, &[]) {
                        Ok(options) => options,
                        Err(e) => return Some(e),
                    };
                    let pattern = options
                        .pattern
                        .as_deref()
                        .map(crate::commands::glob_redis::Glob::new);
                    // The set as it is held, so that a cursor names a place in
                    // the same table on every page; a member due that this
                    // node does not show yet is left out of the page it is on.
                    let inner = Members::whole(value).expect("a set");
                    let now = field_now();
                    let hides = |member: &[u8]| inner.hides(member, now);
                    // A table (#764) gives the cursor itself: a page reads
                    // its own groups, and `COUNT` is the hint it is in Redis
                    // (#770). A cursor from the scan of the earlier form
                    // goes on from that position and ends.
                    if let Some(table) = inner.table() {
                        crate::stats::record_hit();
                        return Some(crate::commands::table_scan::sscan_reply(
                            table,
                            cursor,
                            options.count,
                            pattern.as_ref(),
                            hides,
                        ));
                    }
                    // An array or a block comes back whole, as Redis returns
                    // an intset or a listpack. (The form is told from this
                    // guard: looking again, as `generics::scans_whole` did,
                    // takes the set's read lock a second time, and a second
                    // read on this thread waits behind a writer queued since
                    // the first, which waits for the first: a deadlock.)
                    let (cursor, count) = (0, usize::MAX);
                    // In the order of the members' positions: see
                    // `helpers::scan_position`.
                    let (page, next_cursor) = crate::commands::helpers::scan_page(
                        crate::commands::helpers::prefetched(inner.iter(), |m| m.as_ptr())
                            .map(|m| (crate::commands::helpers::scan_position(&m), m)),
                        cursor,
                        count,
                        inner.len(),
                        1024,
                    );
                    let items: Vec<Vec<u8>> = page
                        .into_iter()
                        .filter(|m| {
                            !hides(m) && pattern.as_ref().is_none_or(|glob| glob.matches(m))
                        })
                        .map(|m| resp_bulk(&m))
                        .collect();

                    crate::stats::record_hit();
                    Some(resp_array(vec![
                        resp_bulk_str(&next_cursor.to_string()),
                        resp_array(items),
                    ]))
                }
                Some(_) => {
                    crate::stats::record_hit();
                    Some(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ))
                }
            }
        }

        // SUNIONCARD / SDIFFCARD
        _ => crate::commands::set_card::handle(ctx, name),
    }
}
