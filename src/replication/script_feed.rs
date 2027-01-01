//! Replication payloads, matching Redis: a write is propagated as the *effect*
//! it had, not as the command the client typed, whenever those differ.
//!
//! Two properties are needed, and they are not the same thing:
//!
//! * **Determinism** — a replica re-running the command must reach the master's
//!   state. `SPOP` picks random members and `XADD … *` mints an ID from the
//!   local clock, so replaying either produces a *different* result on the
//!   other side.
//! * **Idempotence** — replaying must be safe even if the effect is already
//!   present. This is what AOF recovery needs, because a snapshot taken while
//!   writes are in flight may already contain a write that is also in the log.
//!   `INCRBYFLOAT` is perfectly deterministic yet double-applies, which is why
//!   it is rewritten to an absolute `SET`.
//!
//! This was originally reached only from Lua (`redis.call`). The direct client
//! path propagated `ctx.cmd` verbatim, so `SPOP` and `XADD *` diverged a live
//! replica — measured, not theorised: a replica kept a different 12 of 20 set
//! members, and 4 of 5 stream IDs differed by a millisecond.

use crate::commands::ctx::Ctx;
use crate::commands::helpers::parse_utf8;
use crate::read_lock;
use std::time::UNIX_EPOCH;

thread_local! {
    /// What the command now running on this thread did, written down by the
    /// handler itself in a form that can be replayed. See [`effects_begin`].
    static EFFECTS: std::cell::RefCell<Option<Vec<Vec<Vec<u8>>>>> =
        const { std::cell::RefCell::new(None) };
    /// Whether one of those effects changed the dataset, rather than only
    /// metadata. See [`effect_of_metadata`].
    static CHANGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set while a script's `redis.call` runs a command: its effects are
    /// read after it whether or not the write is observed ([`ScriptCall`]).
    static IN_SCRIPT_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Start recording the running command's effects.
///
/// Most rewrites below can work out what to propagate from the command and
/// its reply. A few cannot: which entries `XREADGROUP … CLAIM` took depends
/// on the clock and on every delivery before it, and whether an
/// `XADD … IDMP` added anything is not in its reply at all. Those handlers
/// call this on entry and [`effect`] for each change they make, and what they
/// recorded is what gets propagated — nothing, if they recorded nothing.
///
/// Thread-local rather than threaded through `Ctx`: the handler and the
/// propagation step run back to back on one thread, and every command that
/// reads the record begins a fresh one first, so a record left behind by a
/// write nobody was listening to is never mistaken for a later command's.
pub(crate) fn effects_begin() {
    EFFECTS.with_borrow_mut(|e| *e = Some(Vec::new()));
    CHANGED.set(false);
}

/// [`effects_begin`], for a command whose record is read only when
/// something reads it: a replica, the backlog, the AOF or a tap
/// (`replication::write_is_observed`), or the script that called it, which
/// counts what it changed by the record (`handler::run_from_script`).
/// Otherwise nothing is recorded, and the command is told so: building the
/// record (`HSETEX key PXAT … FIELDS n field value …`, a copy of every
/// argument) cost `HSETEX` about ten allocations a command with nobody to
/// read it (#543).
///
/// Whether the write is observed cannot change before the record is read:
/// a replica, the backlog and a tap start and stop with the write gate
/// closed (`write_gate::cut`), and this runs inside a write.
///
/// Returns whether effects are being recorded; [`recording`] says the same
/// later on.
#[inline]
pub(crate) fn effects_begin_if_read(ctx: &Ctx<'_>) -> bool {
    CHANGED.set(false);
    let read = super::write_is_observed(ctx) || IN_SCRIPT_CALL.get();
    EFFECTS.with_borrow_mut(|e| {
        if read {
            *e = Some(Vec::new());
        } else if e.is_some() {
            *e = None;
        }
    });
    read
}

/// Whether the running command's effects are being recorded: false after
/// an [`effects_begin_if_read`] that nothing was going to read.
#[inline]
pub(crate) fn recording() -> bool {
    EFFECTS.with_borrow(|e| e.is_some())
}

/// Held while a script's `redis.call` runs a command, whose effects are
/// read after it whether or not anything observes the write.
pub(crate) struct ScriptCall(bool);

impl ScriptCall {
    pub(crate) fn enter() -> Self {
        Self(IN_SCRIPT_CALL.replace(true))
    }
}

impl Drop for ScriptCall {
    fn drop(&mut self) {
        IN_SCRIPT_CALL.set(self.0);
    }
}

/// Whether the running command was called by a script.
pub(crate) fn in_script_call() -> bool {
    IN_SCRIPT_CALL.get()
}

/// Record one replayable command as an effect of the running command.
pub(crate) fn effect(parts: Vec<Vec<u8>>) {
    CHANGED.set(true);
    effect_of_metadata(parts);
}

/// [`effect`], for a change Redis does not count as one: replicas and the
/// AOF get it, but `rdb_changes_since_last_save` does not grow. The delivery
/// count and time an `XREADGROUP` of a consumer's own pending entries bumps
/// are such a change (#27): Redis does not even propagate them.
pub(crate) fn effect_of_metadata(parts: Vec<Vec<u8>>) {
    EFFECTS.with_borrow_mut(|e| {
        if let Some(recorded) = e {
            recorded.push(parts);
        }
    });
}

/// Whether the running command's effects changed the dataset (see
/// [`effect_of_metadata`]). Not cleared when the effects are taken.
pub(crate) fn effects_changed_data() -> bool {
    CHANGED.get()
}

pub(crate) fn effects_take() -> Vec<Vec<Vec<u8>>> {
    EFFECTS.with_borrow_mut(|e| e.take()).unwrap_or_default()
}

/// Build one or more commands to send on the replication / AOF stream for a
/// successful write. Empty vec ⇒ nothing to replicate (e.g. a `SPOP` miss).
///
/// `resp` is the reply the command just produced; the rewrites read the effect
/// out of it (which members were popped, which ID was assigned).
///
/// Not inlined: a write's side effects call it only when the stream is
/// read, and made a two-line wrapper (#901) it was inlined into them,
/// which cost every `SET` 8 instructions more whether or not it ran.
#[inline(never)]
pub fn commands_for_propagation(
    ctx: &Ctx<'_>,
    name: &str,
    cmd: &[&[u8]],
    resp: &[u8],
) -> Vec<Vec<Vec<u8>>> {
    rewritten_for_propagation(ctx, name, cmd, resp).unwrap_or_else(|| {
        if cmd.is_empty() {
            return Vec::new();
        }
        vec![cmd.iter().map(|b| b.to_vec()).collect()]
    })
}

/// Whether [`commands_for_propagation`] gives `cmd` back as it came, known
/// from its name and length alone, for the writes made most: a `SET` with
/// no option (with one it may be rewritten: a TTL from now becomes a
/// moment), and commands that are never rewritten. False is always safe: it
/// only means the arguments are copied first. The test
/// `the_writes_sent_as_they_came_are_not_rewritten` holds the list to
/// `rewritten_for_propagation`.
#[inline]
pub fn sent_as_it_came(name: &str, cmd: &[&[u8]]) -> bool {
    match name {
        "SET" => cmd.len() == 3,
        "INCR" | "DECR" | "INCRBY" | "DECRBY" | "APPEND" | "MSET" | "HSET" | "LPUSH" | "RPUSH"
        | "SADD" | "ZADD" => cmd.len() >= 2,
        _ => false,
    }
}

/// How many commands [`commands_for_propagation`] would give, for a write
/// nothing reads (`replication::write_is_observed`): what it does to work
/// them out is done all the same (the effects it takes are taken), but a
/// command sent as it came is not copied only to be counted (#901).
pub fn propagation_count(ctx: &Ctx<'_>, name: &str, cmd: &[&[u8]], resp: &[u8]) -> usize {
    // What the commands scripts write most with always give, read without
    // building it: `set_feed`, `setex_feed` one command; `expire_feed` one
    // (a `PEXPIREAT` or a `DEL`) for a call answered 1 and none otherwise;
    // and `sort_feed`, which copies the list a `SORT` stored.
    match name {
        "SET" | "SETEX" | "PSETEX" => return 1,
        "EXPIRE" | "PEXPIRE" | "EXPIREAT" | "PEXPIREAT" => {
            return usize::from(cmd.len() >= 3 && parse_resp_integer(resp) == Some(1));
        }
        "SORT" => return sort_feed_count(ctx, cmd),
        _ => {}
    }
    rewritten_for_propagation(ctx, name, cmd, resp)
        .map_or(usize::from(!cmd.is_empty()), |feeds| feeds.len())
}

/// [`commands_for_propagation`] for a command sent as something else than
/// itself; `None` for one sent as it came.
fn rewritten_for_propagation(
    ctx: &Ctx<'_>,
    name: &str,
    cmd: &[&[u8]],
    resp: &[u8],
) -> Option<Vec<Vec<Vec<u8>>>> {
    // Upper case already, from every caller that runs commands; made so only
    // if it is not.
    let upper;
    let name: &str = if name.bytes().any(|b| b.is_ascii_lowercase()) {
        upper = name.to_ascii_uppercase();
        &upper
    } else {
        name
    };
    Some(match name {
        "SPOP" => spop_feed(cmd, resp),
        "EXPIRE" | "PEXPIRE" | "EXPIREAT" | "PEXPIREAT" => expire_feed(ctx, cmd, resp),
        // A TTL given as "this long from now" means something else to whoever
        // runs the command later — a replica a moment behind, or an AOF
        // replayed after a restart, where every TTL would start over. These
        // are sent with the moment of expiry instead.
        "SET" => set_feed(ctx, cmd),
        "SETEX" | "PSETEX" => setex_feed(ctx, name, cmd),
        "GETEX" => getex_feed(ctx, cmd, resp),
        "MSETEX" => vec![absolute_ttl_options(
            ctx,
            cmd,
            msetex_options_start(cmd),
            &[],
            cmd.get(2).copied(),
        )],
        // Sent as what they did, recorded by the commands themselves: the
        // fields whose deadline changed (`HPEXPIREAT … FIELDS`, with no
        // condition left to weigh), whose time to live went (`HPERSIST`), or
        // that went (`HDEL`); nothing for a call that changed nothing.
        "HEXPIRE" | "HPEXPIRE" | "HEXPIREAT" | "HPEXPIREAT" | "HPERSIST" | "HSETEX" | "HGETEX" => {
            effects_take()
        }
        // The same for a set's members: `SPEXPIREAT ... MEMBERS`, `SPERSIST`,
        // `SADDEX ... PXAT`, or the `SREM` of those a time already past
        // removed (`commands::set_expiry`).
        "SEXPIRE" | "SPEXPIRE" | "SEXPIREAT" | "SPEXPIREAT" | "SPERSIST" | "SADDEX" => {
            effects_take()
        }
        // A SET of the result, or DEL/UNLINK; see `cmd_increx`.
        "INCREX" => effects_take(),
        "SORT" => return sort_feed(ctx, cmd),
        "RESTORE" => restore_feed(ctx, cmd),
        "INCRBYFLOAT" => incrbyfloat_feed(cmd, resp),
        "HINCRBYFLOAT" => hincrbyfloat_feed(cmd, resp),
        "XADD" => xadd_feed(cmd, resp),
        // A `~` trim is sent as what it removed; see `exact_trim_args`.
        "XTRIM" if cmd.get(3).is_some_and(|mark| *mark == b"~") => effects_take(),
        // Propagated as the pending-list changes they made; see `effects_begin`.
        "XREADGROUP" | "XCLAIM" | "XAUTOCLAIM" => effects_take(),
        // Sent by the command itself as it went: the documents `DD` deleted
        // as DELs, then the drop without `DD` (`vector::ft_dropindex`); by a
        // replica to its own AOF too.
        "FT.DROPINDEX" => Vec::new(),
        "FT.CREATE" => return crate::commands::search::create_as_stored(ctx).map(|cmd| vec![cmd]),
        // Sent by the command itself, as one `DEL` of the keys it deleted
        // (`cluster::delete_moved`): which they are, its reply does not say.
        "MIGRATE" => Vec::new(),
        "LMOVEM" | "BLMOVEM" => lmovem_feed(name, cmd, resp),
        "TS.ADD" => ts_add_feed(cmd, resp),
        // Sent naming the filter's parameters when it made the filter with
        // a setting of this node's: see `commands::bf`.
        "BF.ADD" | "BF.MADD" | "BF.INSERT" | "BF.RESERVE" => crate::commands::bf::propagation(cmd),
        "CF.ADD" | "CF.ADDNX" | "CF.INSERT" | "CF.INSERTNX" | "CF.RESERVE" => {
            crate::commands::cf::propagation(cmd)
        }
        "TS.MADD" => ts_madd_feed(cmd, resp),
        "CMS.INCRBY" => crate::commands::cms::incrby_feed(cmd, resp)
            .into_iter()
            .collect(),
        "CMS.INITBYDIM" | "CMS.INITBYPROB" => vec![crate::commands::cms::init_feed(cmd)],
        "TS.INCRBY" | "TS.DECRBY" => {
            ts_incrby_feed(cmd, resp, crate::commands::ts::applied_as_1_2_0(ctx, cmd))
        }
        // The fieldset lives in the client's session, which no replica (and no
        // AOF replay) has: send the hash it produced instead.
        "HIMPORT" => crate::commands::hash_import::propagation(ctx.client_id, cmd),
        "BLMOVE" => blocking_move_feed(cmd, resp, "LMOVE", 5),
        "BLPOP" | "BRPOP" | "BZPOPMIN" | "BZPOPMAX" | "BLMPOP" | "BZMPOP" => {
            blocking_pop_feed(name, cmd, resp)
        }
        "BRPOPLPUSH" => blocking_move_feed(cmd, resp, "RPOPLPUSH", 3),
        "BZMOVE" => bzmove_feed(cmd, resp),
        _ => return None,
    })
}

/// Where a `SORT ... STORE` run here stores its result. `None` for a `SORT`
/// sent as it came: one without a `STORE`, and one applied from a master's
/// stream or an AOF.
fn sort_destination<'a>(ctx: &Ctx<'_>, cmd: &[&'a [u8]]) -> Option<&'a [u8]> {
    if ctx.apply_replication {
        return None;
    }
    let stored = crate::keyspec::key_positions("SORT", cmd).iter().nth(1)?;
    cmd.get(stored).copied()
}

/// A `SORT ... STORE` as the list it stored: its destination deleted, and
/// the elements pushed, in order, by one `RPUSH`; the deletion alone when
/// it stored nothing. The two are one step to replicas and the AOF
/// (`replication::replicate_feeds`).
///
/// Read from the destination, which the command still holds the order of
/// writes of.
fn sort_feed(ctx: &Ctx<'_>, cmd: &[&[u8]]) -> Option<Vec<Vec<Vec<u8>>>> {
    let dst = sort_destination(ctx, cmd)?;
    let mut feeds = vec![vec![b"DEL".to_vec(), dst.to_vec()]];
    let shard = crate::store::get_shard(&ctx.store[*ctx.selected_db], dst);
    if let Some(crate::store::ValueRef::List(list)) = read_lock!(shard).peek(dst) {
        let list = list.read();
        let mut push = Vec::with_capacity(list.len() + 2);
        push.extend([b"RPUSH".to_vec(), dst.to_vec()]);
        push.extend(list.iter().map(|element| element.to_vec()));
        feeds.push(push);
    }
    Some(feeds)
}

/// How many commands [`sort_feed`] gives, or 1 for a `SORT` sent as it came,
/// with nothing copied.
fn sort_feed_count(ctx: &Ctx<'_>, cmd: &[&[u8]]) -> usize {
    let Some(dst) = sort_destination(ctx, cmd) else {
        return usize::from(!cmd.is_empty());
    };
    let shard = crate::store::get_shard(&ctx.store[*ctx.selected_db], dst);
    let stored = matches!(
        read_lock!(shard).peek(dst),
        Some(crate::store::ValueRef::List(_))
    );
    1 + usize::from(stored)
}

/// Replace an auto-generated `XADD` ID (`*`, or `ms-*`) with the concrete ID the
/// master assigned, leaving every other argument alone.
///
/// Without this each side generates its own ID from its own clock, so entries
/// that are logically the same get different identities — and a stream ID *is*
/// the entry's identity, so consumer-group state, `XRANGE` bounds and `XACK`
/// all key differently on the replica.
///
/// An explicit ID is already deterministic and passes through untouched.
fn xadd_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    let verbatim = || vec![cmd.iter().map(|b| b.to_vec()).collect::<Vec<Vec<u8>>>()];

    let opts = crate::commands::streams::parse_xadd_options(cmd, true);
    // An idempotent XADD may have added nothing — a recognised retry replies
    // with the original entry's ID, which looks exactly like a fresh one. The
    // handler recorded what, if anything, it added.
    // Nor is how much a `~` trimmed.
    if opts.idmp.is_some() || opts.approx {
        return effects_take();
    }
    let Some(id_arg) = cmd.get(opts.id_index) else {
        return verbatim();
    };
    // `*` (both ms and seq auto) or `ms-*` (seq auto) — anything else is fixed.
    if !id_arg.contains(&b'*') {
        return verbatim();
    }

    // XADD replies with the assigned ID as a bulk string. Anything else (an
    // error, or NOMKSTREAM's null on a missing key) means no entry was added.
    let Some((_, Some(assigned))) = parse_bulk(resp) else {
        return Vec::new();
    };

    let mut parts: Vec<Vec<u8>> = cmd.iter().map(|b| b.to_vec()).collect();
    parts[opts.id_index] = assigned;
    vec![parts]
}

/// `LMOVEM` propagates as itself when it moved something and as nothing when
/// it did not. `BLMOVEM` propagates as `LMOVEM`: the replica must not wait,
/// and by the time the master replies the elements are there to be moved.
fn lmovem_feed(name: &str, cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    // A non-empty array reply means elements moved; `*0` and `*-1` do not.
    let moved =
        resp.first() == Some(&b'*') && !resp.starts_with(b"*0\r\n") && !resp.starts_with(b"*-1");
    if !moved {
        return Vec::new();
    }
    let mut parts: Vec<Vec<u8>> = cmd.iter().map(|b| b.to_vec()).collect();
    if name == "BLMOVEM" && parts.len() >= 6 {
        parts.remove(5); // timeout
        parts[0] = b"LMOVEM".to_vec();
    }
    vec![parts]
}

/// `BLMOVE` / `BRPOPLPUSH` propagate as their non-blocking forms, and only
/// when an element actually moved. `timeout_index` is the argument to drop.
fn blocking_move_feed(
    cmd: &[&[u8]],
    resp: &[u8],
    plain_name: &str,
    timeout_index: usize,
) -> Vec<Vec<Vec<u8>>> {
    if !matches!(parse_bulk(resp), Some((_, Some(_)))) {
        return Vec::new();
    }
    let mut parts: Vec<Vec<u8>> = cmd.iter().map(|b| b.to_vec()).collect();
    if parts.len() > timeout_index {
        parts.remove(timeout_index);
    }
    parts[0] = plain_name.as_bytes().to_vec();
    vec![parts]
}

/// `BZMOVE source destination <MIN | MAX> timeout [COUNT n]` propagates as
/// `ZMOVE source destination <MIN | MAX> [COUNT n]` when it moved something,
/// and as nothing when it did not (its time ran out, or it never waited).
/// The replica does not wait: by the time the master replies, the members
/// are there to be moved, and it moves the same ones from the same state.
fn bzmove_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if cmd.len() < 5 || !array_header(resp).is_some_and(|(moved, _)| moved > 0) {
        return Vec::new();
    }
    let mut parts: Vec<Vec<u8>> = cmd[..4].iter().map(|b| b.to_vec()).collect();
    parts[0] = b"ZMOVE".to_vec();
    parts.extend(cmd[5..].iter().map(|b| b.to_vec()));
    vec![parts]
}

