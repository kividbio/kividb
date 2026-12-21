//! `SUNIONCARD` and `SDIFFCARD` (Redis 8.10): the count-only counterparts of
//! `SUNION` and `SDIFF`.
//!
//! Neither materialises its result for the client, and with `LIMIT` both stop
//! as soon as the answer is known to have reached it.
//!
//! The walks over the stored sets (`inter_each`, `diff_each`) are shared with
//! `SINTER`, `SINTERSTORE`, `SINTERCARD`, `SDIFF` and `SDIFFSTORE` in
//! `sets.rs`. They read the sets where they are, under their read locks, and
//! copy nothing: an intersection costs the smallest set's size, whatever the
//! size of the others (#759).

use crate::commands::ctx::Ctx;
use crate::commands::helpers::{lazy_expire_on_read, long_work};
use crate::member_set::{Member, MemberSet};
use crate::read_lock;
use crate::resp::write::*;
use crate::store;
use crate::store::ValueRef;
use crate::types::{FieldDeadline, SetInner};
use parking_lot::{MappedRwLockReadGuard, RwLock, RwLockReadGuard};
use std::ops::ControlFlow;
use std::sync::Arc;

/// A set as the set algebra reads it: a plain set, or one whose members may
/// have TTLs, read through its members.
#[derive(Clone)]
pub(super) enum Set {
    Plain(Arc<RwLock<MemberSet>>),
    Ex(Arc<RwLock<SetInner>>),
}

impl From<Arc<RwLock<MemberSet>>> for Set {
    fn from(set: Arc<RwLock<MemberSet>>) -> Self {
        Set::Plain(set)
    }
}

impl Set {
    /// The members, read-locked.
    pub(super) fn read(&self) -> MappedRwLockReadGuard<'_, MemberSet> {
        match self {
            Set::Plain(set) => RwLockReadGuard::map(set.read(), |members| members),
            Set::Ex(set) => RwLockReadGuard::map(set.read(), |inner| &inner.members),
        }
    }

    /// Where the set is: what its locks are ordered by.
    fn addr(&self) -> usize {
        match self {
            Set::Plain(set) => Arc::as_ptr(set) as *const () as usize,
            Set::Ex(set) => Arc::as_ptr(set) as *const () as usize,
        }
    }

    fn same(&self, other: &Set) -> bool {
        self.addr() == other.addr()
    }

    pub(super) fn has_ttls(&self) -> bool {
        matches!(self, Set::Ex(set) if !set.read().expiries.is_empty())
    }
}

/// The set a reader of `set` is shown: the set itself, or, when a member of
/// it is due and this thread hides those (`SetInner::shown`), a copy of the
/// others. A writer (`hide` false) reads every member: the commands that
/// write remove the members due first where this node removes them, and
/// elsewhere a write finds the set as it is, as it does on every replica.
pub(super) fn set_of_ex(set: &Arc<RwLock<SetInner>>, hide: bool) -> Set {
    if hide {
        let inner = set.read();
        let now = crate::types::field_now();
        if inner.has_due(now) && !crate::field_expiry::due_fields_kept() {
            return Set::Plain(Arc::new(RwLock::new(inner.live_members(now))));
        }
    }
    Set::Ex(Arc::clone(set))
}

struct CardArgs<'a> {
    keys: &'a [&'a [u8]],
    /// `0` = unlimited.
    limit: usize,
}

