//! `DEBUG` subcommands used by Redis integration tests (external clients).

use crate::commands::ctx::Ctx;
use crate::commands::handler::{client_connection_resp, effective_resp_for_reply};
use crate::resp::write::*;

fn parse_sleep_seconds(raw: &[u8]) -> Option<f64> {
    std::str::from_utf8(raw).ok()?.parse().ok()
}

/// Redis's refusal while `enable-debug-command` does not allow the client.
pub(crate) const NOT_ALLOWED: &str = "ERR DEBUG command not allowed. If the \
    enable-debug-command option is set to \"local\", you can run it from a local connection, \
    otherwise you need to set this option in the configuration file, and then restart the \
    server.";

/// `DEBUG ...` — protocol helpers and sleep match Redis `debug.c` for scripting tests.
pub fn handle(ctx: &mut Ctx) -> Option<Vec<u8>> {
    // After the ACL check, which runs before any command is dispatched.
    if !ctx.config.enable_debug_command.allows(ctx.peer_addr) {
        return Some(resp_error(NOT_ALLOWED));
    }
    if ctx.cmd.len() < 2 {
        return Some(resp_error(
            "ERR wrong number of arguments for 'debug' command",
        ));
    }
    let sub = String::from_utf8_lossy(ctx.cmd[1]).to_ascii_lowercase();
    match sub.as_str() {
        "sleep" if ctx.cmd.len() == 3 => {
            let Some(secs) = parse_sleep_seconds(ctx.cmd[2]) else {
                return Some(resp_error("ERR value is not a valid float"));
            };
            // Negative, infinite or not a number: not a length of time.
            let Ok(duration) = std::time::Duration::try_from_secs_f64(secs) else {
                return Some(resp_error("ERR value is out of range"));
            };
            std::thread::sleep(duration);
            Some(resp_simple("OK"))
        }
        "protocol" => {
            if ctx.cmd.len() != 3 {
                return Some(resp_error("ERR wrong number of arguments"));
            }
            let kind = std::str::from_utf8(ctx.cmd[2]).ok()?.to_ascii_lowercase();
            let conn_resp = client_connection_resp(ctx);
            let eff = effective_resp_for_reply(ctx);
            Some(debug_protocol_reply(conn_resp, eff, &kind))
        }
        "object" if ctx.cmd.len() == 3 => Some(object(ctx)),
        "populate" => Some(populate(ctx)),
        "digest-value" => Some(digest_value(ctx)),
        "set-active-expire" if ctx.cmd.len() == 3 => {
            crate::expiry::set_active(atoi(ctx.cmd[2]) != 0);
            Some(resp_simple("OK"))
        }
        "pause-cron" if ctx.cmd.len() == 3 => {
            crate::expiry::set_cron_paused(atoi(ctx.cmd[2]) != 0);
            Some(resp_simple("OK"))
        }
        "log" if ctx.cmd.len() == 3 => {
            crate::log_warn!("DEBUG LOG: {}", String::from_utf8_lossy(ctx.cmd[2]));
            Some(resp_simple("OK"))
        }
        "set-disable-deny-scripts" => Some(resp_simple("OK")),
        #[cfg(debug_assertions)]
        "tier" => Some(tier(ctx)),
        "help" => Some(help()),
        _ => {
            let name = &ctx.cmd[1][..ctx.cmd[1].len().min(128)];
            Some(resp_error(&format!(
                "ERR unknown subcommand or wrong number of arguments for '{}'. Try DEBUG HELP.",
                String::from_utf8_lossy(name)
            )))
        }
    }
}

