//! Set member expiration, as Redis 8.12 has it: `SEXPIRE`, `SPEXPIRE`,
//! `SEXPIREAT`, `SPEXPIREAT`, `STTL`, `SPTTL`, `SEXPIRETIME`, `SPEXPIRETIME`,
//! `SPERSIST` and `SADDEX`.
//!
//! A set is given its first member TTL as a hash is its first field TTL: the
//! plain set becomes a `SetEx` (`types::SetInner`) under its shard's write
//! lock, and stays one. A set no member of which ever has a TTL is a plain
//! set, and costs what it did.
//!
//! The deadlines are Unix milliseconds, sent on as they are kept: every
//! command here reaches replicas and the AOF as what it did, with the moment
//! in it (`SPEXPIREAT key at MEMBERS n ...`, `SPERSIST`, `SADDEX key PXAT
//! at ...`), or as the `SREM` of the members a time already past removed.
//! A condition (`NX`, `XX`, `GT`, `LT`, `MNX`, `MXX`) is decided here and is
//! not sent: only the members it let through are.

use crate::commands::ctx::Ctx;
use crate::commands::helpers::{
    applying_stream, field_deadline_after, field_deadline_ms, integer_arg,
    invalid_field_expire_time, now_ms,
};
use crate::commands::set_card::{due_first, expire_members};
use crate::keyspace_events::{KS_SET, notify, notify_subkeys};
use crate::member_set::{MemberSet, after_write, after_write_ex, shared, shared_ex};
use crate::replication::script_feed;
use crate::resp::write::*;
use crate::store;
use crate::store::ValueRef;
use crate::types::{FieldDeadline, KiviDBValue, SetInner, field_now};
use crate::{read_lock, write_lock};
use parking_lot::RwLock;
use std::sync::Arc;

const WRONGTYPE: &str = "WRONGTYPE Operation against a key holding the wrong kind of value";

/// Per member: no such member, or no such key.
const NO_SUCH_MEMBER: i64 = -2;
/// Per member: the condition left it as it was.
const CONDITION_NOT_MET: i64 = 0;
/// Per member: its deadline was set.
const SET: i64 = 1;
/// Per member: the time had come, and it was removed.
const REMOVED: i64 = 2;

pub(super) fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    Some(match name {
        "SEXPIRE" => run_expire(ctx, name, true, false),
        "SPEXPIRE" => run_expire(ctx, name, false, false),
        "SEXPIREAT" => run_expire(ctx, name, true, true),
        "SPEXPIREAT" => run_expire(ctx, name, false, true),
        "STTL" => run_read(ctx, name, ReadMode::RemainingSecs),
        "SPTTL" => run_read(ctx, name, ReadMode::RemainingMillis),
        "SEXPIRETIME" => run_read(ctx, name, ReadMode::AbsoluteSecs),
        "SPEXPIRETIME" => run_read(ctx, name, ReadMode::AbsoluteMillis),
        "SPERSIST" => run_persist(ctx),
        "SADDEX" => run_saddex(ctx),
        _ => return None,
    })
}

fn wrong_number_of_arguments(name: &str) -> Vec<u8> {
    resp_error(&format!(
        "ERR wrong number of arguments for '{}' command",
        name.to_ascii_lowercase()
    ))
}

/// Whether this thread sets a deadline that has passed rather than removing
/// the member: it replays the AOF, or applies a stream with fields held
/// (`expiry::fields_held`), as for a hash field.
#[inline]
fn members_are_held() -> bool {
    crate::expiry::replaying() || crate::expiry::fields_held()
}

/// The members of the set at `key` due now removed first, where this node
/// removes them (`set_card::due_first`).
fn settle(ctx: &Ctx, key: &[u8]) {
    let due = match read_lock!(store::get_shard(&ctx.store[*ctx.selected_db], key)).get(key) {
        Some(ValueRef::SetEx(set)) => due_first(ctx, set),
        _ => false,
    };
    if due {
        expire_members(ctx, &[key]);
    }
}

/// What is under a key, for a command here that writes it.
enum Found {
    Absent,
    Plain(Arc<RwLock<MemberSet>>),
    Ex(Arc<RwLock<SetInner>>),
}

