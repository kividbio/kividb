// src/commands/bless.rs
//
// `BLESS` (Redis 8.12): keys kept out of eviction.
//
//     BLESS SET key NO-EVICT       keep the key out of eviction: 1, or 0 if it was
//     BLESS CLEAR key NO-EVICT     let it be evicted again: 1, or 0 if it could be
//     BLESS GET key                [] or [NO-EVICT]
//     BLESS SCAN cursor NO-EVICT [COUNT count]
//
// The mark is a bit of the key's entry (`store::Entry::blessed`), which
// eviction reads as it samples; each shard keeps the names of its marked
// keys too, ordered as `SCAN` goes through the keyspace, for `BLESS SCAN`
// and `INFO`'s `blessed_keys`. It goes with the entry: a value written over
// keeps it, a key deleted, expired or made again does not have it, `MOVE`
// and `SWAPDB` carry it, `RENAME` and `COPY` give the destination the
// source's. Replicas and the AOF get `BLESS SET` and `BLESS CLEAR` as sent,
// when they changed something; a snapshot writes it before the key's type
// (`snapshot::TAG_BLESSED`).

use crate::commands::ctx::Ctx;
use crate::commands::helpers::{delete_key_if_expired, is_expired, lazy_expire_on_read};
use crate::keyspace_events::{KS_GENERIC, notify};
use crate::resp::write::*;
use crate::store;
use crate::{read_lock, write_lock};

/// The one flag there is.
const NO_EVICT: &[u8] = b"NO-EVICT";

/// How many keys of the index a `BLESS SCAN` without `COUNT` looks at, as
/// Redis's.
const DEFAULT_COUNT: usize = 1024;

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    if name != "BLESS" {
        return None;
    }
    let Some(&sub) = ctx.cmd.get(1) else {
        return Some(resp_error(
            "ERR wrong number of arguments for 'bless' command",
        ));
    };
    Some(if sub.eq_ignore_ascii_case(b"SET") {
        set(ctx, true)
    } else if sub.eq_ignore_ascii_case(b"CLEAR") {
        set(ctx, false)
    } else if sub.eq_ignore_ascii_case(b"GET") {
        get(ctx)
    } else if sub.eq_ignore_ascii_case(b"SCAN") {
        scan(ctx)
    } else {
        resp_error(&format!(
            "ERR unknown subcommand '{}'. Try BLESS HELP.",
            String::from_utf8_lossy(sub)
        ))
    })
}

/// Whether `cmd` is a `BLESS` that may change a key: `SET` and `CLEAR`.
/// What replicas, the AOF, read-only replicas and read-only scripts go by.
#[inline]
pub fn is_write(cmd: &[&[u8]]) -> bool {
    cmd.get(1)
        .is_some_and(|sub| sub.eq_ignore_ascii_case(b"SET") || sub.eq_ignore_ascii_case(b"CLEAR"))
}

/// `BLESS SET` (`on`) and `BLESS CLEAR`.
fn set(ctx: &mut Ctx, on: bool) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() != 4 {
        return resp_error(if on {
            "ERR wrong number of arguments for 'bless|set' command"
        } else {
            "ERR wrong number of arguments for 'bless|clear' command"
        });
    }
    // `BLESS SET` is refused over the memory limit when no room could be
    // made, as Redis's `denyoom` refuses it, before its arguments are
    // looked at; `BLESS CLEAR` runs.
    if on && crate::eviction::bless_set_refused(ctx) {
        return resp_error("OOM command not allowed when used memory > 'maxmemory'.");
    }
    // The flag before the key, as Redis checks them.
    if !cmd[3].eq_ignore_ascii_case(NO_EVICT) {
        return resp_error("ERR syntax error");
    }
    let key = cmd[2];
    let db = *ctx.selected_db;
    if is_expired(ctx.store, db, key) {
        delete_key_if_expired(ctx.store, db, key);
    }
    let changed = write_lock!(store::get_shard(&ctx.store[db], key)).set_blessed(key, on);
    match changed {
        None => resp_error("ERR no such key"),
        Some(false) => resp_integer(0),
        Some(true) => {
            notify(
                ctx.pubsub,
                db,
                KS_GENERIC,
                if on { "bless" } else { "unbless" },
                key,
            );
            resp_integer(1)
        }
    }
}

/// `BLESS GET key`: the key's flags. A look at the key, not a use of it.
fn get(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments for 'bless|get' command");
    }
    let key = cmd[2];
    let db = *ctx.selected_db;
    let gone = lazy_expire_on_read(ctx.store, db, key);
    let blessed = if gone {
        None
    } else {
        read_lock!(store::get_shard(&ctx.store[db], key)).is_blessed(key)
    };
    match blessed {
        None => {
            crate::stats::record_miss();
            resp_error("ERR no such key")
        }
        Some(blessed) => {
            crate::stats::record_hit();
            if blessed {
                resp_array(vec![resp_bulk(NO_EVICT)])
            } else {
                resp_array(vec![])
            }
        }
    }
}

