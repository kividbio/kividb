//! Moving elements between lists: the shared core of `LMOVE`, `RPOPLPUSH`,
//! `BLMOVE`, `BRPOPLPUSH`, and the multi-element `LMOVEM` / `BLMOVEM`
//! (Redis 8.10).
//!
//! The single-element commands used to pop from the source first and only then
//! look at the destination, so `LMOVE list not-a-list LEFT LEFT` returned
//! WRONGTYPE *after* removing the element — it was simply gone. Everything
//! here checks the destination before touching the source, and puts the
//! elements back if the destination changes type in between.

use crate::commands::blocking;
use crate::commands::ctx::Ctx;
use crate::commands::helpers::lazy_expire_key;
use crate::commands::lists::Taken;
use crate::keyspace_events::{KS_GENERIC, KS_LIST, notify};
use crate::list_values::{Block, ListValues};
use crate::resp::write::*;
use crate::store;
use crate::store::ValueRef;
use crate::types::KiviDBValue;
use crate::{read_lock, write_lock};
use parking_lot::{RwLock, RwLockUpgradableReadGuard};
use std::sync::Arc;

type Element = Taken;
type List = Arc<RwLock<ListValues>>;

const WRONGTYPE: &str = "WRONGTYPE Operation against a key holding the wrong kind of value";

/// What to move, from which end to which, and how the batch is laid down.
pub(super) struct MoveSpec {
    pub from_left: bool,
    pub to_left: bool,
    pub count: usize,
    /// `EXACTLY`: all `count` elements or none.
    pub exactly: bool,
    /// `OBO` (one by one) rather than `BULK`. See [`destination_order`].
    pub one_by_one: bool,
}

impl MoveSpec {
    /// One element — `LMOVE` and friends.
    pub fn single(from_left: bool, to_left: bool) -> Self {
        Self {
            from_left,
            to_left,
            count: 1,
            exactly: false,
            one_by_one: true,
        }
    }
}

/// `LEFT` → `Some(true)`, `RIGHT` → `Some(false)`.
pub(super) fn parse_end(arg: &[u8]) -> Option<bool> {
    if arg.eq_ignore_ascii_case(b"LEFT") {
        Some(true)
    } else if arg.eq_ignore_ascii_case(b"RIGHT") {
        Some(false)
    } else {
        None
    }
}

/// Parse `<LEFT|RIGHT> <LEFT|RIGHT>` plus the optional
/// `<COUNT n | EXACTLY n> <OBO | BULK>` block. The block is all-or-nothing:
/// a selector without an ordering (or the reverse) is a syntax error.
fn parse_spec(
    wherefrom: &[u8],
    whereto: &[u8],
    how_many: &[&[u8]],
    stream: bool,
) -> Result<MoveSpec, Vec<u8>> {
    let syntax = || resp_error("ERR syntax error");
    let from_left = parse_end(wherefrom).ok_or_else(syntax)?;
    let to_left = parse_end(whereto).ok_or_else(syntax)?;
    let mut spec = MoveSpec::single(from_left, to_left);
    if how_many.is_empty() {
        return Ok(spec);
    }

    // As Redis 8.10's `lmovemParseOptions`: when present, exactly three
    // words, in this order, <COUNT|EXACTLY> <count> <OBO|BULK>.
    let [selector, count, ordering] = how_many else {
        return Err(syntax());
    };
    spec.exactly = if selector.eq_ignore_ascii_case(b"COUNT") {
        false
    } else if selector.eq_ignore_ascii_case(b"EXACTLY") {
        true
    } else {
        return Err(syntax());
    };
    spec.count = crate::commands::helpers::integer_arg(count, stream)
        .filter(|n| *n >= 1)
        .ok_or_else(|| resp_error("ERR count should be greater than 0"))? as usize;
    spec.one_by_one = if ordering.eq_ignore_ascii_case(b"OBO") {
        true
    } else if ordering.eq_ignore_ascii_case(b"BULK") {
        false
    } else {
        return Err(syntax());
    };
    Ok(spec)
}

/// The moved elements in the order they end up at the destination, left to
/// right — which is also the order the reply lists them in.
///
/// `popped` is in pop order. `OBO` pushes them one at a time, so onto the left
/// end each lands in front of the one before it. `BULK` moves the block as it
/// stood in the source, whichever end it was taken from.
fn destination_order<T>(mut popped: Vec<T>, spec: &MoveSpec) -> Vec<T> {
    if reversed(spec) {
        popped.reverse();
    }
    popped
}