/// `BLPOP`, `BRPOP`, `BZPOPMIN`, `BZPOPMAX`, `BLMPOP` and `BZMPOP` propagate
/// as the pop they made, as in Redis: `LPOP key`, `ZPOPMIN key`, and for the
/// `M` forms `LPOP key count` / `ZPOPMIN key count` with the number taken,
/// all for the key the reply names. A replica, or the AOF replayed, then
/// takes the same elements from the same key: the blocking form, run there,
/// looks at its keys in order and could take from another one than the
/// master did (the master leaves a key to a client that has waited longer).
/// Nothing is sent when nothing was popped.
fn blocking_pop_feed(name: &str, cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    let verbatim = || vec![cmd.iter().map(|b| b.to_vec()).collect::<Vec<Vec<u8>>>()];
    let Some((elements, header)) = array_header(resp) else {
        // A null reply, or none (a client that has parked): nothing popped.
        if resp.is_empty() || resp.starts_with(b"*-1") || resp.starts_with(b"_") {
            return Vec::new();
        }
        return verbatim();
    };
    if elements < 2 {
        return Vec::new();
    }
    let Some((used, Some(key))) = parse_bulk(&resp[header..]) else {
        return verbatim();
    };
    let plain: &[u8] = match name {
        "BLPOP" => b"LPOP",
        "BRPOP" => b"RPOP",
        "BZPOPMIN" => b"ZPOPMIN",
        "BZPOPMAX" => b"ZPOPMAX",
        // BLMPOP / BZMPOP timeout numkeys key [key ...] LEFT|RIGHT|MIN|MAX ...
        _ => {
            let numkeys = cmd
                .get(2)
                .and_then(|n| std::str::from_utf8(n).ok())
                .and_then(|n| n.parse::<usize>().ok());
            let side = numkeys
                .and_then(|n| 3usize.checked_add(n))
                .and_then(|i| cmd.get(i));
            let plain: &[u8] = match side.map(|s| s.to_ascii_uppercase()).as_deref() {
                Some(b"LEFT") => b"LPOP",
                Some(b"RIGHT") => b"RPOP",
                Some(b"MIN") => b"ZPOPMIN",
                Some(b"MAX") => b"ZPOPMAX",
                _ => return verbatim(),
            };
            let Some((count, _)) = array_header(&resp[header + used..]) else {
                return verbatim();
            };
            if count == 0 {
                return Vec::new();
            }
            return vec![vec![plain.to_vec(), key, count.to_string().into_bytes()]];
        }
    };
    vec![vec![plain.to_vec(), key]]
}