/// Parse `numkeys key [key ...] [APPROX] [LIMIT limit]`. `APPROX` is only
/// recognised when `allow_approx` is set (`SUNIONCARD`).
fn parse_args<'a>(cmd: &'a [&'a [u8]], allow_approx: bool) -> Result<CardArgs<'a>, Vec<u8>> {
    // Not a number is the same error as not a positive one, as in Redis.
    let numkeys: i64 = crate::commands::login::strict_integer(cmd[1])
        .filter(|n| *n > 0)
        .ok_or_else(|| resp_error("ERR numkeys should be greater than 0"))?;
    let keys_end = 2 + numkeys as usize;
    if cmd.len() < keys_end {
        return Err(resp_error(
            "ERR Number of keys can't be greater than number of args",
        ));
    }

    let mut limit = 0usize;
    let mut i = keys_end;
    while i < cmd.len() {
        if cmd[i].eq_ignore_ascii_case(b"LIMIT") && i + 1 < cmd.len() {
            let n: i64 = crate::commands::login::strict_integer(cmd[i + 1])
                .filter(|n| *n >= 0)
                .ok_or_else(|| resp_error("ERR LIMIT can't be negative"))?;
            limit = n as usize;
            i += 2;
        } else if allow_approx && cmd[i].eq_ignore_ascii_case(b"APPROX") {
            // Accepted. The count is always exact here, which is within any
            // error bound an estimate would have had.
            i += 1;
        } else {
            return Err(resp_error("ERR syntax error"));
        }
    }
    Ok(CardArgs {
        keys: &cmd[2..keys_end],
        limit,
    })
}

/// The sets at `keys`, in order; a missing (or expired) key is `None` (an
/// empty set). A key of another type is a WRONGTYPE error, wherever it is in
/// the list and whatever the other keys hold, as in Redis.
///
/// Only the handles are taken, each under its shard's lock in turn; nothing
/// is copied. A write of several keys takes the command gate alone (#729), so
/// none can land between two of these lookups.
pub(super) fn sets_at(ctx: &Ctx, keys: &[&[u8]]) -> Result<Vec<Option<Set>>, Vec<u8>> {
    sets_at_for(ctx, keys, true)
}

/// [`sets_at`], for a reader (`hide`: members due left out, see
/// [`set_of_ex`]) or for a write that stores what it reads.
pub(super) fn sets_at_for(
    ctx: &Ctx,
    keys: &[&[u8]],
    hide: bool,
) -> Result<Vec<Option<Set>>, Vec<u8>> {
    let db = *ctx.selected_db;
    let mut out = Vec::with_capacity(keys.len());
    for raw in keys {
        let key: &[u8] = raw;
        let mut settled = false;
        loop {
            let gone = lazy_expire_on_read(ctx.store, db, key);
            let shard = store::get_shard(&ctx.store[db], key);
            let settle = match read_lock!(shard).get(key).filter(|_| !gone) {
                None => {
                    crate::stats::record_miss();
                    out.push(None);
                    false
                }
                Some(ValueRef::Set(s)) => {
                    crate::stats::record_hit();
                    out.push(Some(Set::Plain(Arc::clone(s))));
                    false
                }
                Some(ValueRef::SetEx(s)) if !settled && due_first(ctx, s) => true,
                Some(ValueRef::SetEx(s)) => {
                    crate::stats::record_hit();
                    out.push(Some(set_of_ex(s, hide)));
                    false
                }
                Some(_) => {
                    crate::stats::record_hit();
                    return Err(resp_error(
                        "WRONGTYPE Operation against a key holding the wrong kind of value",
                    ));
                }
            };
            if !settle {
                break;
            }
            // Its members due removed with no lock of its shard held, and
            // the key looked at again.
            settled = true;
            expire_members(ctx, &[key]);
        }
    }
    Ok(out)
}

thread_local! {
    /// Set while a set command runs again once the members due of its sets
    /// are removed ([`due_first`]): what is due by then is not removed a
    /// second time.
    static AGAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the members of `set` due now are to be removed before the
/// command looks at it: where this node removes them
/// (`field_expiry::policy`), and once a command. Elsewhere a reader is
/// shown the set without them ([`set_of_ex`]) and a write finds it as it is.
#[inline]
pub(super) fn due_first(ctx: &Ctx, set: &Arc<RwLock<SetInner>>) -> bool {
    !AGAIN.get()
        && set.read().has_due(crate::types::field_now())
        && crate::field_expiry::policy(ctx.store) == crate::field_expiry::Policy::Expire
}

/// The members due of the sets at `keys` removed, as their deadlines remove
/// them (`field_expiry::expire_due`, which propagates the `SREM`), with no
/// lock of their shards held.
#[cold]
#[inline(never)]
pub(super) fn expire_members(ctx: &Ctx, keys: &[impl AsRef<[u8]>]) {
    let now = crate::types::field_now();
    for key in keys {
        crate::field_expiry::expire_due(
            ctx.store,
            ctx.index_store,
            *ctx.selected_db,
            key.as_ref(),
            now,
        );
    }
}

/// The set command `name` run again, once the members due of the sets at
/// `keys` are removed ([`expire_members`]). For a command that found one due
/// with its locks held: it lets them go, and comes here.
#[cold]
#[inline(never)]
pub(super) fn again(ctx: &mut Ctx, name: &str, keys: &[Vec<u8>]) -> Option<Vec<u8>> {
    expire_members(ctx, keys);
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            AGAIN.set(self.0);
        }
    }
    let _reset = Reset(AGAIN.replace(true));
    super::sets::handle(ctx, name)
}