fn found(value: Option<ValueRef<'_>>) -> Result<Found, Vec<u8>> {
    match value {
        None => Ok(Found::Absent),
        Some(ValueRef::Set(set)) => Ok(Found::Plain(Arc::clone(set))),
        Some(ValueRef::SetEx(set)) => Ok(Found::Ex(Arc::clone(set))),
        Some(_) => Err(resp_error(WRONGTYPE)),
    }
}

/// The members of the plain set `set`, for the set with member TTLs that
/// takes its place, under its shard's write lock: moved out when only the
/// keyspace and the caller hold `set`, copied when a reader that took it
/// under the shard lock and let the lock go holds it too, so that reader
/// still reads every member.
pub(crate) fn members_to_move(set: &Arc<RwLock<MemberSet>>) -> MemberSet {
    // One reference is the keyspace's, one the caller's; under the shard's
    // write lock no other can be taken from the keyspace.
    if Arc::strong_count(set) <= 2 {
        std::mem::take(&mut *set.write())
    } else {
        set.read().clone()
    }
}

/// The plain set `set` at `key` made one with member TTLs, in place: its
/// members moved into it, under the shard's write lock `map`.
fn upgrade(
    map: &mut crate::store::ShardMap,
    key: &[u8],
    set: &Arc<RwLock<MemberSet>>,
) -> Arc<RwLock<SetInner>> {
    let members = members_to_move(set);
    let ex = shared_ex(SetInner::from_members(members));
    map.insert(key, KiviDBValue::SetEx(Arc::clone(&ex)));
    ex
}

/// Record, as the running command's effect for replicas and the AOF,
/// `command key [words] MEMBERS n member...`, or `SREM key member...`.
/// Nothing for no members.
fn record(command: &[u8], key: &[u8], words: &[&[u8]], members: &[&[u8]]) {
    if members.is_empty() || !script_feed::recording() {
        return;
    }
    let mut parts = vec![command.to_vec(), key.to_vec()];
    parts.extend(words.iter().map(|w| w.to_vec()));
    if command != b"SREM" {
        parts.push(b"MEMBERS".to_vec());
        parts.push(members.len().to_string().into_bytes());
    }
    parts.extend(members.iter().map(|m| m.to_vec()));
    script_feed::effect(parts);
}

// ── SEXPIRE, SPEXPIRE, SEXPIREAT, SPEXPIREAT ────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Condition {
    Always,
    Nx,
    Xx,
    Gt,
    Lt,
}

/// Whether `condition` lets a member whose deadline is `current` (`None`:
/// it has none) be given `at`.
fn allows(condition: Condition, current: Option<FieldDeadline>, at: FieldDeadline) -> bool {
    match condition {
        Condition::Always => true,
        Condition::Nx => current.is_none(),
        Condition::Xx => current.is_some(),
        Condition::Gt => current.is_some_and(|current| at > current),
        // No deadline is later than any.
        Condition::Lt => current.is_none_or(|current| at < current),
    }
}

/// `[NX|XX|GT|LT] MEMBERS n member...`, in any order, from `cmd[3]`, as
/// Redis 8.12 reads it.
fn parse_setter_tail<'c>(
    cmd: &[&'c [u8]],
    stream: bool,
) -> Result<(Condition, Vec<&'c [u8]>), Vec<u8>> {
    let mut condition = Condition::Always;
    let mut conflict = false;
    let mut members: Option<Vec<&[u8]>> = None;
    let mut i = 3;
    while i < cmd.len() {
        let word = cmd[i];
        let flag = match word.to_ascii_uppercase().as_slice() {
            b"NX" => Some(Condition::Nx),
            b"XX" => Some(Condition::Xx),
            b"GT" => Some(Condition::Gt),
            b"LT" => Some(Condition::Lt),
            _ => None,
        };
        if let Some(flag) = flag {
            // Named twice is the same; two different ones are refused once
            // the rest has been read.
            conflict |= condition != Condition::Always && condition != flag;
            condition = flag;
            i += 1;
            continue;
        }
        if word.eq_ignore_ascii_case(b"MEMBERS") {
            if members.is_some() {
                return Err(resp_error("ERR MEMBERS keyword specified multiple times"));
            }
            if cmd.len() - i < 3 {
                return Err(resp_error(
                    "ERR MEMBERS requires at least nummembers and one member argument",
                ));
            }
            let n = match integer_arg(cmd[i + 1], stream).and_then(|n| usize::try_from(n).ok()) {
                Some(n) if n > 0 => n,
                _ => {
                    return Err(resp_error(
                        "ERR Parameter `numMembers` should be greater than 0",
                    ));
                }
            };
            let start = i + 2;
            if cmd.len() - start < n {
                return Err(resp_error("ERR wrong number of arguments"));
            }
            members = Some(cmd[start..start + n].to_vec());
            i = start + n;
            continue;
        }
        return Err(resp_error(&format!(
            "ERR unknown argument: {}",
            String::from_utf8_lossy(word)
        )));
    }
    if conflict {
        return Err(resp_error("ERR Multiple condition flags specified"));
    }
    match members {
        Some(members) => Ok((condition, members)),
        None => Err(resp_error("ERR missing MEMBERS argument")),
    }
}