/// Whether [`destination_order`] turns the popped elements round.
fn reversed(spec: &MoveSpec) -> bool {
    if spec.one_by_one {
        spec.to_left
    } else {
        // Popping from the right yields the block back to front.
        !spec.from_left
    }
}

/// An element on its way to a list: its reply, written before the lock of
/// the list it goes to is taken, and the block it was kept in, if it had
/// one of its own, given over as it is when it is pushed.
struct Moving {
    reply: Taken,
    block: Option<Block>,
}

impl Moving {
    /// `taken` on its way, its reply written now: call it with no lock
    /// held.
    fn of(taken: Taken) -> Moving {
        match taken {
            Taken::Block(block) => Moving {
                reply: Taken::Bulk(resp_bulk(&block)),
                block: Some(block),
            },
            bulk => Moving {
                reply: bulk,
                block: None,
            },
        }
    }

    /// `taken`, with its reply `reply` written already.
    fn with_reply(taken: Taken, reply: Vec<u8>) -> Moving {
        match taken {
            Taken::Block(block) => Moving {
                reply: Taken::Bulk(reply),
                block: Some(block),
            },
            bulk => Moving {
                reply: bulk,
                block: None,
            },
        }
    }
}

/// Add `element` at one end of `list`: its block as it is (into a list
/// that keeps elements apart; else its bytes are copied into a chunk), or
/// the bytes of its reply.
fn push(list: &mut ListValues, element: &mut Moving, to_left: bool) {
    match element.block.take() {
        Some(block) if to_left => list.push_front_block(block),
        Some(block) => list.push_back_block(block),
        None if to_left => list.push_front(element.reply.bytes()),
        None => list.push_back(element.reply.bytes()),
    }
}

/// Lay `ordered` down at the chosen end of `list` so it reads, left to right,
/// exactly as given.
fn place(list: &mut ListValues, ordered: &mut [Moving], to_left: bool) {
    if to_left {
        for el in ordered.iter_mut().rev() {
            push(list, el, true);
        }
    } else {
        list.reserve(ordered.len());
        for el in ordered {
            push(list, el, false);
        }
    }
}

/// Put `ordered` (in destination order) back at the end of `list` they
/// were popped from, last popped first: the list holds what it held
/// before the pop, in that order.
fn put_back(list: &mut ListValues, ordered: &mut [Moving], spec: &MoveSpec) {
    let mut one = |el: &mut Moving| push(list, el, spec.from_left);
    if reversed(spec) {
        ordered.iter_mut().for_each(&mut one);
    } else {
        ordered.iter_mut().rev().for_each(&mut one);
    }
}

/// How many elements a source of `len` yields, or `None` for "nothing to do".
fn take_count(len: usize, spec: &MoveSpec) -> Option<usize> {
    if len == 0 || (spec.exactly && len < spec.count) {
        None
    } else {
        Some(spec.count.min(len))
    }
}

fn pop_n(list: &mut ListValues, n: usize, from_left: bool) -> Vec<Element> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let el = if from_left {
            list.pop_front_with(Taken::of)
        } else {
            list.pop_back_with(Taken::of)
        };
        match el {
            Some(el) => out.push(el),
            None => break,
        }
    }
    out
}

/// Look `key` up as a list. `Ok(None)` when it does not exist.
fn list_at(ctx: &Ctx, key: &[u8]) -> Result<Option<List>, Vec<u8>> {
    let shard = store::get_shard(&ctx.store[*ctx.selected_db], key);
    match read_lock!(shard).get(key) {
        None => Ok(None),
        Some(ValueRef::List(l)) => Ok(Some(Arc::clone(l))),
        Some(_) => Err(resp_error(WRONGTYPE)),
    }
}

/// What [`move_elements`] moved: the elements in destination order, and
/// whether that emptied the source, which is then deleted. The caller tells
/// of the delete last, after the move itself, as Redis does.
pub(super) struct Moved {
    pub elements: Vec<Element>,
    pub source_deleted: bool,
}