/// How a stored set's members take their deadlines from the sets it is made
/// of, as in Redis 8.12: `SUNIONSTORE` the latest a member has in any of
/// them, `SINTERSTORE` the earliest, `SDIFFSTORE` the first set's. A member
/// with no deadline in one set and one in another has that one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Merge {
    Latest,
    Earliest,
    First,
}

/// The deadlines of the members of `result`, made of `sets` ([`Merge`]);
/// `None` when no member of it has one, as when no set has member TTLs.
pub(super) fn merged_deadlines(
    sets: &[Option<Set>],
    result: &MemberSet,
    merge: Merge,
) -> Option<crate::types::Expiries> {
    if result.is_empty() || !sets.iter().flatten().any(Set::has_ttls) {
        return None;
    }
    let handles: Vec<&Set> = match merge {
        Merge::First => sets.first().into_iter().flatten().collect(),
        _ => distinct(sets.iter().flatten()),
    };
    // Read-locked together, in address order (`distinct`).
    let guards: Vec<RwLockReadGuard<'_, SetInner>> = handles
        .iter()
        .filter_map(|set| match set {
            Set::Ex(set) => Some(set.read()),
            Set::Plain(_) => None,
        })
        .collect();
    let mut out = crate::types::Expiries::new();
    result.for_each(|member| {
        let mut at: Option<FieldDeadline> = None;
        for set in &guards {
            if let Some(this) = set.deadline(member) {
                at = Some(match (at, merge) {
                    (None, _) => this,
                    (Some(at), Merge::Latest) => at.max(this),
                    (Some(at), _) => at.min(this),
                });
            }
        }
        if let Some(at) = at {
            out.insert(member, at);
        }
    });
    (!out.is_empty()).then_some(out)
}

/// Each set once, in address order: the order their locks are taken in.
///
/// A key named twice is one set, and its lock must be taken once (a second
/// read lock on one thread can wait behind a queued writer). Sorting and then
/// dropping neighbours keeps this O(k log k) in the number of keys: a store
/// command (`SINTERSTORE d k1 ... k50000`) runs with the command gate held
/// alone, so a quadratic pass there would stall every client.
///
/// Locks are taken in address order, not argument order. A reader waits
/// behind a queued writer, so two commands holding one set each and each
/// waiting for the other's (`SINTER a b` and `SINTER b a`, with an `SADD`
/// queued on each) would wait forever. With one global order, the second
/// command waits for the first set before it holds any.
fn distinct<'a>(sets: impl Iterator<Item = &'a Set>) -> Vec<&'a Set> {
    let mut out: Vec<&Set> = sets.collect();
    out.sort_unstable_by_key(|set| set.addr());
    out.dedup_by(|a, b| a.same(b));
    out
}

/// Read guards on `sets`, in the order given: `distinct`'s, so address order.
fn read_all<'a>(sets: &[&'a Set]) -> Vec<MappedRwLockReadGuard<'a, MemberSet>> {
    sets.iter().map(|set| set.read()).collect()
}