/// A Unix time given to `SEXPIREAT`, `SPEXPIREAT` or `SADDEX ... EXAT|PXAT`
/// as the deadline it is kept as, and whether it has come. `None`'s error
/// is the reply.
fn deadline_at(
    ctx: &Ctx,
    name: &str,
    n: i64,
    secs: bool,
) -> Result<(FieldDeadline, bool), Vec<u8>> {
    // A negative one is refused, as by Redis; from the write stream it is
    // taken as a time that has passed.
    if n < 0 && !applying_stream(ctx) {
        return Err(resp_error("ERR invalid expire time, must be >= 0"));
    }
    let at = if n <= 0 {
        0
    } else {
        match field_deadline_ms(n, secs, 0) {
            Some(at) => at as u64,
            None => return Err(invalid_field_expire_time(name)),
        }
    };
    // Come: not after now, as Redis's `checkAlreadyExpired` has it.
    Ok((at, n <= 0 || at <= now_ms()))
}

/// A time to live given to `SEXPIRE`, `SPEXPIRE` or `SADDEX ... EX|PX` as
/// the deadline it is kept as, and whether it has come (0: now).
fn deadline_after(name: &str, n: i64, secs: bool) -> Result<(FieldDeadline, bool), Vec<u8>> {
    if n < 0 {
        return Err(resp_error("ERR invalid expire time, must be >= 0"));
    }
    match field_deadline_after(n, secs) {
        Some(at) => Ok((at, n == 0)),
        None => Err(invalid_field_expire_time(name)),
    }
}

fn run_expire(ctx: &mut Ctx, name: &str, secs: bool, absolute: bool) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 6 {
        return wrong_number_of_arguments(name);
    }
    let stream = applying_stream(ctx);
    let key = cmd[1];
    let Some(n) = integer_arg(cmd[2], stream) else {
        return resp_error("ERR value is not an integer or out of range");
    };
    let deadline = if absolute {
        deadline_at(ctx, name, n, secs)
    } else {
        deadline_after(name, n, secs)
    };
    let (at, come) = match deadline {
        Ok(deadline) => deadline,
        Err(e) => return e,
    };
    let (condition, members) = match parse_setter_tail(cmd, stream) {
        Ok(tail) => tail,
        Err(e) => return e,
    };
    let remove = come && !members_are_held();

    script_feed::effects_begin_if_read(ctx);
    settle(ctx, key);
    let db = *ctx.selected_db;
    let codes = {
        let shard = store::get_shard(&ctx.store[db], key);
        let mut map = write_lock!(shard);
        match found(map.get(key)) {
            Err(e) => return e,
            Ok(Found::Absent) => vec![NO_SUCH_MEMBER; members.len()],
            Ok(Found::Plain(set)) => {
                let present = {
                    let inner = set.read();
                    members.iter().any(|m| inner.contains(m))
                };
                if !present {
                    // Nothing to give a deadline to: the set stays plain.
                    vec![NO_SUCH_MEMBER; members.len()]
                } else if remove {
                    // No member has a deadline: those the condition lets
                    // through go at once, and the set stays plain.
                    let mut inner = set.write();
                    let codes = members
                        .iter()
                        .map(|m| {
                            if !inner.contains(m) {
                                NO_SUCH_MEMBER
                            } else if !allows(condition, None, at) {
                                CONDITION_NOT_MET
                            } else {
                                inner.remove(m);
                                REMOVED
                            }
                        })
                        .collect();
                    after_write(&set, &mut inner);
                    codes
                } else {
                    let ex = upgrade(&mut map, key, &set);
                    apply(&ex, &members, at, condition, remove)
                }
            }
            Ok(Found::Ex(ex)) => apply(&ex, &members, at, condition, remove),
        }
    };

    let with_code = |code: i64| -> Vec<&[u8]> {
        members
            .iter()
            .zip(&codes)
            .filter(|(_, c)| **c == code)
            .map(|(m, _)| *m)
            .collect()
    };
    let (timed, removed) = (with_code(SET), with_code(REMOVED));
    if timed.is_empty() && removed.is_empty() {
        // Nothing for a transaction watching the key to be aborted for.
        crate::watch::unchanged(db, key);
    }
    if !timed.is_empty() {
        crate::field_expiry::track(ctx.store, db, key, at);
        let at_text = at.to_string();
        record(b"SPEXPIREAT", key, &[at_text.as_bytes()], &timed);
        notify(ctx.pubsub, db, KS_SET, "sexpire", key);
        notify_subkeys(ctx.pubsub, db, KS_SET, "sexpire", key, timed);
    }
    if !removed.is_empty() {
        record(b"SREM", key, &[], &removed);
        notify(ctx.pubsub, db, KS_SET, "srem", key);
        notify_subkeys(ctx.pubsub, db, KS_SET, "srem", key, removed);
    }
    // A set the removals emptied is deleted after the command
    // (`handler::can_leave_a_key_empty`).
    resp_array(codes.into_iter().map(resp_integer).collect())
}