/// Move elements from `src` to `dst`. `Ok(None)` means the source could not
/// satisfy the request (missing, empty, or short of an `EXACTLY` count) and
/// nothing changed.
pub(super) fn move_elements(
    ctx: &Ctx,
    src: &[u8],
    dst: &[u8],
    spec: &MoveSpec,
) -> Result<Option<Moved>, Vec<u8>> {
    let db = *ctx.selected_db;
    lazy_expire_key(ctx.store, db, src);
    // The source first, as in Redis: with nothing to move, what the
    // destination holds does not come into it.
    let Some(src_list) = list_at(ctx, src)? else {
        return Ok(None);
    };
    if dst != src {
        lazy_expire_key(ctx.store, db, dst);
        // The destination's type is checked before anything leaves the source.
        list_at(ctx, dst)?;
    }

    if src == dst {
        // One list: the elements never leave it. Blocks of their own have
        // their replies written first, under a lock that readers share and
        // that no writer can take meanwhile; the write lock then moves
        // the blocks as they are.
        let inner = src_list.upgradable_read();
        let Some(n) = take_count(inner.len(), spec) else {
            return Ok(None);
        };
        let replies = (!inner.is_packed()).then(|| {
            let len = inner.len();
            let reply = |v: crate::list_values::Value<'_>| resp_bulk(&v);
            if spec.from_left {
                inner.range(0, n).map(reply).collect::<Vec<_>>()
            } else {
                inner.range_rev(len - n, len).map(reply).collect()
            }
        });
        let mut inner = RwLockUpgradableReadGuard::upgrade(inner);
        let popped = pop_n(&mut inner, n, spec.from_left);
        let popped: Vec<Moving> = match replies {
            Some(replies) => popped
                .into_iter()
                .zip(replies)
                .map(|(taken, reply)| Moving::with_reply(taken, reply))
                .collect(),
            None => popped.into_iter().map(Moving::of).collect(),
        };
        let mut ordered = destination_order(popped, spec);
        place(&mut inner, &mut ordered, spec.to_left);
        drop(inner);
        ctx.wait_table.notify_signal(dst);
        return Ok(Some(Moved {
            elements: ordered.into_iter().map(|m| m.reply).collect(),
            source_deleted: false,
        }));
    }

    let popped = {
        let mut inner = src_list.write();
        let Some(n) = take_count(inner.len(), spec) else {
            return Ok(None);
        };
        pop_n(&mut inner, n, spec.from_left)
    };
    // The replies, written with no lock held.
    let mut ordered: Vec<Moving> = destination_order(popped, spec)
        .into_iter()
        .map(Moving::of)
        .collect();

    {
        // Held across the push, like LPUSH, so the list cannot be removed
        // from the keyspace between finding it and adding to it.
        let shard = store::get_shard(&ctx.store[db], dst);
        let mut map = write_lock!(shard);
        let dst_list = match map.get(dst) {
            None => {
                let l: List = Arc::new(RwLock::new(ListValues::new()));
                map.insert(dst, KiviDBValue::List(Arc::clone(&l)));
                l
            }
            Some(ValueRef::List(l)) => Arc::clone(l),
            Some(_) => {
                // The destination changed type after we checked it. Put the
                // elements back where they came from rather than lose them,
                // last popped first.
                drop(map);
                put_back(&mut src_list.write(), &mut ordered, spec);
                return Err(resp_error(WRONGTYPE));
            }
        };
        place(&mut dst_list.write(), &mut ordered, spec.to_left);
    }
    ctx.wait_table.notify_signal(dst);

    let source_deleted = delete_if_emptied(ctx, src, &src_list);
    Ok(Some(Moved {
        elements: ordered.into_iter().map(|m| m.reply).collect(),
        source_deleted,
    }))
}

/// A list that has been emptied is deleted, as in Redis. Whether it was.
fn delete_if_emptied(ctx: &Ctx, src: &[u8], src_list: &List) -> bool {
    if !src_list.read().is_empty() {
        return false;
    }
    let shard = store::get_shard(&ctx.store[*ctx.selected_db], src);
    let mut map = write_lock!(shard);
    let still_empty = matches!(
        map.get(src),
        Some(ValueRef::List(l)) if Arc::ptr_eq(l, src_list) && l.read().is_empty()
    );
    if still_empty {
        let removed = map.remove(src);
        drop(map);
        drop(removed);
    }
    still_empty
}