/// The element count of the array whose header starts `resp`, and the
/// header's length; `None` for anything else, a null array among them.
fn array_header(resp: &[u8]) -> Option<(usize, usize)> {
    if resp.first()? != &b'*' {
        return None;
    }
    let line_end = resp.windows(2).position(|w| w == b"\r\n")?;
    let count = std::str::from_utf8(resp.get(1..line_end)?)
        .ok()?
        .parse()
        .ok()?;
    Some((count, line_end + 2))
}

/// `TS.ADD key time value`: sent with the time it replied, in place of the
/// one given. `*` is the master's clock at the moment it ran, which a
/// replica (or the AOF, replayed later) would read as its own. A time
/// given is sent as the plain number every version reads, not as the
/// client wrote it.
fn ts_add_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if crate::commands::ts::ts_changed_nothing() {
        return Vec::new();
    }
    let mut parts: Vec<Vec<u8>> = cmd.iter().map(|b| b.to_vec()).collect();
    if cmd.len() > 2
        && let Some(ts) = parse_resp_integer(resp)
    {
        parts[2] = sample_time(ts);
    }
    vec![parts]
}

/// A sample's time as a TS command replied it, an `i64`, as the `u64` the
/// series holds. A time above `i64::MAX`, which a replica or a replayed AOF
/// takes from a record an older version wrote, is replied as a negative
/// number, which no TS command takes (#592).
fn sample_time(replied: i64) -> Vec<u8> {
    (replied as u64).to_string().into_bytes()
}

/// `TS.MADD` with `*` timestamps: each replaced by the one it was given, read
/// from the matching element of the reply.
///
/// A sample that was refused is left out, as RedisTimeSeries leaves it out:
/// it changed nothing. Sent with its `*`, a replica stamped it with its own
/// clock and could add a sample the master had refused.
fn ts_madd_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if resp.first() != Some(&b'*') || cmd.is_empty() {
        return vec![cmd.iter().map(|b| b.to_vec()).collect()];
    }
    let ignored = crate::commands::ts::ts_madd_ignored();
    // The reply is an array with one element per sample: `:timestamp`, or an
    // error for a sample that was refused.
    let mut lines = resp.split(|b| *b == b'\n');
    lines.next(); // the array header
    let mut parts: Vec<Vec<u8>> = vec![cmd[0].to_vec()];
    for (i, (sample, line)) in cmd[1..].chunks(3).zip(lines).enumerate() {
        // In order: `ts_madd` notes them as it goes.
        if ignored.binary_search(&i).is_ok() {
            continue;
        }
        match line.first() {
            Some(b'-') => continue,
            Some(b':') if sample.len() == 3 => {
                let replied = line[1..].trim_ascii();
                parts.push(sample[0].to_vec());
                parts.push(
                    std::str::from_utf8(replied)
                        .ok()
                        .and_then(|t| t.parse::<i64>().ok())
                        .map_or_else(|| replied.to_vec(), sample_time),
                );
                parts.push(sample[2].to_vec());
            }
            _ => parts.extend(sample.iter().map(|b| b.to_vec())),
        }
    }
    if parts.len() == 1 {
        return Vec::new();
    }
    vec![parts]
}