/// The members' deadlines set to `at`, each as `condition` lets it, or,
/// when the time has come (`remove`), the members removed.
fn apply(
    set: &Arc<RwLock<SetInner>>,
    members: &[&[u8]],
    at: FieldDeadline,
    condition: Condition,
    remove: bool,
) -> Vec<i64> {
    let mut inner = set.write();
    let codes = members
        .iter()
        .map(|m| {
            if !inner.members.contains(m) {
                return NO_SUCH_MEMBER;
            }
            if !allows(condition, inner.deadline(m), at) {
                return CONDITION_NOT_MET;
            }
            if remove {
                inner.remove(m);
                return REMOVED;
            }
            inner.expiries.insert(*m, at);
            SET
        })
        .collect();
    after_write_ex(set, &mut inner);
    codes
}

// ── STTL, SPTTL, SEXPIRETIME, SPEXPIRETIME ──────────────────────────────────

#[derive(Clone, Copy)]
enum ReadMode {
    RemainingSecs,
    RemainingMillis,
    AbsoluteSecs,
    AbsoluteMillis,
}

/// `MEMBERS n member...` from `cmd[2]`, as the readers and `SPERSIST` take
/// it in Redis 8.12: there and nowhere else.
fn parse_reader_tail<'c>(cmd: &[&'c [u8]], stream: bool) -> Result<Vec<&'c [u8]>, Vec<u8>> {
    if !cmd[2].eq_ignore_ascii_case(b"MEMBERS") {
        return Err(resp_error(
            "ERR Mandatory argument MEMBERS is missing or not at the right position",
        ));
    }
    let n = match integer_arg(cmd[3], stream).and_then(|n| usize::try_from(n).ok()) {
        Some(n) if n > 0 => n,
        _ => {
            return Err(resp_error(
                "ERR Number of members must be a positive integer",
            ));
        }
    };
    if cmd.len() - 4 != n {
        return Err(resp_error(
            "ERR The `nummembers` parameter must match the number of arguments",
        ));
    }
    Ok(cmd[4..].to_vec())
}

/// A member's deadline `at` in the unit asked for, at `now`: what is left
/// rounded up to the second, and the time of day too, as Redis 8.12 does
/// for a member (and for a hash field).
fn deadline_reply(at: FieldDeadline, now: FieldDeadline, mode: ReadMode) -> i64 {
    let saturated = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    let left = at.saturating_sub(now);
    match mode {
        ReadMode::RemainingSecs => saturated(left.div_ceil(1_000)),
        ReadMode::RemainingMillis => saturated(left),
        ReadMode::AbsoluteSecs => saturated(at.div_ceil(1_000)),
        ReadMode::AbsoluteMillis => saturated(at),
    }
}