/// The intersection of `sets`: calls `each` for every member of it, up to
/// `limit` of them (`0`: all), and returns how many that was.
///
/// It walks the smallest set and looks each member up in the others, smallest
/// first, so it costs O(smallest x number of sets) and never touches the rest
/// of a big set (#759). Two arrays of integers (#297) are merged instead, as
/// sorted lists are. A missing key is an empty set, and so is the result.
/// The sets are read-locked together, so the answer is of one moment.
pub(super) fn inter_each(
    sets: &[Option<Set>],
    limit: usize,
    mut each: impl FnMut(Member<'_>),
) -> usize {
    if sets.iter().any(Option::is_none) {
        return 0;
    }
    let handles = distinct(sets.iter().flatten());
    let mut guards = read_all(&handles);
    guards.sort_by_key(|set| set.len());
    let Some((smallest, others)) = guards.split_first() else {
        return 0;
    };
    let walk = || {
        let mut count = 0usize;
        let mut found = |member: Member<'_>| {
            each(member);
            count += 1;
            if limit > 0 && count >= limit {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let merged = match others {
            [other] => smallest.try_each_against(other, true, &mut found),
            _ => None,
        };
        if merged.is_none() {
            // The form of each set is looked at once a lookup, the walked
            // one's once in all.
            let _ = smallest.try_each(|member| {
                if others.iter().all(|other| other.contains_member(&member)) {
                    found(member)
                } else {
                    ControlFlow::Continue(())
                }
            });
        }
        count
    };
    long_work(smallest.len().saturating_mul(guards.len()), walk)
}

/// The members of the first set that no other set has: calls `each` for each
/// of them, up to `limit` (`0`: all), and returns how many that was. It walks
/// the first set only and looks its members up in the others, all of them
/// read-locked together.
pub(super) fn diff_each(
    sets: &[Option<Set>],
    limit: usize,
    mut each: impl FnMut(Member<'_>),
) -> usize {
    let Some(Some(first)) = sets.first() else {
        return 0;
    };
    // The first set keeps its place as the one walked; the others are
    // deduplicated. A set minus itself is empty.
    let mut handles = distinct(sets[1..].iter().flatten());
    let at = match handles.binary_search_by_key(&first.addr(), |set| set.addr()) {
        Ok(_) => return 0,
        Err(at) => at,
    };
    handles.insert(at, first);
    let mut guards = read_all(&handles);
    let first = guards.remove(at);
    let others = guards;
    let walk = || {
        let mut count = 0usize;
        let mut found = |member: Member<'_>| {
            each(member);
            count += 1;
            if limit > 0 && count >= limit {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        // Two arrays, or two blocks (#297): merged, or looked up by the
        // fingerprints the block has.
        let paired = match others.as_slice() {
            [other] => first.try_each_against(other, false, &mut found),
            _ => None,
        };
        if paired.is_none() {
            let _ = first.try_each(|member| {
                if others.iter().all(|other| !other.contains_member(&member)) {
                    found(member)
                } else {
                    ControlFlow::Continue(())
                }
            });
        }
        count
    };
    long_work(first.len().saturating_mul(others.len().max(1)), walk)
}

/// The union of `sets`, each distinct set read in turn under its own lock, as
/// before #759 (when each was copied out in turn). Holding every set's lock
/// for the whole build would keep a writer of a small set waiting for the
/// walk of a big one. A write of several keys still cannot land part-way: it
/// takes the command gate alone (#729).
pub(super) fn union_of(sets: &[Option<Set>]) -> MemberSet {
    let handles = distinct(sets.iter().flatten());
    let sizes: Vec<usize> = handles.iter().map(|set| set.read().len()).collect();
    let total = sizes.iter().sum::<usize>();
    long_work(total, || {
        // At least as big as the biggest: the table at once if that is.
        let mut result = MemberSet::with_capacity(sizes.iter().copied().max().unwrap_or(0));
        for set in &handles {
            // A member is copied in only if it is new.
            let _ = set.read().try_each(|member| {
                result.insert_member(&member);
                ControlFlow::<()>::Continue(())
            });
        }
        result
    })
}

/// A set that is to be made of members `walk` hands over, no more than
/// `bound` of them and, as far as the caller can tell, no fewer than
/// `at_least`, all different: `SINTERSTORE` and `SDIFFSTORE`.
///
/// Built as members come when it may be an array or a block, so that it is
/// what adding them one by one makes, as in Redis; as a table otherwise,
/// each member copied into it once, so that a big one is not a block first,
/// and then put in the form it would have grown into if it came out small
/// ([`MemberSet::into_fitting`]). The table starts with room for no more
/// than [`TABLE_START`] members and grows as it is filled, so that it ends
/// the size a set of that many members built by `SADD` is: `bound` can be
/// far more than there are (a table made with room for `bound` kept that
/// room: 1 MiB of groups for a result of a thousand members), and a result
/// that came out much smaller than the start is made again at its size.
/// Started empty instead, a result of 1,000 members cost 29 % more
/// instructions (`SINTERSTORE`, perf `SINTERSTORE-S100000`), in the moves of
/// three growths.
///
/// When `at_least` is more than that start, the table starts with room for
/// `at_least`: a table with room for fewer members than it ends with is no
/// bigger than the one `SADD` grows, and the result skips the growths to
/// it. Each growth moves every member there is, and moving a member of more
/// than seven bytes reads its entry to hash it again: grown from 1,024 to
/// 20M members (`SDIFFSTORE` of a 20M-member set and a small one) the
/// moves took a quarter of the command.
pub(super) fn collect_set(
    bound: usize,
    at_least: usize,
    walk: impl FnOnce(&mut dyn FnMut(Member<'_>)),
) -> MemberSet {
    if bound <= crate::member_set::intset_max().max(crate::member_set::packed_entries()) {
        let mut set = MemberSet::new();
        walk(&mut |member| {
            set.insert_member(&member);
        });
        set
    } else {
        let mut set = MemberSet::new_table(bound.min(TABLE_START.max(at_least)));
        walk(&mut |member| {
            set.insert_member(&member);
        });
        set.into_fitting()
    }
}

/// The room [`collect_set`] starts a table with, at most.
const TABLE_START: usize = 1024;

fn union_card(sets: &[Option<Set>], limit: usize) -> usize {
    let mut sets: Vec<&Set> = sets.iter().flatten().collect();
    // One set (or the same one named repeatedly) needs no accumulator at all.
    sets.dedup_by(|a, b| a.same(b));
    if let [only] = sets.as_slice() {
        let len = only.read().len();
        return if limit > 0 { len.min(limit) } else { len };
    }

    let biggest = sets.iter().map(|set| set.read().len()).max().unwrap_or(0);
    let mut seen = MemberSet::with_capacity(biggest);
    for set in sets {
        let stopped = set.read().try_each(|member| {
            if seen.insert_member(&member) && limit > 0 && seen.len() >= limit {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        if stopped.is_break() {
            return limit;
        }
    }
    seen.len()
}

fn diff_card(sets: &[Option<Set>], limit: usize) -> usize {
    diff_each(sets, limit, |_| {})
}

pub(super) fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    let union = match name {
        "SUNIONCARD" => true,
        "SDIFFCARD" => false,
        // Member expiration, and `None` for a name no set command has.
        _ => return super::set_expiry::handle(ctx, name),
    };
    if ctx.cmd.len() < 3 {
        return Some(resp_error(&format!(
            "ERR wrong number of arguments for '{}' command",
            name.to_ascii_lowercase()
        )));
    }
    let args = match parse_args(&ctx.cmd, union) {
        Ok(a) => a,
        Err(e) => return Some(e),
    };
    let sets = match sets_at(ctx, args.keys) {
        Ok(s) => s,
        Err(e) => return Some(e),
    };
    let count = if union {
        union_card(&sets, args.limit)
    } else {
        diff_card(&sets, args.limit)
    };
    Some(resp_integer(count as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(members: &[&str]) -> Option<Set> {
        Some(Set::Plain(Arc::new(RwLock::new(
            members.iter().map(|m| Arc::from(m.as_bytes())).collect(),
        ))))
    }

    #[test]
    fn union_counts_distinct_members_and_stops_at_the_limit() {
        let sets = [set(&["a", "b", "c"]), None, set(&["c", "d", "e"])];
        assert_eq!(union_card(&sets, 0), 5);
        assert_eq!(union_card(&sets, 3), 3);
        assert_eq!(union_card(&sets, 9), 5);
        assert_eq!(union_card(&[None, None], 0), 0);

        let one = set(&["a", "b"]);
        assert_eq!(union_card(&[one.clone(), one.clone()], 0), 2);
        assert_eq!(union_card(&[one], 1), 1);
    }

    #[test]
    fn diff_counts_what_only_the_first_set_has() {
        let sets = [set(&["a", "b", "c"]), set(&["c", "d", "e"]), None];
        assert_eq!(diff_card(&sets, 0), 2);
        assert_eq!(diff_card(&sets, 1), 1);
        assert_eq!(diff_card(&[None, set(&["a"])], 0), 0);
        assert_eq!(diff_card(&[set(&["a", "b"])], 0), 2);

        // The same set on both sides, and the same subtrahend twice.
        let s = set(&["a", "b"]);
        assert_eq!(diff_card(&[s.clone(), s.clone()], 0), 0);
        let other = set(&["a"]);
        assert_eq!(diff_card(&[s, other.clone(), other], 0), 1);
    }

    fn inter(sets: &[Option<Set>], limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        let n = inter_each(sets, limit, |m| {
            out.push(String::from_utf8(m.to_vec()).unwrap())
        });
        assert_eq!(n, out.len());
        out.sort();
        out
    }

    #[test]
    fn intersection_whatever_the_order_and_sizes() {
        let big: Vec<String> = (0..1000).map(|i| i.to_string()).collect();
        let big: Vec<&str> = big.iter().map(String::as_str).collect();
        let small = set(&["5", "999", "x", "17"]);
        let big = set(&big);
        let want = ["17", "5", "999"];
        assert_eq!(inter(&[big.clone(), small.clone()], 0), want);
        assert_eq!(inter(&[small.clone(), big.clone()], 0), want);
        // The same key twice is one set (and one lock).
        assert_eq!(inter(&[small.clone(), big.clone(), small.clone()], 0), want);
        assert_eq!(inter(&[big.clone(), big.clone()], 0).len(), 1000);
        // A missing key empties it, wherever it is.
        assert_eq!(inter(&[big.clone(), small.clone(), None], 0).len(), 0);
        assert_eq!(inter(&[None, big.clone()], 0).len(), 0);
        // LIMIT stops early, and never counts past the real size.
        assert_eq!(inter(&[big.clone(), small.clone()], 2).len(), 2);
        assert_eq!(inter(&[big.clone(), small.clone()], 3), want);
        assert_eq!(inter(&[big.clone(), small.clone()], 9), want);
        assert_eq!(inter(&[set(&[]), big], 0).len(), 0);
    }

    #[test]
    fn difference_walks_the_first_set() {
        let mut out = Vec::new();
        let first = set(&["a", "b", "c", "d"]);
        let n = diff_each(
            &[first.clone(), set(&["b"]), None, set(&["d", "e"])],
            0,
            |m| out.push(m.to_vec()),
        );
        out.sort();
        assert_eq!(n, 2);
        assert_eq!(out, [b"a".to_vec(), b"c".to_vec()]);
        assert_eq!(diff_each(&[first.clone(), first.clone()], 0, |_| {}), 0);
        assert_eq!(diff_each(&[None, first], 0, |_| {}), 0);
    }

    #[test]
    fn many_repeated_keys_are_one_set_each() {
        let a = set(&["1", "2", "3"]);
        let b = set(&["2", "3", "4"]);
        let c = set(&["3", "9"]);
        let many: Vec<Option<Set>> = (0..60_000)
            .map(|i| [a.clone(), b.clone(), c.clone()][i % 3].clone())
            .collect();
        assert_eq!(inter(&many, 0), ["3"]);
        let mut tail = vec![a.clone()];
        tail.extend(many[1..].iter().cloned());
        assert_eq!(diff_each(&tail, 0, |_| {}), 0); // `a` is among the others
        let mut tail = vec![a.clone()];
        tail.extend((0..60_000).map(|i| [b.clone(), None][i % 2].clone()));
        assert_eq!(diff_each(&tail, 0, |_| {}), 1); // a - b = {1}
        assert_eq!(union_of(&many).len(), 5);
        assert_eq!(distinct(many.iter().flatten()).len(), 3);
    }

    #[test]
    fn locks_are_taken_in_one_order() {
        // Two readers naming the same sets in opposite orders, with writers
        // queued on both, must not wait for each other.
        let plain = |members: &[&str]| -> Arc<RwLock<MemberSet>> {
            Arc::new(RwLock::new(
                members.iter().map(|m| Arc::from(m.as_bytes())).collect(),
            ))
        };
        let a = plain(&["1", "2"]);
        let b = plain(&["2", "3"]);
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let (a, b) = (Arc::clone(&a), Arc::clone(&b));
                crate::cpus::spawn(move || {
                    for i in 0..2000 {
                        let (x, y) = if t % 2 == 0 { (&a, &b) } else { (&b, &a) };
                        if t % 4 < 2 {
                            let sets = [
                                Some(Set::from(Arc::clone(x))),
                                Some(Set::from(Arc::clone(y))),
                            ];
                            assert!(inter_each(&sets, 0, |_| {}) >= 1);
                        } else {
                            x.write().insert(Arc::from(format!("w{t}-{i}").as_bytes()));
                            y.write().remove(format!("w{t}-{i}").as_bytes());
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
    }

    /// A result started with room for what the caller says it has at
    /// least is the size the same members added one by one make, whether
    /// the walk hands over that many or more.
    #[test]
    fn a_result_sized_from_below_is_the_size_adds_make() {
        let members: Vec<Vec<u8>> = (0..20_000)
            .map(|i| format!("member:{i}").into_bytes())
            .collect();
        let mut added = MemberSet::new();
        for m in &members {
            added.insert_bytes(m);
        }
        for at_least in [0, 1_000, 10_000, 19_000, 20_000] {
            let set = collect_set(25_000, at_least, |each| {
                for m in &members {
                    each(Member::Bytes(m));
                }
            });
            assert_eq!(set.len(), members.len(), "at least {at_least}");
            assert_eq!(set.capacity(), added.capacity(), "at least {at_least}");
            assert!(members.iter().all(|m| set.contains(m)));
        }
    }

    #[test]
    fn argument_parsing() {
        let parse =
            |args: &[&[u8]], approx| parse_args(args, approx).map(|a| (a.keys.len(), a.limit));
        assert_eq!(parse(&[b"X", b"2", b"a", b"b"], false), Ok((2, 0)));
        assert_eq!(
            parse(&[b"X", b"1", b"a", b"limit", b"3"], false),
            Ok((1, 3))
        );
        assert_eq!(
            parse(&[b"X", b"1", b"a", b"APPROX", b"LIMIT", b"3"], true),
            Ok((1, 3))
        );
        assert!(parse(&[b"X", b"1", b"a", b"APPROX"], false).is_err());
        assert!(parse(&[b"X", b"0", b"a"], false).is_err());
        assert!(parse(&[b"X", b"3", b"a"], false).is_err());
        assert!(parse(&[b"X", b"1", b"a", b"LIMIT", b"-1"], false).is_err());
        assert!(parse(&[b"X", b"1", b"a", b"LIMIT"], false).is_err());
    }
}