/// `TS.INCRBY` / `TS.DECRBY` default to "now" too; pin the timestamp used.
///
/// `of_1_2_0`: the command was a record of 1.2.0, applied as 1.2.0 read it
/// (`ts::applied_as_1_2_0`). It is sent as 1.2.0 wrote it, its time at the
/// end, given the time it replied, so that it is read again as it was here.
fn ts_incrby_feed(cmd: &[&[u8]], resp: &[u8], of_1_2_0: bool) -> Vec<Vec<Vec<u8>>> {
    let verbatim = || vec![cmd.iter().map(|b| b.to_vec()).collect::<Vec<Vec<u8>>>()];
    let Some(ts) = parse_resp_integer(resp) else {
        return verbatim();
    };
    if of_1_2_0 {
        let mut parts: Vec<Vec<u8>> = cmd.iter().map(|b| b.to_vec()).collect();
        if let Some(at) = parts.last_mut() {
            *at = sample_time(ts);
        }
        return vec![parts];
    }
    // Each `TIMESTAMP` option the command read is given the time it used, in
    // its place, so every other word is where it was and reads as it did; a
    // word `TIMESTAMP` that is a label's value is left alone. And the time
    // goes right after the value, before any option, behind 1.2.1's mark
    // (`ts::INCRBY_MARK`), which tells the record from one 1.2.0 sent. Added
    // at the end, as 1.2.0 did, it made a label of a word left over from
    // `LABELS` (#555).
    let mut parts: Vec<Vec<u8>> = cmd.iter().map(|b| b.to_vec()).collect();
    let ts = sample_time(ts);
    for at in crate::commands::ts::incrby_timestamp_options(cmd) {
        parts[at + 1] = ts.clone();
    }
    let at = parts.len().min(3);
    parts.insert(at, ts);
    parts.insert(at, crate::commands::ts::INCRBY_MARK.to_vec());
    vec![parts]
}

fn spop_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if cmd.len() < 2 {
        return Vec::new();
    }
    let key = cmd[1].to_vec();
    match resp.first().copied() {
        Some(b'$') => {
            if let Some((_n, member_opt)) = parse_bulk(resp)
                && let Some(member) = member_opt
            {
                return vec![vec![b"SREM".to_vec(), key, member]];
            }
            Vec::new()
        }
        // `~`: the set a RESP3 client is answered with, from a script too
        // after `redis.setresp(3)`. It was not looked at, and the members
        // popped stayed on the replicas and in the AOF.
        Some(b'*' | b'~') => {
            if let Some((_n, members)) = parse_array(resp) {
                if members.is_empty() {
                    return Vec::new();
                }
                let mut parts = vec![b"SREM".to_vec(), key];
                parts.extend(members);
                return vec![parts];
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn integer_arg(arg: &[u8]) -> Option<i64> {
    parse_utf8(arg).and_then(|s| s.parse().ok())
}

fn owned(cmd: &[&[u8]]) -> Vec<Vec<u8>> {
    cmd.iter().map(|arg| arg.to_vec()).collect()
}

/// When `key` expires, in Unix milliseconds, if it has a TTL.
fn expiry_ms(ctx: &Ctx<'_>, key: &[u8]) -> Option<u64> {
    let shard = crate::store::get_shard(&ctx.store[*ctx.selected_db], key);
    read_lock!(shard).expires(key)
}

/// `cmd` with its time option, looked for from `start`, sent as
/// `PXAT <unix-ms>`, as Redis sends `SET`: the last one given, which is the
/// one that took effect, and none of the others. Only the first was
/// rewritten, so `SET k v EX 10 EX 20` went out as `SET k v PXAT <t> EX 20`,
/// which a replica or a replayed AOF refused.
///
/// `with_argument` names the options that take an argument, so that argument
/// is not read as an option. A relative time (`EX`, `PX`) is sent as the
/// deadline `key` was given here ([`stored_deadline`]).
fn absolute_ttl_options(
    ctx: &Ctx<'_>,
    cmd: &[&[u8]],
    start: usize,
    with_argument: &[&str],
    key: Option<&[u8]>,
) -> Vec<Vec<u8>> {
    let mut times = Vec::new();
    let mut i = start;
    while i < cmd.len() {
        let token = String::from_utf8_lossy(cmd[i]).to_ascii_uppercase();
        if matches!(token.as_str(), "EX" | "PX" | "EXAT" | "PXAT") {
            times.push(i);
            i += 2;
            continue;
        }
        i += if with_argument.contains(&token.as_str()) {
            2
        } else {
            1
        };
    }
    let Some(&last) = times.last() else {
        return owned(cmd);
    };
    let Some(n) = cmd.get(last + 1).and_then(|arg| integer_arg(arg)) else {
        return owned(cmd);
    };
    let at = if cmd[last].eq_ignore_ascii_case(b"EX") {
        stored_deadline(ctx, key, n.saturating_mul(1000))
    } else if cmd[last].eq_ignore_ascii_case(b"PX") {
        stored_deadline(ctx, key, n)
    } else if cmd[last].eq_ignore_ascii_case(b"EXAT") {
        n.saturating_mul(1000)
    } else {
        n
    };
    let mut out: Vec<Vec<u8>> = cmd
        .iter()
        .enumerate()
        .filter(|(j, _)| !times.iter().any(|&t| *j == t || *j == t + 1))
        .map(|(_, arg)| arg.to_vec())
        .collect();
    out.push(b"PXAT".to_vec());
    out.push(at.to_string().into_bytes());
    out
}

/// The deadline a command with a relative time to live of `ms` gave `key`,
/// read back from the key, as `expire_feed` and `getex_feed` send theirs:
/// worked out again here from the clock, it was later than the master's by
/// however long had gone by since, a millisecond now and then, and inside a
/// script, whose commands keep time by the script's frozen clock, by how
/// long the script had run (#602). From the clock only when the key has no
/// deadline (a write that did not happen: a condition that did not hold,
/// which the reader of the stream weighs again and refuses too).
fn stored_deadline(ctx: &Ctx<'_>, key: Option<&[u8]>, ms: i64) -> i64 {
    key.and_then(|key| expiry_ms(ctx, key))
        .and_then(|at| i64::try_from(at).ok())
        .unwrap_or_else(|| now_ms().saturating_add(ms))
}

/// `SET key value [...] EX|PX|EXAT|PXAT time` → the same with `PXAT`.
fn set_feed(ctx: &Ctx<'_>, cmd: &[&[u8]]) -> Vec<Vec<Vec<u8>>> {
    vec![absolute_ttl_options(
        ctx,
        cmd,
        3,
        &["IFEQ", "IFNE", "IFDEQ", "IFDNE"],
        cmd.get(1).copied(),
    )]
}

/// `SETEX key seconds value` / `PSETEX key ms value` → `SET key value PXAT at`.
fn setex_feed(ctx: &Ctx<'_>, name: &str, cmd: &[&[u8]]) -> Vec<Vec<Vec<u8>>> {
    let ttl = match cmd.get(2).and_then(|arg| integer_arg(arg)) {
        Some(ttl) if cmd.len() == 4 => ttl,
        _ => return vec![owned(cmd)],
    };
    let ms = if name == "SETEX" {
        ttl.saturating_mul(1000)
    } else {
        ttl
    };
    vec![vec![
        b"SET".to_vec(),
        cmd[1].to_vec(),
        cmd[3].to_vec(),
        b"PXAT".to_vec(),
        stored_deadline(ctx, Some(cmd[1]), ms)
            .to_string()
            .into_bytes(),
    ]]
}

/// `GETEX` reads; what it changes is the key's TTL, and that is what is sent:
/// `PERSIST`, or the deadline the key was left with, whichever option gave
/// it, or `DEL` for a time that had already come. Only the first option was
/// read, so `GETEX k EX 40 EX 50` went out as 40.
fn getex_feed(ctx: &Ctx<'_>, cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    // Nothing there, or no option: nothing changed.
    if cmd.len() < 3 || resp.starts_with(b"$-1") || resp.starts_with(b"_") {
        return Vec::new();
    }
    let key = cmd[1];
    if cmd[2..]
        .iter()
        .any(|arg| arg.eq_ignore_ascii_case(b"PERSIST"))
    {
        return vec![vec![b"PERSIST".to_vec(), key.to_vec()]];
    }
    match expiry_ms(ctx, key) {
        Some(at) => vec![vec![
            b"PEXPIREAT".to_vec(),
            key.to_vec(),
            at.to_string().into_bytes(),
        ]],
        None => {
            let shard = crate::store::get_shard(&ctx.store[*ctx.selected_db], key);
            if read_lock!(shard).contains_key(key) {
                // Not what GETEX with a time leaves; sent as it came.
                vec![owned(cmd)]
            } else {
                vec![vec![b"DEL".to_vec(), key.to_vec()]]
            }
        }
    }
}

/// Where the options of `MSETEX numkeys key value [key value ...] [options]`
/// begin.
fn msetex_options_start(cmd: &[&[u8]]) -> usize {
    let numkeys = cmd
        .get(1)
        .and_then(|arg| integer_arg(arg))
        .filter(|n| *n > 0)
        .unwrap_or(0) as usize;
    2usize.saturating_add(numkeys.saturating_mul(2))
}

/// `INCREX` can refuse to move (a bound), can round (BYFLOAT), and can set a
/// TTL only when there is none (ENX): what is sent is where it left the key.
/// `RESTORE key ttl payload …` with a relative TTL → the same with `ABSTTL`
/// and the deadline the key was given here, read back from the key as
/// `expire_feed` does: worked out again from the clock, it was up to 1 ms
/// off what the master keeps, on every replica and in the AOF (#602).
fn restore_feed(ctx: &Ctx<'_>, cmd: &[&[u8]]) -> Vec<Vec<Vec<u8>>> {
    let mut out = owned(cmd);
    let absolute = cmd
        .iter()
        .skip(4)
        .any(|arg| arg.eq_ignore_ascii_case(b"ABSTTL"));
    if !absolute
        && let Some(ttl) = cmd.get(2).and_then(|arg| integer_arg(arg))
        && ttl > 0
    {
        out[2] = stored_deadline(ctx, cmd.get(1).copied(), ttl)
            .to_string()
            .into_bytes();
        out.push(b"ABSTTL".to_vec());
    }
    vec![out]
}

/// `EXPIRE key seconds` / `PEXPIRE key ms` / `EXPIREAT key secs` /
/// `PEXPIREAT key ms` → `PEXPIREAT key at`, or `DEL key` when the key went at
/// once (a TTL of zero or less, a moment that had come).
///
/// An answer of 0 sends nothing: no such key, or a NX/XX/GT/LT condition
/// that did not hold, which leaves the key as it was even when the time asked
/// for would have deleted it (#270). `EXPIREAT` and `PEXPIREAT` were sent as
/// they came, a refused one included.
fn expire_feed(ctx: &Ctx<'_>, cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if cmd.len() < 3 {
        return Vec::new();
    }
    // Any bytes: a key that is not text is rewritten as any other is.
    let key = cmd[1];
    if parse_resp_integer(resp) != Some(1) {
        return Vec::new();
    }

    // Redis: a TTL of zero or less deletes the key.
    if integer_arg(cmd[2]).is_some_and(|ttl| ttl <= 0) {
        return vec![vec![b"DEL".to_vec(), cmd[1].to_vec()]];
    }

    // Answered 1 and left no time to live: the key is gone, and so it goes
    // to the readers of the stream. Sending nothing left it there for good.
    let Some(ms) = expiry_ms(ctx, key) else {
        return vec![vec![b"DEL".to_vec(), cmd[1].to_vec()]];
    };
    vec![vec![
        b"PEXPIREAT".to_vec(),
        cmd[1].to_vec(),
        ms.to_string().into_bytes(),
    ]]
}

fn incrbyfloat_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if cmd.len() != 3 {
        return Vec::new();
    }
    // A bulk string; or, if a RESP3 reply is ever a double (`,`), that.
    let val = match parse_bulk(resp) {
        Some((_, Some(val))) => val,
        _ => match resp
            .strip_prefix(b",")
            .and_then(|rest| rest.strip_suffix(b"\r\n"))
        {
            Some(val) => val.to_vec(),
            None => return Vec::new(),
        },
    };
    vec![vec![
        b"SET".to_vec(),
        cmd[1].to_vec(),
        val,
        b"KEEPTTL".to_vec(),
    ]]
}

/// `HINCRBYFLOAT key field by` as the value it left, as Redis 8.10 sends
/// it: `HSETEX key KEEPTTL FIELDS 1 field <value>`. Run again, the
/// increment would be added twice (an AOF replayed over a snapshot that
/// has it), and the field keeps whatever time to live it had.
fn hincrbyfloat_feed(cmd: &[&[u8]], resp: &[u8]) -> Vec<Vec<Vec<u8>>> {
    if cmd.len() != 4 {
        return Vec::new();
    }
    let Some((_, Some(val))) = parse_bulk(resp) else {
        return Vec::new();
    };
    vec![vec![
        b"HSETEX".to_vec(),
        cmd[1].to_vec(),
        b"KEEPTTL".to_vec(),
        b"FIELDS".to_vec(),
        b"1".to_vec(),
        cmd[2].to_vec(),
        val,
    ]]
}

fn parse_bulk(resp: &[u8]) -> Option<(usize, Option<Vec<u8>>)> {
    if resp.first()? != &b'$' {
        return None;
    }
    let line_end = resp.windows(2).position(|w| w == b"\r\n")?;
    let len_s = std::str::from_utf8(resp.get(1..line_end)?).ok()?;
    let n: isize = len_s.parse().ok()?;
    let header_end = line_end + 2;
    if n < 0 {
        return Some((header_end, None));
    }
    let n = usize::try_from(n).ok()?;
    let body_end = header_end.checked_add(n)?.checked_add(2)?;
    if body_end > resp.len() {
        return None;
    }
    Some((body_end, Some(resp[header_end..header_end + n].to_vec())))
}

/// An array of bulk strings, or a RESP3 set of them (`~`).
fn parse_array(resp: &[u8]) -> Option<(usize, Vec<Vec<u8>>)> {
    if !matches!(resp.first()?, b'*' | b'~') {
        return None;
    }
    let line_end = resp.windows(2).position(|w| w == b"\r\n")?;
    let count_s = std::str::from_utf8(resp.get(1..line_end)?).ok()?;
    let count: usize = count_s.parse().ok()?;
    let mut pos = line_end + 2;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let tail = resp.get(pos..)?;
        let (consumed, bulk) = parse_bulk(tail)?;
        pos += consumed;
        out.push(bulk?);
    }
    Some((pos, out))
}