/// The `del` event of a source a move emptied, after the move's own events.
fn tell_source_deleted(ctx: &Ctx, moved: &Moved, src: &[u8]) {
    if moved.source_deleted {
        notify(ctx.pubsub, *ctx.selected_db, KS_GENERIC, "del", src);
    }
}

/// Whether `key` holds something, and it is not a list.
pub(super) fn is_not_a_list(ctx: &Ctx, key: &[u8]) -> bool {
    list_at(ctx, key).is_err()
}

fn elements_reply(elements: Vec<Element>) -> Vec<u8> {
    resp_array(elements.into_iter().map(Taken::into_bulk).collect())
}

fn key_arg(arg: &[u8]) -> Result<Vec<u8>, Vec<u8>> {
    Ok(arg.to_vec())
}

/// `LMOVE` / `RPOPLPUSH`, and the non-blocking half of `BLMOVE` /
/// `BRPOPLPUSH`: move one element and reply with it. `Ok(None)` when the
/// source had nothing to give.
pub(super) fn move_one(
    ctx: &Ctx,
    src: &[u8],
    dst: &[u8],
    from_left: bool,
    to_left: bool,
) -> Result<Option<Element>, Vec<u8>> {
    // One element, as `move_elements` moves a batch, without the vectors:
    // these are the reliable-queue commands.
    let db = *ctx.selected_db;
    lazy_expire_key(ctx.store, db, src);
    let Some(src_list) = list_at(ctx, src)? else {
        return Ok(None);
    };
    let mut source_deleted = false;
    let element = if src == dst {
        // The rotation, within the list: the reply is written first, under
        // a lock that readers share and that no writer can take meanwhile;
        // the write lock then moves the element (its block as it is).
        let inner = src_list.upgradable_read();
        let end = if from_left {
            inner.front()
        } else {
            inner.back()
        };
        let Some(element) = end.map(Taken::of_value) else {
            return Ok(None);
        };
        RwLockUpgradableReadGuard::upgrade(inner).rotate(from_left, to_left, |_| ());
        ctx.wait_table.notify_signal(dst);
        element
    } else {
        lazy_expire_key(ctx.store, db, dst);
        // The destination's type is checked before anything leaves the source.
        list_at(ctx, dst)?;
        let popped = {
            let mut inner = src_list.write();
            if from_left {
                inner.pop_front_with(Taken::of)
            } else {
                inner.pop_back_with(Taken::of)
            }
        };
        let Some(popped) = popped else {
            return Ok(None);
        };
        // The reply, written with no lock held.
        let mut element = Moving::of(popped);
        {
            // Held across the push, as in `move_elements`.
            let shard = store::get_shard(&ctx.store[db], dst);
            let mut map = write_lock!(shard);
            let dst_list = match map.get(dst) {
                None => {
                    let l: List = Arc::new(RwLock::new(ListValues::new()));
                    map.insert(dst, KiviDBValue::List(Arc::clone(&l)));
                    l
                }
                Some(ValueRef::List(l)) => Arc::clone(l),
                Some(_) => {
                    // The destination changed type: the element goes back.
                    drop(map);
                    push(&mut src_list.write(), &mut element, from_left);
                    return Err(resp_error(WRONGTYPE));
                }
            };
            push(&mut dst_list.write(), &mut element, to_left);
        }
        ctx.wait_table.notify_signal(dst);
        source_deleted = delete_if_emptied(ctx, src, &src_list);
        element.reply
    };
    {
        // As Redis (`lmoveGenericCommand`): the push to the destination, the
        // pop from the source, and then, if that emptied it, its delete. The
        // delete came first, and the pop before the push (#173).
        notify(
            ctx.pubsub,
            db,
            KS_LIST,
            if to_left { "lpush" } else { "rpush" },
            dst,
        );
        notify(
            ctx.pubsub,
            db,
            KS_LIST,
            if from_left { "lpop" } else { "rpop" },
            src,
        );
        if source_deleted {
            notify(ctx.pubsub, db, KS_GENERIC, "del", src);
        }
    }
    Ok(Some(element))
}