/// `DEBUG TIER DEMOTE key [key ...]`: how many of the keys' values went to
/// disk. `DEBUG TIER PROMOTED`: how many came back since the server started.
/// `DEBUG TIER RECORDS`: how many are there. In debug builds, for tests.
#[cfg(debug_assertions)]
fn tier(ctx: &mut Ctx) -> Vec<u8> {
    use crate::tier::SegmentStore as _;
    match ctx
        .cmd
        .get(2)
        .map(|sub| sub.to_ascii_uppercase())
        .as_deref()
    {
        Some(b"DEMOTE") => {
            use crate::cpus::ScopeExt as _;
            // Side by side: on files each waits for a sync, which they share then.
            const AT_ONCE: usize = 32;
            let (store, db, keys) = (ctx.store, *ctx.selected_db, &ctx.cmd[3..]);
            let some = |keys: &[&[u8]]| -> std::io::Result<i64> {
                let mut went = 0;
                for key in keys {
                    went += crate::store::promote::demote_for_test(store, db, key)? as i64;
                }
                Ok(went)
            };
            let went: std::io::Result<i64> = std::thread::scope(|scope| {
                let parts = keys.chunks(keys.len().div_ceil(AT_ONCE).max(1));
                let parts: Vec<_> = parts
                    .map(|part| scope.spawn_released(move || some(part)))
                    .collect();
                parts.into_iter().map(|part| part.join().unwrap()).sum()
            });
            match went {
                Ok(went) => resp_integer(went),
                Err(e) => resp_error(&format!("ERR {e}")),
            }
        }
        // How long a read takes from now on.
        Some(b"SLOW") if ctx.cmd.len() == 4 => {
            if let Some(store) = crate::tier::store() {
                store.faults.read_in(atoi(ctx.cmd[3]).max(0) as u64);
            }
            resp_simple("OK")
        }
        // How much longer a sync takes from now on.
        Some(b"SYNC") if ctx.cmd.len() == 4 => {
            if let Some(store) = crate::tier::store() {
                store.faults.sync_in(atoi(ctx.cmd[3]).max(0) as u64);
            }
            resp_simple("OK")
        }
        // Have values go to disk by themselves while memory use is above so
        // many bytes: `0` for all of them, `-1` for none.
        Some(b"KEEP") if ctx.cmd.len() == 4 => {
            crate::store::promote::open_for_test();
            let bytes = usize::try_from(atoi(ctx.cmd[3])).unwrap_or(usize::MAX);
            crate::store::demote::keep(ctx.store, bytes);
            resp_simple("OK")
        }
        Some(b"DEMOTED") => resp_integer(crate::store::demote::demoted() as i64),
        Some(b"BUSY") => resp_integer(crate::store::demote::busy() as i64),
        Some(b"CLEAN") => resp_integer(crate::store::clean::count() as i64),
        Some(b"UNWRITTEN") => resp_integer(crate::store::demote::unwritten() as i64),
        Some(b"LEFT") => resp_integer(crate::store::demote::left() as i64),
        // How many of the reads to come fail.
        Some(b"FAIL") if ctx.cmd.len() == 4 => {
            if let Some(store) = crate::tier::store() {
                store.faults.fail(atoi(ctx.cmd[3]).max(0) as u64);
            }
            resp_simple("OK")
        }
        // How many of the reads to come are refused.
        Some(b"REFUSE") if ctx.cmd.len() == 4 => {
            if let Some(store) = crate::tier::store() {
                store.faults.refuse(atoi(ctx.cmd[3]).max(0) as u64);
            }
            resp_simple("OK")
        }
        // The most reads that were under way at once.
        Some(b"MOST") => resp_integer(
            crate::tier::store().map_or(0, |store| store.faults.most_under_way() as i64),
        ),
        Some(b"READS") => {
            resp_integer(crate::tier::store().map_or(0, |store| store.faults.reads() as i64))
        }
        Some(b"PROMOTED") => resp_integer(crate::store::promote::promoted() as i64),
        Some(b"RECORDS") => {
            // Those that keys name, and not those kept for values read back.
            let kept = crate::store::clean::count() as i64;
            resp_integer(
                crate::tier::store().map_or(0, |store| store.stats().records as i64) - kept,
            )
        }
        _ => resp_error("ERR DEBUG TIER DEMOTE key [key ...] | PROMOTED | RECORDS"),
    }
}

fn help() -> Vec<u8> {
    resp_array(
        [
            "DEBUG <subcommand> [<arg> [value] [opt] ...]. Subcommands are:",
            "DIGEST-VALUE <key> [<key> ...]",
            "    A digest of each key's value, or 40 zeros for a key that is not there.",
            "LOG <message>",
            "    Write <message> to the server log.",
            "OBJECT <key>",
            "    What is known of the key's value: its encoding, length and last use.",
            "PAUSE-CRON <0|1>",
            "    Pause or resume the background expiry, keys and hash fields.",
            "POPULATE <count> [<prefix>] [<size>]",
            "    Make <count> string keys, <prefix>:0 onwards (key:0 without a prefix).",
            "PROTOCOL <type>",
            "    Reply with a value of the given RESP type.",
            "SET-ACTIVE-EXPIRE <0|1>",
            "    Turn the background expiry of keys off or on. Keys still expire when read.",
            "SET-DISABLE-DENY-SCRIPTS <0|1>",
            "    Accepted for the Redis test suite; changes nothing.",
            "SLEEP <seconds>",
            "    Block this connection's worker thread for <seconds>.",
            "HELP",
            "    Print this help.",
        ]
        .iter()
        .map(|line| resp_simple(line))
        .collect(),
    )
}