/// `BLESS SCAN cursor NO-EVICT [COUNT count]`: the marked keys of the
/// selected database, a page at a time.
///
/// The cursor is `SCAN`'s: the shard, and the position to go on from in it
/// (`ShardMap::scan_blessed`). `COUNT` is how many marked keys to look at,
/// those past their time too, which are not returned; a position is never
/// split between two pages, so a page can have a few more.
fn scan(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 4 {
        return resp_error("ERR wrong number of arguments for 'bless|scan' command");
    }
    let cursor = match crate::commands::helpers::scan_cursor(cmd, 2) {
        Ok(cursor) => cursor,
        Err(refused) => return refused,
    };
    if !cmd[3].eq_ignore_ascii_case(NO_EVICT) {
        return resp_error("ERR syntax error");
    }
    let count = match cmd.len() {
        4 => DEFAULT_COUNT,
        6 if cmd[4].eq_ignore_ascii_case(b"COUNT") => {
            match crate::commands::login::strict_integer(cmd[5]) {
                None => return resp_error("ERR value is not an integer or out of range"),
                Some(n) if n < 1 => {
                    return resp_error(
                        "ERR value is out of range, value must between 1 and 9223372036854775807",
                    );
                }
                Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
            }
        }
        _ => return resp_error("ERR syntax error"),
    };

    const POSITION_BITS: u32 = store::SCAN_POSITIONS.trailing_zeros();
    let db_index = *ctx.selected_db;
    let db = &ctx.store[db_index];
    let shards = db.len() as u64;
    let mut shard = cursor >> POSITION_BITS;
    let mut position = cursor & (store::SCAN_POSITIONS - 1);
    let mut found = Vec::new();
    let mut returned = 0usize;
    let mut looked_at = 0usize;
    let mut past: Vec<store::Key> = Vec::new();
    let mut next_cursor = 0u64;
    // In a cluster, only the keys of the slots this node serves, as Redis
    // returns them: read off the slot table before any shard is locked.
    let served = ctx
        .cluster
        .enabled
        .then(|| crate::cluster::search::served_slots(ctx.cluster));
    while shard < shards {
        let map = read_lock!(db[shard as usize]);
        let want = count.saturating_sub(looked_at).max(1);
        let next = map.scan_blessed(position, want, |key, is_past| {
            looked_at += 1;
            if served
                .as_deref()
                .is_some_and(|served| !crate::cluster::search::in_served(served, key))
            {
                return;
            }
            if is_past {
                past.push(store::Key::new(key));
            } else {
                write_bulk(&mut found, key);
                returned += 1;
            }
        });
        drop(map);
        if next != 0 {
            next_cursor = (shard << POSITION_BITS) | next;
            break;
        }
        shard += 1;
        position = 0;
        if looked_at >= count {
            if shard < shards {
                next_cursor = shard << POSITION_BITS;
            }
            break;
        }
    }
    // A key past its time is not returned, and goes, as a read of it would
    // have it go.
    for key in &past {
        lazy_expire_on_read(ctx.store, db_index, key);
    }

    let cursor = next_cursor.to_string();
    let mut reply = Vec::with_capacity(found.len() + 32);
    reply.extend_from_slice(b"*2\r\n");
    write_bulk(&mut reply, cursor.as_bytes());
    reply.push(b'*');
    reply.extend_from_slice(returned.to_string().as_bytes());
    reply.extend_from_slice(b"\r\n");
    reply.extend_from_slice(&found);
    reply
}

/// How many keys are kept out of eviction, in every database: `INFO`'s
/// `blessed_keys`, as Redis counts them.
pub fn blessed_keys(store: &store::Store) -> u64 {
    store
        .iter()
        .flat_map(|db| db.iter())
        .map(|shard| read_lock!(shard).blessed_len() as u64)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::is_write;

    #[test]
    fn set_and_clear_write_get_and_scan_read() {
        assert!(is_write(&[b"BLESS", b"SET", b"k", b"NO-EVICT"]));
        assert!(is_write(&[b"bless", b"clear", b"k", b"no-evict"]));
        assert!(!is_write(&[b"BLESS", b"GET", b"k"]));
        assert!(!is_write(&[b"BLESS", b"SCAN", b"0", b"NO-EVICT"]));
        assert!(!is_write(&[b"BLESS"]));
        assert!(!is_write(&[b"BLESS", b"HELP"]));
    }
}