pub(super) fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    match name {
        "LMOVEM" => {
            // LMOVEM source destination <LEFT|RIGHT> <LEFT|RIGHT>
            //        [<COUNT count | EXACTLY exactly> <OBO | BULK>]
            if ctx.cmd.len() < 5 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'lmovem' command",
                ));
            }
            let parsed = key_arg(ctx.cmd[1]).and_then(|src| {
                let dst = key_arg(ctx.cmd[2])?;
                let spec = parse_spec(
                    ctx.cmd[3],
                    ctx.cmd[4],
                    &ctx.cmd[5..],
                    crate::commands::helpers::applying_stream(ctx),
                )?;
                Ok((src, dst, spec))
            });
            let (src, dst, spec) = match parsed {
                Ok(p) => p,
                Err(e) => return Some(e),
            };
            Some(match move_elements(ctx, &src, &dst, &spec) {
                Err(e) => e,
                Ok(Some(moved)) => {
                    let db = *ctx.selected_db;
                    notify(ctx.pubsub, db, KS_LIST, "lmovem", &src);
                    notify(ctx.pubsub, db, KS_LIST, "lmovem", &dst);
                    tell_source_deleted(ctx, &moved, &src);
                    elements_reply(moved.elements)
                }
                Ok(None) if spec.exactly => resp_null_array(),
                Ok(None) => resp_array(Vec::new()),
            })
        }

        "BLMOVEM" => {
            // BLMOVEM source destination <LEFT|RIGHT> <LEFT|RIGHT> timeout
            //         [<COUNT count | EXACTLY exactly> <OBO | BULK>]
            if ctx.cmd.len() < 6 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'blmovem' command",
                ));
            }
            let parsed = key_arg(ctx.cmd[1]).and_then(|src| {
                let dst = key_arg(ctx.cmd[2])?;
                let spec = parse_spec(
                    ctx.cmd[3],
                    ctx.cmd[4],
                    &ctx.cmd[6..],
                    crate::commands::helpers::applying_stream(ctx),
                )?;
                let timeout = blocking::parse_timeout(ctx.cmd[5])?;
                Ok((src, dst, spec, timeout))
            });
            let (src, dst, spec, timeout) = match parsed {
                Ok(p) => p,
                Err(e) => return Some(e),
            };

            // It may wake to a source that is still too short for EXACTLY,
            // take nothing, and wait again against the same deadline.
            let keys = [src.clone()];
            Some(blocking::wait_for_keys(
                ctx,
                &keys,
                blocking::timeout_from_secs(timeout),
                |ctx, _| match move_elements(ctx, &src, &dst, &spec) {
                    Err(e) if is_not_a_list(ctx, &dst) => Some(blocking::definite(e)),
                    Err(e) => Some(e),
                    Ok(Some(moved)) => {
                        let db = *ctx.selected_db;
                        notify(ctx.pubsub, db, KS_LIST, "lmovem", &src);
                        notify(ctx.pubsub, db, KS_LIST, "lmovem", &dst);
                        tell_source_deleted(ctx, &moved, &src);
                        Some(elements_reply(moved.elements))
                    }
                    Ok(None) => None,
                },
                resp_null_array,
            ))
        }

        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn els(items: &[&str]) -> Vec<Arc<[u8]>> {
        items.iter().map(|s| Arc::from(s.as_bytes())).collect()
    }

    fn strs(items: &[Arc<[u8]>]) -> Vec<String> {
        items
            .iter()
            .map(|e| String::from_utf8_lossy(e).into_owned())
            .collect()
    }

    fn spec(from_left: bool, to_left: bool, one_by_one: bool) -> MoveSpec {
        MoveSpec {
            from_left,
            to_left,
            count: 2,
            exactly: false,
            one_by_one,
        }
    }

    /// Source `1 2 3 4`, two elements, every combination of ends and ordering.
    #[test]
    fn destination_order_matches_the_documented_orderings() {
        // From the left the pop order is 1, 2; from the right it is 4, 3.
        let left = || els(&["1", "2"]);
        let right = || els(&["4", "3"]);

        // OBO: each element is pushed in turn.
        assert_eq!(
            strs(&destination_order(left(), &spec(true, true, true))),
            ["2", "1"]
        );
        assert_eq!(
            strs(&destination_order(left(), &spec(true, false, true))),
            ["1", "2"]
        );
        assert_eq!(
            strs(&destination_order(right(), &spec(false, true, true))),
            ["3", "4"]
        );
        assert_eq!(
            strs(&destination_order(right(), &spec(false, false, true))),
            ["4", "3"]
        );

        // BULK: the block keeps the order it had in the source.
        for to_left in [true, false] {
            assert_eq!(
                strs(&destination_order(left(), &spec(true, to_left, false))),
                ["1", "2"]
            );
            assert_eq!(
                strs(&destination_order(right(), &spec(false, to_left, false))),
                ["3", "4"]
            );
        }
    }

    /// Elements of a list that keeps them apart, popped and then put back
    /// (a destination that turned into another type): the list holds what
    /// it held, in order, the blocks themselves back in it, for every end
    /// and ordering; and their replies are the elements.
    #[test]
    fn elements_put_back_leave_a_plain_list_as_it_was() {
        let element = |i: usize| vec![b'a' + i as u8; 1_100 + i];
        for from_left in [true, false] {
            for to_left in [true, false] {
                for one_by_one in [true, false] {
                    let s = MoveSpec {
                        from_left,
                        to_left,
                        count: 3,
                        exactly: false,
                        one_by_one,
                    };
                    let mut list = ListValues::new();
                    for i in 0..6 {
                        list.push_back(&element(i));
                    }
                    assert!(!list.is_packed());
                    let held: Vec<Vec<u8>> = list.iter().map(|v| v.to_vec()).collect();
                    let popped = pop_n(&mut list, 3, from_left);
                    let blocks: Vec<usize> = popped
                        .iter()
                        .map(|t| match t {
                            Taken::Block(b) => b.as_ptr() as usize,
                            Taken::Bulk(_) => panic!("a plain list's element as bytes"),
                        })
                        .collect();
                    let mut ordered: Vec<Moving> = destination_order(popped, &s)
                        .into_iter()
                        .map(Moving::of)
                        .collect();
                    put_back(&mut list, &mut ordered, &s);
                    let now: Vec<Vec<u8>> = list.iter().map(|v| v.to_vec()).collect();
                    assert_eq!(now, held, "{from_left} {to_left} {one_by_one}");
                    let end: Vec<usize> = if from_left {
                        list.range(0, 3).map(|v| v.as_ptr() as usize).collect()
                    } else {
                        list.range_rev(3, 6).map(|v| v.as_ptr() as usize).collect()
                    };
                    assert_eq!(end, blocks);
                    for m in &ordered {
                        assert!(m.block.is_none());
                        assert!(m.reply.bytes().len() > 1_024);
                    }
                }
            }
        }
    }

    #[test]
    fn exactly_is_all_or_nothing_and_count_is_up_to() {
        let mut s = spec(true, true, true);
        s.count = 3;
        assert_eq!(take_count(2, &s), Some(2));
        assert_eq!(take_count(5, &s), Some(3));
        assert_eq!(take_count(0, &s), None);
        s.exactly = true;
        assert_eq!(take_count(2, &s), None);
        assert_eq!(take_count(3, &s), Some(3));
    }

    #[test]
    fn the_how_many_block_needs_both_halves() {
        let ok = |args: &[&[u8]]| parse_spec(b"LEFT", b"right", args, false).is_ok();
        assert!(ok(&[]));
        assert!(ok(&[b"COUNT", b"2", b"OBO"]));
        assert!(ok(&[b"exactly", b"2", b"bulk"]));
        assert!(!ok(&[b"COUNT", b"2"]));
        assert!(!ok(&[b"OBO"]));
        assert!(!ok(&[b"COUNT", b"0", b"OBO"]));
        assert!(!ok(&[b"COUNT", b"x", b"OBO"]));
        assert!(!ok(&[b"COUNT", b"2", b"SIDEWAYS"]));
        // In Redis's order only.
        assert!(!ok(&[b"OBO", b"COUNT", b"2"]));
        assert!(!ok(&[b"COUNT", b"2", b"OBO", b"extra"]));
        assert!(parse_spec(b"UP", b"LEFT", &[], false).is_err());

        let s = parse_spec(b"right", b"LEFT", &[b"EXACTLY", b"3", b"BULK"], false).unwrap();
        assert!(!s.from_left && s.to_left && s.exactly && !s.one_by_one);
        assert_eq!(s.count, 3);
    }
}