fn run_read(ctx: &mut Ctx, name: &str, mode: ReadMode) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 5 {
        return wrong_number_of_arguments(name);
    }
    let key = cmd[1];
    let members = match parse_reader_tail(cmd, false) {
        Ok(members) => members,
        Err(e) => return e,
    };
    if crate::commands::helpers::lazy_expire_on_read(ctx.store, *ctx.selected_db, key) {
        crate::stats::record_miss();
        return resp_array(vec![resp_integer(NO_SUCH_MEMBER); members.len()]);
    }
    settle(ctx, key);
    let map = read_lock!(store::get_shard(&ctx.store[*ctx.selected_db], key));
    let value = map.get(key);
    crate::stats::record_lookup(value.is_some());
    let codes: Vec<i64> = match value {
        None => vec![NO_SUCH_MEMBER; members.len()],
        Some(ValueRef::Set(set)) => {
            let inner = set.read();
            members
                .iter()
                .map(|m| {
                    if inner.contains(m) {
                        -1
                    } else {
                        NO_SUCH_MEMBER
                    }
                })
                .collect()
        }
        Some(ValueRef::SetEx(set)) => {
            let inner = set.read();
            let now = field_now();
            members
                .iter()
                .map(|m| {
                    if inner.hides(m, now) || !inner.members.contains(m) {
                        NO_SUCH_MEMBER
                    } else {
                        inner
                            .deadline(m)
                            .map_or(-1, |at| deadline_reply(at, now, mode))
                    }
                })
                .collect()
        }
        Some(_) => return resp_error(WRONGTYPE),
    };
    resp_array(codes.into_iter().map(resp_integer).collect())
}

// ── SPERSIST ────────────────────────────────────────────────────────────────

fn run_persist(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 5 {
        return wrong_number_of_arguments("SPERSIST");
    }
    let key = cmd[1];
    let members = match parse_reader_tail(cmd, applying_stream(ctx)) {
        Ok(members) => members,
        Err(e) => return e,
    };
    script_feed::effects_begin_if_read(ctx);
    settle(ctx, key);
    let db = *ctx.selected_db;
    let codes: Vec<i64> = {
        let map = read_lock!(store::get_shard(&ctx.store[db], key));
        match map.get(key) {
            None => vec![NO_SUCH_MEMBER; members.len()],
            Some(ValueRef::Set(set)) => {
                let inner = set.read();
                members
                    .iter()
                    .map(|m| {
                        if inner.contains(m) {
                            -1
                        } else {
                            NO_SUCH_MEMBER
                        }
                    })
                    .collect()
            }
            // A member due that this node leaves for its master's `SREM`
            // (or loads, or applies a stream) has its deadline taken away,
            // as on the master.
            Some(ValueRef::SetEx(set)) => {
                let mut inner = set.write();
                members
                    .iter()
                    .map(|m| {
                        if !inner.members.contains(m) {
                            NO_SUCH_MEMBER
                        } else if inner.expiries.remove(*m).is_some() {
                            1
                        } else {
                            -1
                        }
                    })
                    .collect()
            }
            Some(_) => return resp_error(WRONGTYPE),
        }
    };
    let persisted: Vec<&[u8]> = members
        .iter()
        .zip(&codes)
        .filter(|(_, c)| **c == 1)
        .map(|(m, _)| *m)
        .collect();
    if !persisted.is_empty() {
        // Sent as what it did: the members whose deadline it took away.
        record(b"SPERSIST", key, &[], &persisted);
        notify(ctx.pubsub, db, KS_SET, "spersist", key);
        notify_subkeys(ctx.pubsub, db, KS_SET, "spersist", key, persisted);
    } else {
        crate::watch::unchanged(db, key);
    }
    resp_array(codes.into_iter().map(resp_integer).collect())
}

// ── SADDEX ──────────────────────────────────────────────────────────────────

/// What `SADDEX` does about the members' deadlines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ttl {
    /// None given: the members have none, those there already included.
    Persist,
    /// `KEEPTTL`: a member there keeps the one it has, a new one has none.
    Keep,
    /// `EX`, `PX`, `EXAT`, `PXAT`: the deadline, and whether it has come.
    At(FieldDeadline, bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Presence {
    Any,
    /// `MNX`: only when none of the members is there.
    None,
    /// `MXX`: only when every one is.
    All,
}

struct SaddexArgs<'c> {
    ttl: Ttl,
    presence: Presence,
    members: Vec<&'c [u8]>,
}