fn parse_resp_integer(resp: &[u8]) -> Option<i64> {
    if resp.first()? != &b':' {
        return None;
    }
    let line_end = resp.windows(2).position(|w| w == b"\r\n")?;
    let s = std::str::from_utf8(resp.get(1..line_end)?).ok()?;
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::streams::parse_xadd_options;

    fn cmd(parts: &[&str]) -> Vec<Vec<u8>> {
        parts.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    fn refs(owned: &[Vec<u8>]) -> Vec<&[u8]> {
        owned.iter().map(|v| v.as_slice()).collect()
    }

    fn bulk(s: &str) -> Vec<u8> {
        format!("${}\r\n{}\r\n", s.len(), s).into_bytes()
    }

    /// The rewrite must replace the argument the executor consumed as the ID.
    /// XADD's ID is positional but its offset depends on the options given, so
    /// a hardcoded index would corrupt a `MAXLEN`/`NOMKSTREAM` command by
    /// overwriting an option value instead — silently, on the wire.
    #[test]
    fn xadd_id_index_matches_executor() {
        // (command, index the ID actually sits at)
        let cases: &[(&[&str], usize)] = &[
            (&["XADD", "k", "*", "f", "v"], 2),
            (&["XADD", "k", "NOMKSTREAM", "*", "f", "v"], 3),
            (&["XADD", "k", "MAXLEN", "5", "*", "f", "v"], 4),
            (&["XADD", "k", "MAXLEN", "~", "5", "*", "f", "v"], 5),
            (&["XADD", "k", "MAXLEN", "=", "5", "*", "f", "v"], 5),
            (
                &[
                    "XADD", "k", "MAXLEN", "~", "5", "LIMIT", "100", "*", "f", "v",
                ],
                7,
            ),
            (&["XADD", "k", "MINID", "~", "5-5", "*", "f", "v"], 5),
            (
                &[
                    "XADD",
                    "k",
                    "NOMKSTREAM",
                    "MAXLEN",
                    "=",
                    "10",
                    "123-4",
                    "f",
                    "v",
                ],
                6,
            ),
        ];
        for (parts, want) in cases {
            let owned = cmd(parts);
            let got = parse_xadd_options(&refs(&owned), true).id_index;
            assert_eq!(got, *want, "wrong ID index for {parts:?}");
            // And that index really is the ID-looking token.
            let tok = std::str::from_utf8(&owned[got]).unwrap();
            assert!(
                tok == "*" || tok.contains('-'),
                "index {got} of {parts:?} is {tok:?}, not an ID"
            );
        }
    }

    #[test]
    fn xadd_auto_id_is_rewritten_to_the_assigned_id() {
        let owned = cmd(&["XADD", "s", "*", "f", "v"]);
        let out = xadd_feed(&refs(&owned), &bulk("1786732884990-0"));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0][2], b"1786732884990-0".to_vec());
        // Everything else is untouched.
        assert_eq!(out[0][0], b"XADD".to_vec());
        assert_eq!(out[0][1], b"s".to_vec());
        assert_eq!(out[0][3], b"f".to_vec());
        assert_eq!(out[0][4], b"v".to_vec());
    }

    #[test]
    fn xadd_partial_auto_id_is_rewritten() {
        // `ms-*` auto-generates only the sequence, and is just as divergent.
        let owned = cmd(&["XADD", "s", "5-*", "f", "v"]);
        let out = xadd_feed(&refs(&owned), &bulk("5-3"));
        assert_eq!(out[0][2], b"5-3".to_vec());
    }

    #[test]
    fn xadd_rewrite_lands_after_options() {
        let owned = cmd(&["XADD", "s", "MAXLEN", "=", "5", "*", "f", "v"]);
        let out = xadd_feed(&refs(&owned), &bulk("7-0"));
        assert_eq!(out[0][5], b"7-0".to_vec());
        // The option value must NOT have been clobbered.
        assert_eq!(out[0][4], b"5".to_vec());
    }

    #[test]
    fn xadd_with_an_approximate_trim_is_sent_as_what_the_handler_recorded() {
        // How much `~` trimmed is the handler's to say: nothing is made up
        // from the command.
        let owned = cmd(&["XADD", "s", "MAXLEN", "~", "5", "*", "f", "v"]);
        effects_begin();
        effect(cmd(&["XADD", "s", "MAXLEN", "=", "3", "7-0", "f", "v"]));
        let out = xadd_feed(&refs(&owned), &bulk("7-0"));
        assert_eq!(
            out,
            vec![cmd(&["XADD", "s", "MAXLEN", "=", "3", "7-0", "f", "v"])]
        );
        assert!(xadd_feed(&refs(&owned), &bulk("7-0")).is_empty());
    }

    #[test]
    fn xadd_explicit_id_passes_through_unchanged() {
        let owned = cmd(&["XADD", "s", "5-5", "f", "v"]);
        let out = xadd_feed(&refs(&owned), &bulk("5-5"));
        assert_eq!(out[0], owned);
    }

    #[test]
    fn xadd_that_added_nothing_propagates_nothing() {
        // NOMKSTREAM against a missing key replies null: no entry, nothing to
        // replicate. Propagating verbatim here would create the stream on the
        // replica that the master declined to create.
        let owned = cmd(&["XADD", "s", "NOMKSTREAM", "*", "f", "v"]);
        assert!(xadd_feed(&refs(&owned), b"$-1\r\n").is_empty());
    }

    #[test]
    fn time_series_clock_timestamps_are_pinned() {
        let c = cmd(&["TS.ADD", "k", "*", "1.5", "LABELS", "a", "b"]);
        assert_eq!(
            ts_add_feed(&refs(&c), b":1700000000123\r\n"),
            vec![cmd(&[
                "TS.ADD",
                "k",
                "1700000000123",
                "1.5",
                "LABELS",
                "a",
                "b"
            ])]
        );
        let explicit = cmd(&["TS.ADD", "k", "5", "1.5"]);
        assert_eq!(
            ts_add_feed(&refs(&explicit), b":5\r\n"),
            vec![explicit.clone()]
        );
        // A time given is sent as the number it replied.
        for given in ["+5", "005", "+005"] {
            let c = cmd(&["TS.ADD", "k", given, "1.5"]);
            assert_eq!(
                ts_add_feed(&refs(&c), b":5\r\n"),
                vec![explicit.clone()],
                "{given}"
            );
        }

        let c = cmd(&["TS.MADD", "a", "*", "1", "b", "7", "2", "c", "*", "3"]);
        assert_eq!(
            ts_madd_feed(&refs(&c), b"*3\r\n:100\r\n:7\r\n:101\r\n"),
            vec![cmd(&[
                "TS.MADD", "a", "100", "1", "b", "7", "2", "c", "101", "3"
            ])]
        );

        let c = cmd(&["TS.INCRBY", "k", "2"]);
        assert_eq!(
            ts_incrby_feed(&refs(&c), b":42\r\n", false),
            vec![cmd(&["TS.INCRBY", "k", "2", "timestamp", "42"])]
        );
        let c = cmd(&["TS.DECRBY", "k", "2", "TIMESTAMP", "*", "RETENTION", "9"]);
        assert_eq!(
            ts_incrby_feed(&refs(&c), b":42\r\n", false),
            vec![cmd(&[
                "TS.DECRBY",
                "k",
                "2",
                "timestamp",
                "42",
                "TIMESTAMP",
                "42",
                "RETENTION",
                "9"
            ])]
        );
    }

    /// A sample `TS.MADD` refused is left out of what is sent; `*` is the
    /// time the master gave.
    /// A time above `i64::MAX`, replied as a negative number, is sent as
    /// the `u64` the series holds (#592).
    #[test]
    fn ts_feeds_send_times_above_i64_max_unsigned() {
        let max = u64::MAX.to_string();
        let c = cmd(&["TS.MADD", "a", &max, "1"]);
        assert_eq!(
            ts_madd_feed(&refs(&c), b"*1\r\n:-1\r\n"),
            vec![cmd(&["TS.MADD", "a", &max, "1"])]
        );
        let c = cmd(&["TS.INCRBY", "a", "1", "TIMESTAMP", &max]);
        assert_eq!(
            ts_incrby_feed(&refs(&c), b":-1\r\n", false),
            vec![cmd(&[
                "TS.INCRBY",
                "a",
                "1",
                "timestamp",
                &max,
                "TIMESTAMP",
                &max
            ])]
        );
    }

    /// A record of 1.2.0 ends `TIMESTAMP <time>` with the time as it was
    /// replied: one above `i64::MAX` as a negative number. Applied as
    /// 1.2.0's, it is logged again by a replica (its AOF, and its own
    /// replicas) as 1.2.0 wrote it, every word where it was, with the time
    /// at the end as the `u64` the series holds (#611).
    #[test]
    fn ts_incrby_feed_logs_a_1_2_0_record_as_1_2_0_wrote_it() {
        let max = u64::MAX.to_string();
        let c = cmd(&["TS.INCRBY", "a", "1", "TIMESTAMP", "-1"]);
        assert_eq!(
            ts_incrby_feed(&refs(&c), b":-1\r\n", true),
            vec![cmd(&["TS.INCRBY", "a", "1", "TIMESTAMP", &max])]
        );
        let c = cmd(&["TS.DECRBY", "a", "2", "TIMESTAMP", "-616"]);
        let at_616 = (-616_i64 as u64).to_string();
        assert_eq!(
            ts_incrby_feed(&refs(&c), b":-616\r\n", true),
            vec![cmd(&["TS.DECRBY", "a", "2", "TIMESTAMP", &at_616])]
        );
        for given in [
            &["TS.INCRBY", "c", "1", "TIMESTAMP", "1000"][..],
            &[
                "TS.INCRBY",
                "bad",
                "1",
                "RETENTION",
                "abc",
                "TIMESTAMP",
                "5",
            ],
            &["TS.INCRBY", "l", "1", "LABELS", "x", "TIMESTAMP", "50"],
            &["TS.DECRBY", "r", "1", "RETENTION", "10", "TIMESTAMP", "7"],
        ] {
            let c = cmd(given);
            let at = given[given.len() - 1];
            assert_eq!(
                ts_incrby_feed(&refs(&c), format!(":{at}\r\n").as_bytes(), true),
                vec![c.clone()],
                "{given:?}"
            );
        }
    }

    #[test]
    fn ts_madd_feed_leaves_out_refused_samples() {
        let c = cmd(&["TS.MADD", "a", "*", "1", "b", "*", "2", "c", "5", "3"]);
        let resp = b"*3\r\n-TSDB: Duplicate sample in BLOCK policy\r\n:101\r\n:5\r\n";
        assert_eq!(
            ts_madd_feed(&refs(&c), resp),
            vec![cmd(&["TS.MADD", "b", "101", "2", "c", "5", "3"])]
        );
        let c = cmd(&["TS.MADD", "a", "*", "1"]);
        assert!(ts_madd_feed(&refs(&c), b"*1\r\n-TSDB: the key does not exist\r\n").is_empty());
    }

    /// Each `TIMESTAMP` option the command read is given the time, where it
    /// is, and the time goes right after the value behind 1.2.1's mark. Not
    /// after a `LABELS` list, where a word left over from the list, which
    /// the command passed over, became a label with it on a replica. A
    /// label's value `TIMESTAMP` is not an option (#555).
    #[test]
    fn ts_incrby_feed_gives_the_time_without_moving_a_word() {
        let cases: &[(&[&str], &[&str])] = &[
            (
                &["TS.INCRBY", "k", "2", "LABELS", "a"],
                &["TS.INCRBY", "k", "2", "timestamp", "42", "LABELS", "a"],
            ),
            (
                &["TS.INCRBY", "k", "2", "LABELS", "a", "b", "c"],
                &[
                    "TS.INCRBY",
                    "k",
                    "2",
                    "timestamp",
                    "42",
                    "LABELS",
                    "a",
                    "b",
                    "c",
                ],
            ),
            (
                &["TS.INCRBY", "k", "2", "LABELS", "a", "b", "UNCOMPRESSED"],
                &[
                    "TS.INCRBY",
                    "k",
                    "2",
                    "timestamp",
                    "42",
                    "LABELS",
                    "a",
                    "b",
                    "UNCOMPRESSED",
                ],
            ),
            (
                &["TS.INCRBY", "k", "2", "LABELS", "a", "TIMESTAMP", "*"],
                &[
                    "TS.INCRBY",
                    "k",
                    "2",
                    "timestamp",
                    "42",
                    "LABELS",
                    "a",
                    "TIMESTAMP",
                    "*",
                ],
            ),
            (
                &[
                    "TS.INCRBY",
                    "k",
                    "2",
                    "TIMESTAMP",
                    "5",
                    "LABELS",
                    "a",
                    "b",
                    "TIMESTAMP",
                    "*",
                    "c",
                ],
                &[
                    "TS.INCRBY",
                    "k",
                    "2",
                    "timestamp",
                    "42",
                    "TIMESTAMP",
                    "42",
                    "LABELS",
                    "a",
                    "b",
                    "TIMESTAMP",
                    "42",
                    "c",
                ],
            ),
        ];
        for (given, sent) in cases {
            let c = cmd(given);
            assert_eq!(
                ts_incrby_feed(&refs(&c), b":42\r\n", false),
                vec![cmd(sent)],
                "{given:?}"
            );
        }
    }

    #[test]
    fn blocking_moves_propagate_as_their_non_blocking_forms() {
        let c = cmd(&[
            "BLMOVEM", "s", "d", "LEFT", "RIGHT", "5", "COUNT", "2", "OBO",
        ]);
        let moved = b"*1\r\n$1\r\na\r\n";
        assert_eq!(
            lmovem_feed("BLMOVEM", &refs(&c), moved),
            vec![cmd(&[
                "LMOVEM", "s", "d", "LEFT", "RIGHT", "COUNT", "2", "OBO"
            ])]
        );
        assert!(lmovem_feed("BLMOVEM", &refs(&c), b"*-1\r\n").is_empty());
        assert!(lmovem_feed("BLMOVEM", &refs(&c), b"*0\r\n").is_empty());

        let c = cmd(&["LMOVEM", "s", "d", "LEFT", "RIGHT"]);
        assert_eq!(lmovem_feed("LMOVEM", &refs(&c), moved), vec![c.clone()]);

        let c = cmd(&["BLMOVE", "s", "d", "LEFT", "RIGHT", "0"]);
        assert_eq!(
            blocking_move_feed(&refs(&c), &bulk("a"), "LMOVE", 5),
            vec![cmd(&["LMOVE", "s", "d", "LEFT", "RIGHT"])]
        );
        assert!(blocking_move_feed(&refs(&c), b"$-1\r\n", "LMOVE", 5).is_empty());

        let c = cmd(&["BRPOPLPUSH", "s", "d", "0"]);
        assert_eq!(
            blocking_move_feed(&refs(&c), &bulk("a"), "RPOPLPUSH", 3),
            vec![cmd(&["RPOPLPUSH", "s", "d"])]
        );
    }

    #[test]
    fn bzmove_propagates_as_the_zmove_that_served_it() {
        let moved = b"*1\r\n*2\r\n$1\r\na\r\n$1\r\n1\r\n";
        let c = cmd(&["BZMOVE", "s", "d", "MAX", "0"]);
        assert_eq!(
            bzmove_feed(&refs(&c), moved),
            vec![cmd(&["ZMOVE", "s", "d", "MAX"])]
        );
        let c = cmd(&["bzmove", "s", "d", "min", "1.5", "COUNT", "3"]);
        assert_eq!(
            bzmove_feed(&refs(&c), moved),
            vec![cmd(&["ZMOVE", "s", "d", "min", "COUNT", "3"])]
        );
        // Nothing moved: its time ran out, or it never waited.
        assert!(bzmove_feed(&refs(&c), b"*-1\r\n").is_empty());
        assert!(bzmove_feed(&refs(&c), b"_\r\n").is_empty());
        assert!(bzmove_feed(&refs(&c), b"*0\r\n").is_empty());
        assert!(bzmove_feed(&refs(&c), b"").is_empty());
    }

    #[test]
    fn blocking_pops_propagate_as_the_pop_they_made() {
        let c = cmd(&["BLPOP", "a", "b", "0"]);
        let popped = b"*2\r\n$1\r\nb\r\n$1\r\nx\r\n";
        assert_eq!(
            blocking_pop_feed("BLPOP", &refs(&c), popped),
            vec![cmd(&["LPOP", "b"])]
        );
        assert!(blocking_pop_feed("BLPOP", &refs(&c), b"*-1\r\n").is_empty());
        assert!(blocking_pop_feed("BLPOP", &refs(&c), b"_\r\n").is_empty());
        assert!(blocking_pop_feed("BLPOP", &refs(&c), b"").is_empty());

        let c = cmd(&["BRPOP", "a", "0"]);
        assert_eq!(
            blocking_pop_feed("BRPOP", &refs(&c), b"*2\r\n$1\r\na\r\n$1\r\nx\r\n"),
            vec![cmd(&["RPOP", "a"])]
        );

        let c = cmd(&["BZPOPMAX", "z1", "z2", "1.5"]);
        let popped = b"*3\r\n$2\r\nz2\r\n$1\r\nm\r\n$1\r\n3\r\n";
        assert_eq!(
            blocking_pop_feed("BZPOPMAX", &refs(&c), popped),
            vec![cmd(&["ZPOPMAX", "z2"])]
        );

        let c = cmd(&["BLMPOP", "0", "2", "a", "b", "right", "COUNT", "5"]);
        let popped = b"*2\r\n$1\r\nb\r\n*2\r\n$1\r\nx\r\n$1\r\ny\r\n";
        assert_eq!(
            blocking_pop_feed("BLMPOP", &refs(&c), popped),
            vec![cmd(&["RPOP", "b", "2"])]
        );

        let c = cmd(&["BZMPOP", "0", "1", "z", "MIN", "COUNT", "3"]);
        let popped = b"*2\r\n$1\r\nz\r\n*1\r\n*2\r\n$1\r\nm\r\n$1\r\n1\r\n";
        assert_eq!(
            blocking_pop_feed("BZMPOP", &refs(&c), popped),
            vec![cmd(&["ZPOPMIN", "z", "1"])]
        );
        assert!(blocking_pop_feed("BZMPOP", &refs(&c), b"*-1\r\n").is_empty());
    }

    #[test]
    fn spop_of_a_resp3_client_is_rewritten_too() {
        let owned = cmd(&["SPOP", "s", "2"]);
        let resp = b"~2\r\n$3\r\nm01\r\n$3\r\nm07\r\n";
        assert_eq!(
            spop_feed(&refs(&owned), resp),
            vec![cmd(&["SREM", "s", "m01", "m07"])]
        );
        assert!(spop_feed(&refs(&owned), b"~0\r\n").is_empty());
        assert!(spop_feed(&refs(&cmd(&["SPOP", "s"])), b"_\r\n").is_empty());
        assert_eq!(
            incrbyfloat_feed(&refs(&cmd(&["INCRBYFLOAT", "f", "1.5"])), b",2.5\r\n"),
            vec![cmd(&["SET", "f", "2.5", "KEEPTTL"])]
        );
    }

    #[test]
    fn hincrbyfloat_is_sent_as_the_value_it_left() {
        let owned = cmd(&["HINCRBYFLOAT", "h", "f", "1.5"]);
        assert_eq!(
            hincrbyfloat_feed(&refs(&owned), b"$3\r\n2.5\r\n"),
            vec![cmd(&["HSETEX", "h", "KEEPTTL", "FIELDS", "1", "f", "2.5"])]
        );
        assert!(hincrbyfloat_feed(&refs(&owned), b"-ERR x\r\n").is_empty());
    }

    #[test]
    fn spop_is_rewritten_to_srem_of_the_actual_members() {
        let owned = cmd(&["SPOP", "s", "2"]);
        let resp = b"*2\r\n$3\r\nm01\r\n$3\r\nm07\r\n";
        let out = spop_feed(&refs(&owned), resp);
        assert_eq!(
            out[0],
            vec![
                b"SREM".to_vec(),
                b"s".to_vec(),
                b"m01".to_vec(),
                b"m07".to_vec()
            ]
        );
    }

    #[test]
    fn spop_miss_propagates_nothing() {
        let owned = cmd(&["SPOP", "s"]);
        assert!(spop_feed(&refs(&owned), b"$-1\r\n").is_empty());
    }

    #[test]
    fn incrbyfloat_is_rewritten_to_an_absolute_set() {
        // Deterministic, but NOT idempotent: replaying the delta over a
        // snapshot that already contains it would double-apply.
        let owned = cmd(&["INCRBYFLOAT", "f", "1.1"]);
        let out = incrbyfloat_feed(&refs(&owned), &bulk("6.5"));
        assert_eq!(
            out[0],
            vec![
                b"SET".to_vec(),
                b"f".to_vec(),
                b"6.5".to_vec(),
                b"KEEPTTL".to_vec()
            ]
        );
    }

    /// `ctx` for the rewrites that read the store: an empty one, as
    /// `commands::blocking`'s tests make it.
    fn with_ctx(test: impl FnOnce(&Ctx<'_>)) {
        use crate::commands::ctx::NoopAofSender;
        use std::sync::Arc;
        let store = crate::store::new_store(1);
        let lastsave = Arc::new(parking_lot::RwLock::new(0i64));
        let (hub_tx, _hub_rx) = crate::replication::HubTx::channel();
        let config = Arc::new(crate::config::Config::default());
        let started_at = std::time::Instant::now();
        let index_store = crate::vector::new_index_store();
        let dict_store = crate::vector::new_dict_store();
        let wait_table = Arc::new(crate::wait_table::WaitTable::new());
        let ts_index = crate::store::new_ts_index();
        let pubsub = crate::pubsub::PubSubHub::new();
        let repl_state = Arc::new(crate::replication::ReplState::new_master());
        let acl_store = crate::acl::new_acl_store("");
        let acl_log = crate::acl::new_acl_log();
        let slowlog = crate::slowlog::new_slowlog(u64::MAX, 0);
        let latency = crate::latency::new_latency_tracker();
        let (compaction_tx, _compaction_rx) = crate::vector::new_compaction_channel();
        let cluster = Arc::new(crate::cluster::ClusterState::new_disabled());
        let client_registry = crate::client_registry::new_client_registry();
        let monitor_registry = crate::monitor::new_monitor_registry();
        let tracking_table = crate::tracking::new_tracking_table();
        let mut selected_db = 0usize;
        let ctx = Ctx {
            cmd: Vec::new(),
            store: &store,
            lastsave: &lastsave,
            selected_db: &mut selected_db,
            aof_tx: &NoopAofSender,
            aof_enabled: false,
            config: &config,
            started_at: &started_at,
            index_store: &index_store,
            dict_store: &dict_store,
            wait_table: &wait_table,
            ts_index: &ts_index,
            pubsub: &pubsub,
            hub_tx: &hub_tx,
            repl_state: &repl_state,
            watch_registry: &crate::watch::NoopWatchRegistry,
            client_id: 0,
            client_registry: &client_registry,
            resp: 2,
            acl_store: &acl_store,
            acl_log: &acl_log,
            slowlog: &slowlog,
            latency: &latency,
            compaction_tx: &compaction_tx,
            cluster: &cluster,
            bypass_cluster_check: false,
            apply_replication: false,
            skip_write_side_effects: false,
            peer_addr: "127.0.0.1:1",
            peer_ipv6: false,
            monitor_registry: &monitor_registry,
            authenticated_user: "default",
            tracking_table: &tracking_table,
            blocking: None,
        };
        test(&ctx);
    }

    /// What `sent_as_it_came` says goes out as it came does: no rewrite.
    #[test]
    fn the_writes_sent_as_they_came_are_not_rewritten() {
        let cases: &[&[&str]] = &[
            &["SET", "k", "v"],
            &["INCR", "n"],
            &["DECR", "n"],
            &["INCRBY", "n", "5"],
            &["DECRBY", "n", "5"],
            &["APPEND", "s", "x"],
            &["MSET", "a", "1", "b", "2"],
            &["HSET", "h", "f", "v"],
            &["LPUSH", "l", "x"],
            &["RPUSH", "l", "x"],
            &["SADD", "s2", "x"],
            &["ZADD", "z", "1", "x"],
        ];
        with_ctx(|ctx| {
            for case in cases {
                let owned = cmd(case);
                let args = refs(&owned);
                assert!(sent_as_it_came(case[0], &args), "{case:?}");
                let feeds = commands_for_propagation(ctx, case[0], &args, b":1\r\n");
                assert_eq!(feeds, vec![owned.clone()], "{case:?}");
            }
            // With an option a SET may be rewritten, and is not taken as sent
            // as it came.
            for case in [
                &["SET", "k", "v", "EX", "10"][..],
                &["SET", "k", "v", "GET"],
            ] {
                assert!(!sent_as_it_came(case[0], &refs(&cmd(case))), "{case:?}");
            }
            assert!(!sent_as_it_came(
                "EXPIRE",
                &refs(&cmd(&["EXPIRE", "k", "1"]))
            ));
        });
    }

    /// `propagation_count` (which knows SET, SETEX, PSETEX, the EXPIRE family
    /// and SORT without building their feeds, #901) gives what
    /// `commands_for_propagation` builds, for every reply, arity, case and
    /// option of those commands.
    #[test]
    fn propagation_count_is_the_number_of_commands_built() {
        let mut commands: Vec<Vec<String>> = Vec::new();
        let names = |name: &str| {
            let mixed: String = name
                .chars()
                .enumerate()
                .map(|(i, c)| {
                    if i % 2 == 0 {
                        c.to_ascii_lowercase()
                    } else {
                        c
                    }
                })
                .collect();
            vec![name.to_string(), name.to_ascii_lowercase(), mixed]
        };
        let times = [
            vec![],
            vec!["EX", "10"],
            vec!["PX", "10000"],
            vec!["EXAT", "4102444800"],
            vec!["PXAT", "4102444800000"],
            vec!["KEEPTTL"],
            vec!["EX", "0"],
            vec!["EX", "-5"],
            vec!["EX", "x"],
            vec!["EX", "10", "PX", "20"],
        ];
        let conditions = [
            vec![],
            vec!["NX"],
            vec!["XX"],
            vec!["IFEQ", "v"],
            vec!["IFNE", "EX"],
        ];
        for name in names("SET") {
            for time in &times {
                for condition in &conditions {
                    for get in [false, true] {
                        let mut c = vec![name.clone(), "k".into(), "v".into()];
                        c.extend(condition.iter().map(|s| s.to_string()));
                        if get {
                            c.push("GET".into());
                        }
                        c.extend(time.iter().map(|s| s.to_string()));
                        commands.push(c);
                    }
                }
            }
            commands.push(vec![name.clone()]);
            commands.push(vec![name.clone(), "k".into()]);
        }
        for name in names("SETEX").into_iter().chain(names("PSETEX")) {
            for ttl in ["10", "0", "-1", "x"] {
                commands.push(vec![name.clone(), "k".into(), ttl.into(), "v".into()]);
            }
            commands.push(vec![name.clone(), "k".into(), "10".into()]);
            commands.push(vec![
                name.clone(),
                "k".into(),
                "10".into(),
                "v".into(),
                "extra".into(),
            ]);
            commands.push(vec![name.clone()]);
        }
        for family in ["EXPIRE", "PEXPIRE", "EXPIREAT", "PEXPIREAT"] {
            for name in names(family) {
                for ttl in ["10", "0", "-5", "4102444800", "x"] {
                    commands.push(vec![name.clone(), "k".into(), ttl.into()]);
                    for option in ["NX", "XX", "GT", "LT"] {
                        commands.push(vec![name.clone(), "k".into(), ttl.into(), option.into()]);
                    }
                }
                commands.push(vec![name.clone(), "k".into()]);
                commands.push(vec![name.clone()]);
            }
        }
        let replies: [&[u8]; 6] = [
            b":0
", b":1
", b"+OK
", b"$-1
", b"$1
v
", b"-ERR x
",
        ];
        for sort in [
            &["SORT"][..],
            &["SORT", "l"],
            &["SORT", "l", "STORE"],
            &["SORT", "l", "STORE", "l"],
            &["SORT", "l", "BY", "nosort", "STORE", "stored"],
            &["SORT", "l", "BY", "w_*", "STORE", "nothing"],
            &["SORT", "l", "GET", "STORE", "LIMIT", "0", "STORE"],
        ] {
            commands.push(sort.iter().map(|arg| arg.to_string()).collect());
        }
        with_ctx(|ctx| {
            for key in ["l", "stored"] {
                let list: crate::types::ListValues = [&b"b"[..], b"a"].into_iter().collect();
                crate::store::get_shard(&ctx.store[0], key.as_bytes())
                    .write()
                    .insert_expiring(
                        key.as_bytes(),
                        crate::types::KiviDBValue::List(std::sync::Arc::new(
                            parking_lot::RwLock::new(list),
                        )),
                        None,
                    );
            }
            for c in &commands {
                let parts: Vec<&[u8]> = c.iter().map(|s| s.as_bytes()).collect();
                for resp in replies {
                    assert_eq!(
                        propagation_count(ctx, &c[0], &parts, resp),
                        commands_for_propagation(ctx, &c[0], &parts, resp).len(),
                        "{c:?} answered {}",
                        String::from_utf8_lossy(resp)
                    );
                }
            }
        });
        assert!(commands.len() > 400, "{}", commands.len());
    }
}