/// The part of a `DUMP` payload around the value: its 1-byte type, and the
/// 2-byte version and 8-byte CRC after it. Time series and vector sets are
/// dumped as a one-entry KDB image instead, so for them `serializedlength`
/// includes that image's header too.
const DUMP_FRAME: usize = 1 + 2 + 8;

/// C's `atoi`, as Redis reads these flags: leading spaces, an optional sign,
/// then digits up to the first byte that isn't one; 0 if there are none.
fn atoi(arg: &[u8]) -> i64 {
    let text = String::from_utf8_lossy(arg);
    let text = text.trim_start();
    let digits = text
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+'))))
        .map_or(text.len(), |(i, _)| i);
    text[..digits].parse().unwrap_or(0)
}

fn object(ctx: &mut Ctx) -> Vec<u8> {
    let key: &[u8] = ctx.cmd[2];
    let db = &ctx.store[*ctx.selected_db];
    let map = crate::read_lock!(crate::store::get_shard(db, key));
    let Some((value, _)) = map.peek_expiring(key) else {
        return resp_error("ERR no such key");
    };
    if let crate::store::ValueRef::OnDisk(disk) = value {
        // Read back first; the answer is not sent.
        disk.want();
        return resp_null_bulk();
    }
    let encoding = crate::commands::generics::encoding_of(value);
    let word = map.access(key).unwrap_or(0);
    let value = value.to_value();
    drop(map);
    let length = crate::snapshot::dump_payload(&value)
        .map_or(0, |dump| dump.len().saturating_sub(DUMP_FRAME));
    let idle = if crate::eviction::recording() && !crate::eviction::policy().is_lfu() {
        crate::eviction::idle_seconds(word)
    } else {
        0
    };
    resp_bulk_str(&format!(
        "Value at:0x0 refcount:1 encoding:{encoding} serializedlength:{length} lru:{} lru_seconds_idle:{idle}",
        crate::eviction::lru_bits(word)
    ))
}

/// `DEBUG DIGEST-VALUE key [key ...]`, as Redis: for each key, a digest of
/// its value in 40 hex digits (`replication::digest::value_hex`), or 40
/// zeros for a key that is not there. It answered `OK`, and `redis-cli
/// --cluster fix`, which compares the two copies of a key it finds on two
/// nodes with it, failed an assertion and stopped half-way (#295).
fn digest_value(ctx: &mut Ctx) -> Vec<u8> {
    const MISSING: &str = "0000000000000000000000000000000000000000";
    let db = *ctx.selected_db;
    let digests = ctx.cmd[2..]
        .iter()
        .map(|key| {
            // Any bytes: a key that was not UTF-8 read as missing.
            let hex = {
                let shard = crate::store::get_shard(&ctx.store[db], *key);
                let map = crate::read_lock!(shard);
                map.get(*key).map(crate::replication::digest::value_hex)
            };
            match hex {
                Some(Ok(hex)) => resp_bulk_str(&hex),
                None => resp_bulk_str(MISSING),
                // On disk: read back first; this answer is not sent.
                Some(Err(e)) => resp_error(&format!("ERR {e}")),
            }
        })
        .collect();
    resp_array(digests)
}