/// `SADDEX key [MNX|MXX] [EX s|PX ms|EXAT t|PXAT t|KEEPTTL] MEMBERS n
/// member...`, the options in any order, as Redis 8.12 reads it.
fn parse_saddex<'c>(ctx: &Ctx, cmd: &[&'c [u8]]) -> Result<SaddexArgs<'c>, Vec<u8>> {
    let stream = applying_stream(ctx);
    let mut ttl: Option<Ttl> = None;
    let mut presence: Option<Presence> = None;
    let mut members: Option<Vec<&[u8]>> = None;
    let mut i = 2;
    while i < cmd.len() {
        let word = cmd[i];
        let upper = word.to_ascii_uppercase();
        match upper.as_slice() {
            b"MNX" | b"MXX" => {
                if presence.is_some() {
                    return Err(resp_error(
                        "ERR Only one of MXX or MNX arguments can be specified",
                    ));
                }
                presence = Some(if upper == b"MNX" {
                    Presence::None
                } else {
                    Presence::All
                });
                i += 1;
            }
            b"KEEPTTL" | b"EX" | b"PX" | b"EXAT" | b"PXAT" => {
                if ttl.is_some() {
                    return Err(resp_error(
                        "ERR Only one of EX, PX, EXAT, PXAT or KEEPTTL arguments can be specified",
                    ));
                }
                if upper == b"KEEPTTL" {
                    ttl = Some(Ttl::Keep);
                    i += 1;
                    continue;
                }
                let Some(raw) = cmd.get(i + 1) else {
                    return Err(wrong_number_of_arguments("SADDEX"));
                };
                let Some(n) = integer_arg(raw, stream) else {
                    return Err(resp_error("ERR value is not an integer or out of range"));
                };
                let secs = matches!(upper.as_slice(), b"EX" | b"EXAT");
                let (at, come) = if matches!(upper.as_slice(), b"EX" | b"PX") {
                    deadline_after("SADDEX", n, secs)?
                } else {
                    deadline_at(ctx, "SADDEX", n, secs)?
                };
                ttl = Some(Ttl::At(at, come));
                i += 2;
            }
            b"MEMBERS" => {
                if members.is_some() {
                    return Err(resp_error("ERR MEMBERS keyword specified multiple times"));
                }
                let Some(raw) = cmd.get(i + 1) else {
                    return Err(wrong_number_of_arguments("SADDEX"));
                };
                let n = match integer_arg(raw, stream).and_then(|n| usize::try_from(n).ok()) {
                    Some(n) if n > 0 => n,
                    _ => return Err(resp_error("ERR invalid number of members")),
                };
                let start = i + 2;
                if cmd.len() - start < n {
                    return Err(resp_error("ERR wrong number of arguments"));
                }
                members = Some(cmd[start..start + n].to_vec());
                i = start + n;
            }
            _ => {
                return Err(resp_error(&format!(
                    "ERR unknown argument: {}",
                    String::from_utf8_lossy(word)
                )));
            }
        }
    }
    let Some(members) = members else {
        return Err(wrong_number_of_arguments("SADDEX"));
    };
    Ok(SaddexArgs {
        ttl: ttl.unwrap_or(Ttl::Persist),
        presence: presence.unwrap_or(Presence::Any),
        members,
    })
}

fn run_saddex(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 5 {
        return wrong_number_of_arguments("SADDEX");
    }
    let key = cmd[1];
    let SaddexArgs {
        ttl,
        presence,
        members,
    } = match parse_saddex(ctx, cmd) {
        Ok(args) => args,
        Err(e) => return e,
    };
    script_feed::effects_begin_if_read(ctx);
    settle(ctx, key);
    let db = *ctx.selected_db;

    // What it did: the members it changed, in the order given (added, given
    // another deadline than the one they had, or their deadline taken away),
    // and those it removed.
    let mut changed: Vec<&[u8]> = Vec::new();
    let mut timed = false;
    let mut removed: Vec<&[u8]> = Vec::new();
    {
        let shard = store::get_shard(&ctx.store[db], key);
        let mut map = write_lock!(shard);
        let here = match found(map.get(key)) {
            Ok(here) => here,
            Err(e) => return e,
        };
        let has = |m: &[u8]| match &here {
            Found::Absent => false,
            Found::Plain(set) => set.read().contains(m),
            Found::Ex(set) => set.read().members.contains(m),
        };
        let allowed = match presence {
            Presence::Any => true,
            Presence::None => !members.iter().any(|m| has(m)),
            Presence::All => members.iter().all(|m| has(m)),
        };
        if !allowed {
            return resp_integer(0);
        }
        match ttl {
            Ttl::At(_, true) if !members_are_held() => {
                // The time has come: the members there go, and no member
                // is added.
                match &here {
                    Found::Absent => {}
                    Found::Plain(set) => {
                        let mut inner = set.write();
                        removed = members
                            .iter()
                            .copied()
                            .filter(|m| inner.remove(m))
                            .collect();
                        after_write(set, &mut inner);
                    }
                    Found::Ex(set) => {
                        let mut inner = set.write();
                        removed = members
                            .iter()
                            .copied()
                            .filter(|m| inner.remove(m))
                            .collect();
                        after_write_ex(set, &mut inner);
                    }
                }
            }
            Ttl::At(at, _) => {
                let ex = match &here {
                    Found::Absent => {
                        let ex = shared_ex(SetInner::new());
                        map.insert(key, KiviDBValue::SetEx(Arc::clone(&ex)));
                        ex
                    }
                    Found::Plain(set) => upgrade(&mut map, key, set),
                    Found::Ex(set) => Arc::clone(set),
                };
                let mut inner = ex.write();
                for m in &members {
                    let added = inner.members.insert_bytes(m);
                    // The deadline it has already: nothing done, as in Redis.
                    if inner.expiries.insert(*m, at) != Some(at) || added {
                        changed.push(*m);
                    }
                }
                after_write_ex(&ex, &mut inner);
                timed = !changed.is_empty();
            }
            Ttl::Persist | Ttl::Keep => match &here {
                Found::Absent => {
                    let mut set = MemberSet::new();
                    changed = members
                        .iter()
                        .copied()
                        .filter(|m| set.insert_bytes(m))
                        .collect();
                    map.insert(key, KiviDBValue::Set(shared(set)));
                }
                Found::Plain(set) => {
                    let mut inner = set.write();
                    changed = members
                        .iter()
                        .copied()
                        .filter(|m| inner.insert_bytes(m))
                        .collect();
                    after_write(set, &mut inner);
                }
                Found::Ex(set) => {
                    let mut inner = set.write();
                    for m in &members {
                        if inner.members.insert_bytes(m)
                            || ttl == Ttl::Persist && inner.expiries.remove(*m).is_some()
                        {
                            changed.push(*m);
                        }
                    }
                    after_write_ex(set, &mut inner);
                }
            },
        }
    }

    if changed.is_empty() && removed.is_empty() {
        return resp_integer(0);
    }
    // Sent as what it did, with the moment in it and no condition left to
    // weigh.
    match ttl {
        Ttl::At(at, _) if timed => {
            crate::field_expiry::track(ctx.store, db, key, at);
            let at_text = at.to_string();
            record(
                b"SADDEX",
                key,
                &[&b"PXAT"[..], at_text.as_bytes()],
                &changed,
            );
        }
        Ttl::At(..) => record(b"SREM", key, &[], &removed),
        Ttl::Persist => record(b"SADDEX", key, &[], &changed),
        Ttl::Keep => record(b"SADDEX", key, &[&b"KEEPTTL"[..]], &changed),
    }
    // Redis 8.12's events: `srem` for members a time already past removed;
    // else `sadd` for any change (a TTL removed included), and `sexpire`
    // after it when TTLs were set. Each names the members it is about.
    if !removed.is_empty() {
        notify(ctx.pubsub, db, KS_SET, "srem", key);
        notify_subkeys(ctx.pubsub, db, KS_SET, "srem", key, removed);
    } else {
        notify(ctx.pubsub, db, KS_SET, "sadd", key);
        let members = || changed.iter().copied();
        notify_subkeys(ctx.pubsub, db, KS_SET, "sadd", key, members());
        if timed {
            notify(ctx.pubsub, db, KS_SET, "sexpire", key);
            notify_subkeys(ctx.pubsub, db, KS_SET, "sexpire", key, members());
        }
    }
    resp_integer(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<Vec<u8>> {
        words.iter().map(|w| w.as_bytes().to_vec()).collect()
    }

    fn tail(words: &[&str]) -> Result<(Condition, Vec<Vec<u8>>), String> {
        let owned = args(words);
        let cmd: Vec<&[u8]> = owned.iter().map(Vec::as_slice).collect();
        parse_setter_tail(&cmd, false)
            .map(|(c, m)| (c, m.into_iter().map(<[u8]>::to_vec).collect()))
            .map_err(|e| String::from_utf8(e).unwrap())
    }

    #[test]
    fn setter_options_are_read_as_redis_8_12_reads_them() {
        let ok = |words: &[&str]| tail(words).unwrap();
        assert_eq!(
            ok(&["SEXPIRE", "s", "10", "MEMBERS", "2", "a", "b"]),
            (Condition::Always, args(&["a", "b"]))
        );
        assert_eq!(
            ok(&["SEXPIRE", "s", "10", "nx", "NX", "members", "1", "a"]),
            (Condition::Nx, args(&["a"]))
        );
        // A flag may follow the members.
        assert_eq!(
            ok(&["SEXPIRE", "s", "10", "MEMBERS", "1", "a", "GT"]),
            (Condition::Gt, args(&["a"]))
        );
        let err = |words: &[&str]| tail(words).unwrap_err();
        assert!(
            err(&["SEXPIRE", "s", "10", "MEMBERS", "1", "a", "NX", "XX"])
                .contains("Multiple condition")
        );
        assert!(err(&["SEXPIRE", "s", "10", "NX", "XX", "YY"]).contains("unknown argument: YY"));
        assert!(
            err(&[
                "SEXPIRE", "s", "10", "MEMBERS", "1", "a", "MEMBERS", "1", "b"
            ])
            .contains("multiple times")
        );
        assert!(err(&["SEXPIRE", "s", "10", "MEMBERS", "01", "a"]).contains("numMembers"));
        assert!(err(&["SEXPIRE", "s", "10", "MEMBERS", "0", "a"]).contains("numMembers"));
        assert!(
            err(&["SEXPIRE", "s", "10", "MEMBERS", "3", "a", "b"])
                .contains("wrong number of arguments")
        );
        assert!(
            err(&["SEXPIRE", "s", "10", "MEMBERS", "1", "a", "b"]).contains("unknown argument: b")
        );
        assert!(err(&["SEXPIRE", "s", "10", "NX", "MEMBERS", "1"]).contains("at least nummembers"));
        assert!(err(&["SEXPIRE", "s", "10", "NX", "NX", "NX"]).contains("missing MEMBERS"));
    }

    #[test]
    fn conditions() {
        assert!(allows(Condition::Always, Some(5), 1));
        assert!(allows(Condition::Nx, None, 1));
        assert!(!allows(Condition::Nx, Some(5), 1));
        assert!(allows(Condition::Xx, Some(5), 1));
        assert!(!allows(Condition::Xx, None, 1));
        assert!(allows(Condition::Gt, Some(5), 6));
        assert!(!allows(Condition::Gt, Some(5), 5));
        assert!(!allows(Condition::Gt, None, 6));
        assert!(allows(Condition::Lt, None, 6));
        assert!(allows(Condition::Lt, Some(5), 4));
        assert!(!allows(Condition::Lt, Some(5), 5));
    }

    #[test]
    fn remaining_time_is_rounded_up() {
        assert_eq!(deadline_reply(10_001, 1, ReadMode::RemainingSecs), 10);
        assert_eq!(deadline_reply(10_002, 1, ReadMode::RemainingSecs), 11);
        assert_eq!(deadline_reply(10_002, 1, ReadMode::RemainingMillis), 10_001);
        assert_eq!(deadline_reply(1_500, 0, ReadMode::AbsoluteSecs), 2);
        assert_eq!(deadline_reply(1_500, 0, ReadMode::AbsoluteMillis), 1_500);
        // One due and still shown has nothing left.
        assert_eq!(deadline_reply(5, 9, ReadMode::RemainingMillis), 0);
    }
}