/// `DEBUG POPULATE count [prefix] [size]`, as Redis: `count` string keys,
/// `prefix:0` onwards (`key:0` without a prefix), each holding `value:N`,
/// cut or padded with zero bytes to `size` when one is given. A key that is
/// there already is left as it is. It replied `OK` and made nothing, so a
/// tool or test that loads data this way believed it had (#173).
fn populate(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if !(3..=5).contains(&cmd.len()) {
        return resp_error("ERR wrong number of arguments for 'debug|populate' command");
    }
    let number = |arg: &[u8]| std::str::from_utf8(arg).ok()?.parse::<i64>().ok();
    let Some(count) = number(cmd[2]) else {
        return resp_error("ERR value is not an integer or out of range");
    };
    if count < 0 {
        return resp_error("ERR value is out of range, must be positive");
    }
    // Any bytes, as in Redis.
    let prefix: &[u8] = cmd.get(3).copied().unwrap_or(b"key");
    let size = match cmd.get(4).map(|arg| number(arg)) {
        None => 0,
        Some(Some(size)) if size >= 0 => size as usize,
        Some(_) => return resp_error("ERR value is not an integer or out of range"),
    };
    let db = &ctx.store[*ctx.selected_db];
    for i in 0..count as u64 {
        let key = [prefix, b":", i.to_string().as_bytes()].concat();
        let mut value = format!("value:{i}").into_bytes();
        if size > 0 {
            value.resize(size, 0);
        }
        let shard = crate::store::get_shard(db, &key);
        let mut map = crate::write_lock!(shard);
        if !map.contains_key(&key) {
            map.insert_str(&key, &value[..]);
        }
    }
    resp_simple("OK")
}

fn debug_protocol_reply(conn_resp: u8, effective_resp: u8, kind: &str) -> Vec<u8> {
    let use_r3 = conn_resp >= 3 && effective_resp >= 3;
    match kind {
        "string" => resp_bulk_str("Hello World"),
        "integer" => resp_integer(12345),
        "double" => {
            if use_r3 {
                #[allow(clippy::approx_constant)]
                resp_double_resp3(3.141)
            } else {
                #[allow(clippy::approx_constant)]
                resp_double_bulk(3.141)
            }
        }
        "bignum" => {
            let s = "1234567999999999999999999999999999999";
            if use_r3 {
                resp_bignum_resp3(s)
            } else {
                resp_bulk_str(s)
            }
        }
        "null" => {
            if conn_resp >= 3 && effective_resp >= 3 {
                resp_null_resp3()
            } else {
                resp_null_bulk()
            }
        }
        "array" => resp_array(vec![resp_integer(0), resp_integer(1), resp_integer(2)]),
        "set" => {
            if use_r3 {
                resp_set_resp3(vec![resp_integer(0), resp_integer(1), resp_integer(2)])
            } else {
                resp_array(vec![resp_integer(0), resp_integer(1), resp_integer(2)])
            }
        }
        "map" => {
            if use_r3 {
                resp_map(vec![
                    resp_integer(0),
                    resp_bool_resp3(false),
                    resp_integer(1),
                    resp_bool_resp3(true),
                    resp_integer(2),
                    resp_bool_resp3(false),
                ])
            } else {
                resp_array(vec![
                    resp_integer(0),
                    resp_bool_resp2(false),
                    resp_integer(1),
                    resp_bool_resp2(true),
                    resp_integer(2),
                    resp_bool_resp2(false),
                ])
            }
        }
        "attrib" => {
            if use_r3 {
                let mut out = Vec::new();
                out.extend_from_slice(b"|1\r\n");
                out.extend_from_slice(&resp_bulk_str("key-popularity"));
                out.extend_from_slice(&resp_array(vec![
                    resp_bulk_str("key:123"),
                    resp_integer(90),
                ]));
                out.extend_from_slice(&resp_bulk_str("Some real reply following the attribute"));
                out
            } else {
                resp_bulk_str("Some real reply following the attribute")
            }
        }
        "push" => {
            if conn_resp < 3 {
                return resp_error("RESP2 is not supported by this command");
            }
            let mut out = Vec::new();
            out.extend_from_slice(b">2\r\n");
            out.extend_from_slice(&resp_bulk_str("server-cpu-usage"));
            out.extend_from_slice(&resp_integer(42));
            out.extend_from_slice(&resp_bulk_str("Some real reply following the push reply"));
            out
        }
        "verbatim" => {
            if use_r3 {
                resp_verbatim_resp3("txt", "This is a verbatim\nstring")
            } else {
                resp_bulk_str("This is a verbatim\nstring")
            }
        }
        "true" => {
            if use_r3 {
                resp_bool_resp3(true)
            } else {
                resp_integer(1)
            }
        }
        "false" => {
            if use_r3 {
                resp_bool_resp3(false)
            } else {
                resp_integer(0)
            }
        }
        _ => resp_error(
            "Wrong protocol type name. Please use one of the following: string|integer|double|bignum|null|array|set|map|attrib|push|verbatim|true|false",
        ),
    }
}

fn resp_bool_resp2(b: bool) -> Vec<u8> {
    resp_integer(if b { 1 } else { 0 })
}
