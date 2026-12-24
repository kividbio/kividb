#![allow(clippy::disallowed_methods)]
// tests/lua_scripting.rs
// Requires --features lua. Skipped entirely when built without it.
// Run with: cargo test --features lua --test lua_scripting
#![cfg(feature = "lua")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

/// Lua function/script state is process-global; integration tests must not run in parallel.
static LUA_SCRIPTING_SERIAL: Mutex<()> = Mutex::new(());

// ── Minimal RESP client (same pattern as other test files) ────────────────────

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let stream = (0..20)
            .find_map(|_| {
                thread::sleep(Duration::from_millis(50));
                TcpStream::connect(("127.0.0.1", port)).ok()
            })
            .expect("could not connect to test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    fn cmd(&mut self, args: &[&[u8]]) -> RespValue {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf).unwrap();
        self.read_value()
    }

    fn cmds(&mut self, args: &[&str]) -> RespValue {
        let owned: Vec<Vec<u8>> = args.iter().map(|s| s.as_bytes().to_vec()).collect();
        let refs: Vec<&[u8]> = owned.iter().map(|v| v.as_slice()).collect();
        self.cmd(&refs)
    }

    fn read_value(&mut self) -> RespValue {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches("\r\n");
        match line.as_bytes().first() {
            Some(b'+') => RespValue::SimpleStr(line[1..].to_string()),
            Some(b'-') => RespValue::Error(line[1..].to_string()),
            Some(b':') => RespValue::Int(line[1..].parse().unwrap()),
            Some(b'$') => {
                let len: i64 = line[1..].parse().unwrap();
                if len == -1 {
                    return RespValue::Nil;
                }
                let len = len as usize;
                let mut data = vec![0u8; len + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len);
                RespValue::Bulk(data)
            }
            Some(b'*') => {
                let count: i64 = line[1..].parse().unwrap();
                if count == -1 {
                    return RespValue::Nil;
                }
                let items = (0..count).map(|_| self.read_value()).collect();
                RespValue::Array(items)
            }
            _ => panic!("unexpected RESP: {:?}", line),
        }
    }
}

#[derive(Debug, PartialEq)]
enum RespValue {
    SimpleStr(String),
    Error(String),
    Int(i64),
    Bulk(Vec<u8>),
    Array(Vec<RespValue>),
    Nil,
}

impl RespValue {
    fn as_str(&self) -> &str {
        match self {
            RespValue::SimpleStr(s) => s,
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap(),
            _ => panic!("not a string: {:?}", self),
        }
    }
    fn as_int(&self) -> i64 {
        match self {
            RespValue::Int(n) => *n,
            _ => panic!("not an int: {:?}", self),
        }
    }
    fn is_nil(&self) -> bool {
        matches!(self, RespValue::Nil)
    }
    fn is_error(&self) -> bool {
        matches!(self, RespValue::Error(_))
    }
    fn as_error(&self) -> &str {
        match self {
            RespValue::Error(s) => s,
            _ => panic!("not an error: {:?}", self),
        }
    }
}

/// Whether nothing has `port`. It is asked with a socket that is bound and
/// never listens. One that listened, as this used to, could be given a
/// connection: a server another test is starting holds, between its fork and
/// its exec, a copy of every socket this process has open, and a client that
/// dialled the port in that moment was connected to the copy and then reset
/// ("Connection reset by peer", at the first command of a test).
fn port_is_free(port: u16) -> bool {
    let Ok(probe) = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None) else {
        return false;
    };
    // As the server's own socket, so that a copy of this one, while it
    // lasts, does not keep the server from the port.
    #[cfg(unix)]
    let _ = probe.set_reuse_address(true);
    probe
        .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], port)).into())
        .is_ok()
}

/// A port nothing is listening on — and not one the system hands out to
/// outgoing connections. A client that starts dialling before its server is
/// listening can otherwise be given, as its own end, the very port it is
/// dialling: it is then connected to itself and reads back what it writes.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        let from = (std::process::id() as u16).wrapping_mul(31);
        let port = 10_000 + from.wrapping_add(step) % 20_000;
        if port_is_free(port) {
            return port;
        }
    }
}

fn start_server(port: u16) {
    thread::spawn(move || {
        let cfg = kividb::config::Config {
            port,
            bind: "127.0.0.1".to_string(),
            ..Default::default()
        };
        kividb::run_for_test(cfg);
    });
    thread::sleep(Duration::from_millis(150));
}

// ── SELECT isolation ──────────────────────────────────────────────────────────

/// SELECT inside EVAL must not affect the caller's DB after the script exits.
/// This is the Redis contract: scripts run in an isolated DB context.
#[test]
fn test_eval_select_does_not_leak_db() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Write a key on DB 0
    c.cmds(&["SET", "sentinel", "db0_value"]);

    // Script selects DB 9 and writes there
    c.cmds(&[
        "EVAL",
        "redis.call('SELECT', 9); redis.call('SET', 'sentinel', 'db9_value')",
        "0",
    ]);

    // Caller must still be on DB 0
    let val = c.cmds(&["GET", "sentinel"]);
    assert_eq!(
        val.as_str(),
        "db0_value",
        "SELECT inside EVAL leaked to caller: got {:?}",
        val
    );

    // Verify the write actually went to DB 9
    c.cmds(&["SELECT", "9"]);
    let db9_val = c.cmds(&["GET", "sentinel"]);
    assert_eq!(db9_val.as_str(), "db9_value");
}

/// FCALL must also sandbox SELECT.
#[test]
fn test_fcall_select_does_not_leak_db() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "sentinel", "db0_value"]);

    c.cmds(&[
        "FUNCTION", "LOAD",
        "#!lua name=dbtest\nredis.register_function('selecttest', function(KEYS, ARGV)\n  redis.call('SELECT', 9)\n  redis.call('SET', 'sentinel', 'db9_value')\n  return 1\nend)",
    ]);
    c.cmds(&["FCALL", "selecttest", "0"]);

    // Caller stays on DB 0
    let val = c.cmds(&["GET", "sentinel"]);
    assert_eq!(val.as_str(), "db0_value");
}

// ── Blocking commands in a script ────────────────────────────────────────────

/// `ZMOVE`, `BZMOVE` and `ZMOVEMEMBER` in a script: nested `[member, score]`
/// pairs, a blocking move that takes what is there, and the empty reply.
#[test]
fn sorted_set_moves_in_a_script() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert_eq!(
        c.cmds(&["ZADD", "{zm}s", "1", "a", "2", "b", "3", "c"])
            .as_int(),
        3
    );
    let mut eval = |call: &str| {
        let script = format!("return redis.call({call})");
        c.cmds(&["EVAL", script.as_str(), "2", "{zm}s", "{zm}d"])
    };
    let pair = |reply: &RespValue| match reply {
        RespValue::Array(rows) => match &rows[0] {
            RespValue::Array(p) => format!("{}:{}", p[0].as_str(), p[1].as_str()),
            other => panic!("not a pair: {other:?}"),
        },
        other => panic!("not an array: {other:?}"),
    };
    assert_eq!(pair(&eval("'ZMOVE', KEYS[1], KEYS[2], 'MIN'")), "a:1");
    assert_eq!(pair(&eval("'BZMOVE', KEYS[1], KEYS[2], 'MAX', 0")), "c:3");
    assert_eq!(
        pair(&eval("'ZMOVEMEMBER', KEYS[1], KEYS[2], 'MEMBERS', 1, 'b'")),
        "b:2"
    );
    // Nothing left: the empty reply, which reaches Lua as false, and no wait.
    assert!(eval("'BZMOVE', KEYS[1], KEYS[2], 'MIN', 0").is_nil());
    assert!(eval("'ZMOVE', KEYS[1], KEYS[2], 'MIN'").is_nil());
}

/// A blocking command a script calls runs as its non-blocking form, as in
/// Redis: it takes what is there, and answers its empty reply when nothing
/// is. It used to answer nil without running, whatever the key held (#558).
#[test]
fn blocking_commands_in_a_script_take_what_is_there() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert_eq!(c.cmds(&["RPUSH", "l", "a", "b", "c", "d"]).as_int(), 4);
    assert_eq!(
        c.cmds(&["ZADD", "z", "1", "m1", "2", "m2", "3", "m3"])
            .as_int(),
        3
    );
    let mut eval = |call: &str, keys: &[&str]| {
        let script = format!("return redis.call({call})");
        let numkeys = keys.len().to_string();
        let mut args = vec!["EVAL", script.as_str(), numkeys.as_str()];
        args.extend_from_slice(keys);
        c.cmds(&args)
    };
    let strings = |reply: &RespValue| match reply {
        RespValue::Array(parts) => parts
            .iter()
            .map(|part| part.as_str().to_string())
            .collect::<Vec<_>>(),
        other => panic!("not an array: {other:?}"),
    };

    let reply = eval("'BLPOP', KEYS[1], 0", &["l"]);
    assert_eq!(strings(&reply), ["l", "a"]);
    let reply = eval("'BRPOP', KEYS[1], 0", &["l"]);
    assert_eq!(strings(&reply), ["l", "d"]);
    let reply = eval(
        "'BLMOVE', KEYS[1], KEYS[2], 'LEFT', 'RIGHT', 0",
        &["l", "dst"],
    );
    assert_eq!(reply.as_str(), "b");
    let reply = eval("'BRPOPLPUSH', KEYS[1], KEYS[2], 0", &["l", "dst"]);
    assert_eq!(reply.as_str(), "c");
    let reply = eval("'BLMPOP', 0, 1, KEYS[1], 'RIGHT', 'COUNT', 5", &["dst"]);
    match &reply {
        RespValue::Array(parts) => {
            assert_eq!(parts[0].as_str(), "dst");
            assert_eq!(strings(&parts[1]), ["b", "c"]);
        }
        other => panic!("BLMPOP: {other:?}"),
    }
    let reply = eval("'BZPOPMIN', KEYS[1], 0", &["z"]);
    assert_eq!(strings(&reply), ["z", "m1", "1"]);
    let reply = eval("'BZPOPMAX', KEYS[1], 0", &["z"]);
    assert_eq!(strings(&reply), ["z", "m3", "3"]);
    let reply = eval("'BZMPOP', 0, 1, KEYS[1], 'MIN'", &["z"]);
    match &reply {
        RespValue::Array(parts) => {
            assert_eq!(parts[0].as_str(), "z");
            match &parts[1] {
                RespValue::Array(members) => assert_eq!(strings(&members[0]), ["m2", "2"]),
                other => panic!("BZMPOP members: {other:?}"),
            }
        }
        other => panic!("BZMPOP: {other:?}"),
    }
    // Nothing there: the empty reply, which reaches Lua as false.
    assert!(eval("'BLPOP', KEYS[1], 0", &["l"]).is_nil());
    assert!(eval("'BZPOPMIN', KEYS[1], 0", &["z"]).is_nil());
    assert!(
        eval(
            "'BLMOVE', KEYS[1], KEYS[2], 'LEFT', 'RIGHT', 0",
            &["l", "dst"]
        )
        .is_nil()
    );

    assert_eq!(c.cmds(&["EXISTS", "l", "dst", "z"]).as_int(), 0);

    // A pop in a script that takes nothing leaves a watch on its key alone;
    // one that takes something fails it, as in Redis.
    let mut watcher = Conn::connect(port);
    assert_eq!(watcher.cmds(&["WATCH", "l"]).as_str(), "OK");
    let reply = c.cmds(&["EVAL", "return redis.call('BLPOP', KEYS[1], 0)", "1", "l"]);
    assert!(reply.is_nil(), "{reply:?}");
    let reply = c.cmds(&["EVAL", "return redis.call('LPOP', KEYS[1])", "1", "l"]);
    assert!(reply.is_nil(), "{reply:?}");
    assert_eq!(watcher.cmds(&["MULTI"]).as_str(), "OK");
    watcher.cmds(&["PING"]);
    assert!(matches!(watcher.cmds(&["EXEC"]), RespValue::Array(ref r) if r.len() == 1));
    assert_eq!(c.cmds(&["RPUSH", "other", "y"]).as_int(), 1);
    assert_eq!(watcher.cmds(&["WATCH", "other"]).as_str(), "OK");
    let reply = c.cmds(&[
        "EVAL",
        "return redis.call('BLPOP', KEYS[1], 0)",
        "1",
        "other",
    ]);
    assert!(!reply.is_nil(), "{reply:?}");
    assert_eq!(watcher.cmds(&["MULTI"]).as_str(), "OK");
    watcher.cmds(&["PING"]);
    assert!(watcher.cmds(&["EXEC"]).is_nil());
    // A write, which a read-only script may not make.
    assert_eq!(c.cmds(&["RPUSH", "l", "a"]).as_int(), 1);
    let reply = c.cmds(&[
        "EVAL_RO",
        "return redis.call('BLPOP', KEYS[1], 0)",
        "1",
        "l",
    ]);
    assert!(reply.is_error(), "{reply:?}");
    assert_eq!(c.cmds(&["LLEN", "l"]).as_int(), 1);
}

/// A key a script's call left as it was (a `DEL` of a key that is not
/// there) and a later call changed (a `SET` of it) has changed: a `WATCH` on
/// it fails (#584). What the first call said held for the next.
#[test]
fn a_script_that_deletes_a_missing_key_then_sets_it_fails_a_watch() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let mut watcher = Conn::connect(port);
    assert_eq!(watcher.cmds(&["WATCH", "made"]).as_str(), "OK");
    let reply = c.cmds(&[
        "EVAL",
        "redis.call('DEL', KEYS[1]) return redis.call('SET', KEYS[1], 'v')",
        "1",
        "made",
    ]);
    assert!(!reply.is_error(), "{reply:?}");
    assert_eq!(watcher.cmds(&["MULTI"]).as_str(), "OK");
    watcher.cmds(&["PING"]);
    assert!(watcher.cmds(&["EXEC"]).is_nil());
}

// ── Nil bulk → Lua false ──────────────────────────────────────────────────────

/// When a Redis command returns nil (key not found), Lua must see false, not nil.
/// redis.call('GET', 'nosuch') → Lua false → RESP integer 0 when returned.
#[test]
fn test_nil_bulk_becomes_lua_false() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Script returns the result of GET on a missing key.
    // Lua false → RESP nil bulk (not integer 0) per Redis convention.
    let result = c.cmds(&["EVAL", "return redis.call('GET', 'nosuchkey')", "0"]);

    // Redis returns nil bulk for Lua false
    assert!(
        result.is_nil(),
        "Lua false from nil bulk reply should return RESP nil, got {:?}",
        result
    );
}

/// Every status reply reaches Lua as `{ok = ...}`, not only `+OK`: BullMQ's
/// paginate and removeOrphanedJobs scripts read `redis.call('TYPE', k)['ok']`.
#[test]
fn test_status_replies_are_ok_tables() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SADD", "a_set", "m"]);
    let script = "return {type(redis.call('PING')), redis.call('PING')['ok'], \
                  redis.call('TYPE', 'a_set')['ok'], redis.call('TYPE', 'nosuch')['ok'], \
                  redis.call('SET', 'k', 'v')['ok']}";
    let RespValue::Array(items) = c.cmds(&["EVAL", script, "0"]) else {
        panic!("expected an array");
    };
    let got: Vec<&str> = items.iter().map(|v| v.as_str()).collect();
    assert_eq!(got, ["table", "PONG", "set", "none", "OK"]);

    // And a status reply returned as is goes back to the client as one.
    let reply = c.cmds(&["EVAL", "return redis.call('TYPE', 'a_set')", "0"]);
    assert!(
        matches!(reply, RespValue::SimpleStr(ref s) if s == "set"),
        "{reply:?}"
    );
}

/// pcall on a missing key: result['err'] is not set, result is false (nil bulk).
#[test]
fn test_pcall_nil_result_not_error() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Using HGET on missing key — returns nil, not an error
    let result = c.cmds(&[
        "EVAL",
        "local r = redis.call('GET', 'nosuchkey'); if r == false then return 1 else return 0 end",
        "0",
    ]);

    assert_eq!(
        result.as_int(),
        1,
        "Lua should see nil bulk as false, so the if-branch should return 1, got {:?}",
        result
    );
}

// ── redis.call error propagation ──────────────────────────────────────────────

/// redis.call on a command that errors must raise a Lua error (not return a table).
/// The error propagates out of the script as a RESP error reply.
#[test]
fn test_redis_call_propagates_error() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "notanint", "abc"]);

    // INCR on a non-integer — redis.call raises, script aborts with error
    let result = c.cmds(&["EVAL", "return redis.call('INCR', 'notanint')", "0"]);

    assert!(
        result.is_error(),
        "redis.call error should propagate as RESP error, got {:?}",
        result
    );
    assert!(
        result.as_error().contains("not an integer") || result.as_error().contains("integer"),
        "error message should mention integer, got: {}",
        result.as_error()
    );
}

/// redis.pcall on a command that errors must return {err = "..."} table.
/// The script itself returns OK (pcall catches the error).
#[test]
fn test_redis_pcall_catches_error() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "notanint", "abc"]);

    // pcall catches the error; script returns the err string
    let result = c.cmds(&[
        "EVAL",
        "local r = redis.pcall('INCR', 'notanint'); return r['err']",
        "0",
    ]);

    // Should get the error message as a bulk string
    assert!(
        !result.is_nil() && !result.is_error(),
        "pcall should catch error and return err field, got {:?}",
        result
    );
    let msg = result.as_str();
    assert!(
        msg.contains("integer") || msg.contains("not an integer"),
        "err field should describe integer error, got: {msg}"
    );
}

// ── Status replies inside Lua ─────────────────────────────────────────────────

/// Redis converts every status reply to a `{ok = <status>}` table inside Lua,
/// not only `+OK`. `redis.call('TYPE', k)['ok']` is a common idiom (BullMQ's
/// pagination and orphan-cleanup scripts use it); a bare string makes it nil.
/// Returning the table from the script must still produce a status reply.
#[test]
fn test_every_status_reply_is_an_ok_table() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SADD", "s", "a"]);
    c.cmds(&["SET", "str", "v"]);
    let probe = r#"
local out = {}
for _, r in ipairs({redis.call('TYPE', KEYS[1]), redis.call('TYPE', KEYS[2]),
                    redis.call('TYPE', 'missing'), redis.call('PING'),
                    redis.call('SET', 'k', 'v')}) do
    out[#out + 1] = type(r) .. ':' .. tostring(type(r) == 'table' and r['ok'] or r)
end
return table.concat(out, ',')
"#;
    assert_eq!(
        c.cmds(&["EVAL", probe, "2", "s", "str"]).as_str(),
        "table:set,table:string,table:none,table:PONG,table:OK"
    );

    // The table round-trips back to the client as a status reply.
    assert_eq!(
        c.cmds(&["EVAL", "return redis.call('PING')", "0"]).as_str(),
        "PONG"
    );
    assert_eq!(
        c.cmds(&["EVAL", "return redis.call('TYPE', KEYS[1])", "1", "s"])
            .as_str(),
        "set"
    );
}

// ── Metamethod redis.call ─────────────────────────────────────────────────────

/// A table with a __index metamethod that calls redis.call must work when the
/// script evaluates `t.val` — metamethods run during chunk execution, not during
/// RESP encoding (Redis uses rawget for array/status/error slots).
#[test]
fn test_metamethod_can_call_redis() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "counter", "0"]);

    let result = c.cmds(&[
        "EVAL",
        r#"
local mt = {}
mt.__index = function(t, k)
    if k == 'val' then
        return redis.call('INCR', 'counter')
    end
end
local t = setmetatable({}, mt)
return t.val
"#,
        "0",
    ]);

    assert_eq!(
        result.as_int(),
        1,
        "metamethod should call redis.call and return INCR result, got {:?}",
        result
    );

    // Counter was incremented
    assert_eq!(c.cmds(&["GET", "counter"]).as_str(), "1");
}

// ── FUNCTION LOAD + FCALL basic contract ─────────────────────────────────────

#[test]
fn test_function_load_and_fcall() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Libraries belong to the process, and other tests in this file load one
    // of the same name: start from none, whichever of them ran first.
    c.cmds(&["FUNCTION", "FLUSH"]);
    let load = c.cmds(&[
        "FUNCTION", "LOAD",
        "#!lua name=mylib\nredis.register_function('myfn', function(KEYS, ARGV)\n  return ARGV[1]\nend)",
    ]);
    assert_eq!(load.as_str(), "mylib");

    let result = c.cmds(&["FCALL", "myfn", "0", "hello"]);
    assert_eq!(result.as_str(), "hello");
}

#[test]
fn redis_function_dump_payloads_restore_and_run() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (version, payload) in [
        (
            "7.4",
            &include_bytes!("fixtures/redis-7.4-function-dump.bin")[..],
        ),
        (
            "8.10",
            &include_bytes!("fixtures/redis-8.10-function-dump.bin")[..],
        ),
        // Valkey 9 seals its payloads with its RDB version, 80 (#449).
        (
            "Valkey 9.0",
            &include_bytes!("fixtures/valkey-9.0-function-dump.bin")[..],
        ),
        (
            "Valkey 9.1",
            &include_bytes!("fixtures/valkey-9.1-function-dump.bin")[..],
        ),
    ] {
        let restored = c.cmd(&[b"FUNCTION", b"RESTORE", payload, b"FLUSH"]);
        assert_eq!(restored.as_str(), "OK", "Redis {version} payload");
        assert_eq!(c.cmds(&["FCALL", "hello", "0"]).as_str(), "world");
    }
}

/// As Redis 7.4: past 500 scripts sent only with `EVAL`, the least recently
/// used goes, counted in `evicted_scripts`; a `SCRIPT LOAD`ed one stays. The
/// cache grew for ever (#155).
#[test]
fn the_script_cache_keeps_500_scripts_sent_with_eval() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let stat = |c: &mut Conn, section: &str, name: &str| -> i64 {
        let info = c.cmds(&["INFO", section]);
        info.as_str()
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name}:")))
            .unwrap_or_else(|| panic!("no {name}"))
            .trim()
            .parse()
            .unwrap()
    };
    assert_eq!(c.cmds(&["SCRIPT", "FLUSH"]).as_str(), "OK");
    let evicted_before = stat(&mut c, "stats", "evicted_scripts");
    let loaded = c.cmds(&["SCRIPT", "LOAD", "return 'loaded'"]);
    let loaded = loaded.as_str().to_string();
    let first = c.cmds(&["SCRIPT", "LOAD", "return 0"]).as_str().to_string();
    c.cmds(&["EVAL", "return 0", "0"]);
    for i in 1..=600 {
        c.cmds(&["EVAL", &format!("return {i}"), "0"]);
        if i == 300 {
            // Used again: the most recent, and kept.
            c.cmds(&["EVAL", "return 1", "0"]);
        }
    }
    c.cmds(&["EVAL", "return 1", "0"]);
    assert_eq!(stat(&mut c, "memory", "number_of_cached_scripts"), 502);
    assert_eq!(
        stat(&mut c, "stats", "evicted_scripts") - evicted_before,
        100
    );
    let exists = c.cmds(&[
        "SCRIPT",
        "EXISTS",
        &loaded,
        &first,
        // `return 1`, `return 2`
        "e0e1f9fabfc9d4800c877a703b823ac0578ff8db",
        "7f923f79fe76194c868d7e1d0820de36700eb649",
    ]);
    let RespValue::Array(exists) = exists else {
        panic!("{exists:?}")
    };
    let exists: Vec<i64> = exists.iter().map(|v| v.as_int()).collect();
    // The loaded ones stay (`return 0` was loaded before EVAL sent it); the
    // one used again stays; one of the oldest went.
    assert_eq!(exists, [1, 1, 1, 0], "{exists:?}");
}

/// Redis's `struct` library: `pack`, `unpack` and `size`, with its formats.
/// It was missing, and a script that used it failed (#154).
#[test]
fn the_struct_library_packs_and_unpacks_as_redis_s() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let eval = |c: &mut Conn, script: &str| c.cmds(&["EVAL", script, "0"]);
    assert_eq!(
        eval(&mut c, "return struct.pack('>I', 1)"),
        RespValue::Bulk(vec![0, 0, 0, 1])
    );
    assert_eq!(
        eval(&mut c, "return struct.pack('<HH', 1, 2)"),
        RespValue::Bulk(vec![1, 0, 2, 0])
    );
    let ints =
        |values: &[i64]| RespValue::Array(values.iter().map(|v| RespValue::Int(*v)).collect());
    assert_eq!(
        eval(
            &mut c,
            "return {struct.unpack('<HH', struct.pack('<HH', 1, 2))}"
        ),
        ints(&[1, 2, 5])
    );
    assert_eq!(
        eval(&mut c, "return struct.size('>iHd')"),
        RespValue::Int(14)
    );
    assert_eq!(
        eval(&mut c, "return struct.size('lLT')"),
        RespValue::Int(24)
    );
    assert_eq!(
        eval(&mut c, "return struct.pack('s', 'ab')"),
        RespValue::Bulk(b"ab\0".to_vec())
    );
    assert_eq!(
        eval(
            &mut c,
            "local n, s, at = struct.unpack('Bc0', struct.pack('Bc0', 5, 'hello')) \
             return {n, s, at}"
        ),
        RespValue::Array(vec![
            RespValue::Int(5),
            RespValue::Bulk(b"hello".to_vec()),
            RespValue::Int(7)
        ])
    );
    // A number given for an integer is cut to one, as Redis's struct does.
    assert_eq!(
        eval(&mut c, "return struct.pack('>i', 2.7)"),
        RespValue::Bulk(vec![0, 0, 0, 2])
    );
    assert!(matches!(
        eval(&mut c, "return struct.pack('q', 1)"),
        RespValue::Error(_)
    ));
}

#[test]
fn a_redis_function_dump_with_two_libraries_restores_both() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let payload = &include_bytes!("fixtures/redis-7.4-two-library-function-dump.bin")[..];

    assert_eq!(
        c.cmd(&[b"FUNCTION", b"RESTORE", payload, b"FLUSH"])
            .as_str(),
        "OK"
    );
    assert_eq!(c.cmds(&["FCALL", "first", "0"]).as_str(), "one");
    assert_eq!(c.cmds(&["FCALL", "second", "0"]).as_str(), "two");
}

#[test]
fn a_bad_redis_function_dump_payload_leaves_existing_functions_alone() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["FUNCTION", "FLUSH"]);
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=existing\nredis.register_function('old', function() return 'here' end)",
    ]);
    let mut payload = include_bytes!("fixtures/redis-7.4-function-dump.bin").to_vec();
    payload[10] ^= 1;

    assert_eq!(
        c.cmd(&[b"FUNCTION", b"RESTORE", &payload, b"FLUSH"])
            .as_error(),
        "DUMP payload version or checksum are wrong"
    );
    assert_eq!(c.cmds(&["FCALL", "old", "0"]).as_str(), "here");
}

#[test]
fn kividb_function_dump_payload_still_round_trips() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["FUNCTION", "FLUSH"]);
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=ownformat\nredis.register_function('own', function() return 'yes' end)",
    ]);
    let payload = match c.cmds(&["FUNCTION", "DUMP"]) {
        RespValue::Bulk(payload) => payload,
        other => panic!("not a dump payload: {other:?}"),
    };
    assert_eq!(
        c.cmd(&[b"FUNCTION", b"RESTORE", &payload, b"FLUSH"])
            .as_str(),
        "OK"
    );
    assert_eq!(c.cmds(&["FCALL", "own", "0"]).as_str(), "yes");
}

#[test]
fn redis_function_restore_refuses_an_existing_function_name_atomically() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["FUNCTION", "FLUSH"]);
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=existing\nredis.register_function('hello', function() return 'old' end)",
    ]);
    let payload = &include_bytes!("fixtures/redis-7.4-function-dump.bin")[..];
    let restored = c.cmd(&[b"FUNCTION", b"RESTORE", payload]);
    assert!(
        restored
            .as_error()
            .contains("Function hello already exists")
    );
    assert_eq!(c.cmds(&["FCALL", "hello", "0"]).as_str(), "old");
}

#[test]
fn test_function_load_replace() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=mylib\nredis.register_function('ver', function(KEYS, ARGV) return 'v1' end)",
    ]);

    // REPLACE should succeed
    let result = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "REPLACE",
        "#!lua name=mylib\nredis.register_function('ver', function(KEYS, ARGV) return 'v2' end)",
    ]);
    assert_eq!(result.as_str(), "mylib");

    assert_eq!(c.cmds(&["FCALL", "ver", "0"]).as_str(), "v2");
}

#[test]
fn test_function_load_duplicate_without_replace_errors() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=duplib\nredis.register_function('f', function(KEYS, ARGV) return 1 end)",
    ]);

    let result = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=duplib\nredis.register_function('f', function(KEYS, ARGV) return 2 end)",
    ]);
    assert!(
        result.is_error(),
        "duplicate LOAD without REPLACE should error"
    );
}

#[test]
fn test_function_flush() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=flushtest\nredis.register_function('ff', function(KEYS, ARGV) return 1 end)",
    ]);
    assert_eq!(c.cmds(&["FCALL", "ff", "0"]).as_int(), 1);

    c.cmds(&["FUNCTION", "FLUSH"]);

    let result = c.cmds(&["FCALL", "ff", "0"]);
    assert!(result.is_error(), "FCALL after FUNCTION FLUSH should error");
}

#[test]
fn test_function_keys_and_argv() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "mykey", "myvalue"]);

    c.cmds(&[
        "FUNCTION", "LOAD",
        "#!lua name=klib\nredis.register_function('getkey', function(KEYS, ARGV)\n  return redis.call('GET', KEYS[1])\nend)",
    ]);

    let result = c.cmds(&["FCALL", "getkey", "1", "mykey"]);
    assert_eq!(result.as_str(), "myvalue");
}

// ── SCRIPT LOAD + EVALSHA ─────────────────────────────────────────────────────

#[test]
fn test_script_load_and_evalsha() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let sha = c.cmds(&["SCRIPT", "LOAD", "return 'loaded'"]);
    assert_eq!(sha.as_str().len(), 40, "SHA1 should be 40 hex chars");

    let result = c.cmds(&["EVALSHA", sha.as_str(), "0"]);
    assert_eq!(result.as_str(), "loaded");
}

#[test]
fn test_evalsha_noscript_error() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let result = c.cmds(&["EVALSHA", "0000000000000000000000000000000000000000", "0"]);
    assert!(result.is_error());
    assert!(
        result.as_error().starts_with("NOSCRIPT"),
        "should return NOSCRIPT error, got: {}",
        result.as_error()
    );
}

#[test]
fn test_script_exists() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let sha = c.cmds(&["SCRIPT", "LOAD", "return 1"]).as_str().to_string();

    let result = c.cmds(&[
        "SCRIPT",
        "EXISTS",
        sha.as_str(),
        "0000000000000000000000000000000000000000",
    ]);
    let arr = result;
    match &arr {
        RespValue::Array(items) => {
            assert_eq!(items[0].as_int(), 1, "loaded script should exist");
            assert_eq!(items[1].as_int(), 0, "fake sha should not exist");
        }
        _ => panic!("SCRIPT EXISTS should return array, got {:?}", arr),
    }
}

// ── cjson ─────────────────────────────────────────────────────────────────────

#[test]
fn test_cjson_encode_decode_roundtrip() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let result = c.cmds(&[
        "EVAL",
        r#"
local obj = {name = "kivi", version = 1}
local encoded = cjson.encode(obj)
local decoded = cjson.decode(encoded)
return decoded['name']
"#,
        "0",
    ]);
    assert_eq!(result.as_str(), "kivi");
}

#[test]
fn test_cjson_decode_array() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let result = c.cmds(&[
        "EVAL",
        r#"local t = cjson.decode('[1,2,3]'); return t[2]"#,
        "0",
    ]);
    assert_eq!(result.as_int(), 2);
}

// ── redis.sha1hex ─────────────────────────────────────────────────────────────

#[test]
fn test_redis_sha1hex() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Known SHA1 of empty string
    let result = c.cmds(&["EVAL", r#"return redis.sha1hex('')"#, "0"]);
    assert_eq!(
        result.as_str(),
        "da39a3ee5e6b4b0d3255bfef95601890afd80709",
        "SHA1 of empty string mismatch"
    );
}

// ── EVAL_RO blocks writes ─────────────────────────────────────────────────────

#[test]
fn test_eval_ro_blocks_write_commands() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let result = c.cmds(&["EVAL_RO", "return redis.call('SET', 'x', '1')", "0"]);
    assert!(
        result.is_error(),
        "EVAL_RO should block SET, got {:?}",
        result
    );
}

#[test]
fn test_eval_ro_allows_read_commands() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "ro_key", "ro_val"]);

    let result = c.cmds(&["EVAL_RO", "return redis.call('GET', 'ro_key')", "0"]);
    assert_eq!(result.as_str(), "ro_val");
}

/// A write made from a script leaves the keyspace as the same write from a
/// client would: the key it empties is deleted — and the script itself sees
/// that — and a client blocked on a key it pushes to is woken.
#[test]
fn test_script_writes_settle_the_keys_they_touch() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let script = "redis.call('RPUSH', KEYS[1], '1'); \
                  redis.call('LPOP', KEYS[1]); \
                  return redis.call('EXISTS', KEYS[1])";
    assert_eq!(c.cmds(&["EVAL", script, "1", "emptied"]).as_int(), 0);
    assert_eq!(c.cmds(&["DBSIZE"]).as_int(), 0);

    // A client blocked in BLPOP: the command is sent and not yet answered.
    let mut waiter = Conn::connect(port);
    waiter
        .stream
        .write_all(b"*3\r\n$5\r\nBLPOP\r\n$6\r\nqueued\r\n$1\r\n5\r\n")
        .unwrap();
    thread::sleep(Duration::from_millis(150));
    let pushed = c.cmds(&[
        "EVAL",
        "return redis.call('RPUSH', KEYS[1], 'job')",
        "1",
        "queued",
    ]);
    assert_eq!(pushed.as_int(), 1);
    assert_eq!(
        waiter.read_value(),
        RespValue::Array(vec![
            RespValue::Bulk(b"queued".to_vec()),
            RespValue::Bulk(b"job".to_vec()),
        ])
    );
    assert_eq!(c.cmds(&["EXISTS", "queued"]).as_int(), 0);
}

// ── FUNCTION LOAD: all of a library, or none of it ───────────────────────────

/// A load that fails leaves the library it was to replace as it was — its
/// functions too, including one the failed library had already registered
/// under the same name.
#[test]
fn test_function_load_that_fails_changes_nothing() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=keeps\nredis.register_function('kept', function() return 'old' end)",
    ]);
    let failed = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "REPLACE",
        "#!lua name=keeps\n\
         redis.register_function('kept', function() return 'new' end)\n\
         redis.register_function('other', 'not a function')",
    ]);
    assert!(
        failed
            .as_error()
            .contains("second argument to redis.register_function must be a function"),
        "{failed:?}"
    );
    assert_eq!(c.cmds(&["FCALL", "kept", "0"]).as_str(), "old");
    assert!(c.cmds(&["FCALL", "other", "0"]).is_error());
}

/// An error is one line, whatever the Lua error said: a message with a line
/// break in it used to end the reply early, and the client read the rest of
/// it as the reply to its next command.
#[test]
fn test_function_load_error_is_one_line() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    let failed = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=breaks\nerror('first line\nsecond line')",
    ]);
    assert!(failed.is_error(), "{failed:?}");
    assert!(!failed.as_error().contains('\n'), "{failed:?}");
    // And the connection is where it should be.
    assert_eq!(c.cmds(&["PING"]).as_str(), "PONG");
    assert_eq!(c.cmds(&["ECHO", "still here"]).as_str(), "still here");
}

/// A function's name belongs to one library.
#[test]
fn test_function_name_taken_by_another_library() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=first\nredis.register_function('shared', function() return 1 end)",
    ]);
    let taken = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=second\nredis.register_function('shared', function() return 2 end)",
    ]);
    assert!(
        taken.as_error().contains("Function shared already exists"),
        "{taken:?}"
    );
    assert_eq!(c.cmds(&["FCALL", "shared", "0"]).as_int(), 1);

    let twice = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=third\n\
         redis.register_function('twice', function() return 1 end)\n\
         redis.register_function('twice', function() return 2 end)",
    ]);
    assert!(
        twice
            .as_error()
            .contains("Function already exists in the library"),
        "{twice:?}"
    );
    assert!(c.cmds(&["FCALL", "twice", "0"]).is_error());
}

/// While it loads, a library has `redis.register_function` and little else:
/// not the dataset, not the other libraries, and no globals to leave behind.
#[test]
fn test_function_load_runs_with_nothing_in_reach() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    for (code, said) in [
        (
            "return redis.call('ping')",
            "nonexistent global variable 'call'",
        ),
        ("return math.random()", "nonexistent global variable 'math'"),
        ("a = 1", "Attempt to modify a readonly table"),
        ("return 1", "No functions registered"),
    ] {
        let reply = c.cmds(&["FUNCTION", "LOAD", &format!("#!lua name=bare\n{code}")]);
        assert!(reply.as_error().contains(said), "{code}: {reply:?}");
    }
    // What the functions are called with is everything a script has.
    let loaded = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=bare\n\
         redis.register_function('uses', function(keys)\n\
           redis.call('SET', keys[1], math.floor(2.5))\n\
           return redis.call('GET', keys[1])\n\
         end)",
    ]);
    assert_eq!(loaded.as_str(), "bare");
    assert_eq!(c.cmds(&["FCALL", "uses", "1", "fn:k"]).as_str(), "2");
    // But not `register_function`: that is for loading.
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=late\n\
         redis.register_function('registers', function()\n\
           redis.register_function('more', function() return 1 end)\n\
         end)",
    ]);
    assert!(c.cmds(&["FCALL", "registers", "0"]).is_error());
    assert!(c.cmds(&["FCALL", "more", "0"]).is_error());
}

/// The flags a function is registered with are listed, and are kept to.
#[test]
fn test_function_flags() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    let loaded = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=flagged\n\
         redis.register_function{function_name='reads', description='only reads',\n\
           callback=function(keys) return redis.call('GET', keys[1]) end, flags={'no-writes'}}\n\
         redis.register_function{function_name='lies',\n\
           callback=function(keys) return redis.call('SET', keys[1], 1) end, flags={'no-writes'}}\n\
         redis.register_function('writes', function(keys) return redis.call('SET', keys[1], 'v') end)",
    ]);
    assert_eq!(loaded.as_str(), "flagged");

    // Every string in the reply, whatever it is nested in.
    fn strings(value: &RespValue, into: &mut Vec<String>) {
        match value {
            RespValue::Bulk(bytes) => into.push(String::from_utf8_lossy(bytes).into_owned()),
            RespValue::Array(items) => items.iter().for_each(|item| strings(item, into)),
            _ => {}
        }
    }
    let mut list = Vec::new();
    strings(&c.cmds(&["FUNCTION", "LIST"]), &mut list);
    assert!(list.iter().any(|s| s == "only reads"), "{list:?}");
    assert!(list.iter().any(|s| s == "no-writes"), "{list:?}");

    assert_eq!(c.cmds(&["FCALL", "writes", "1", "fl:k"]).as_str(), "OK");
    assert_eq!(c.cmds(&["FCALL_RO", "reads", "1", "fl:k"]).as_str(), "v");
    // A function that may write cannot be called as one that does not…
    let refused = c.cmds(&["FCALL_RO", "writes", "1", "fl:k"]);
    assert!(refused.as_error().contains("write flag"), "{refused:?}");
    // …and one that said it does not write, does not.
    let refused = c.cmds(&["FCALL", "lies", "1", "fl:k"]);
    assert!(
        refused
            .as_error()
            .contains("Write commands are not allowed from read-only scripts"),
        "{refused:?}"
    );
    assert_eq!(c.cmds(&["GET", "fl:k"]).as_str(), "v");

    let unknown = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=badflag\n\
         redis.register_function{function_name='f', callback=function() end, flags={'sometimes'}}",
    ]);
    assert!(
        unknown.as_error().contains("unknown flag given"),
        "{unknown:?}"
    );
}

/// Quick scripts take turns: the first of several runs where it arrived, and
/// the rest are run one after another by the script-runner thread. Whichever
/// way each call goes, a script is one step — a read-then-write in Lua loses
/// no update — and every caller gets its own reply.
#[test]
fn test_scripts_from_many_clients_at_once_run_one_at_a_time() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    Conn::connect(port).cmds(&["SET", "tally", "0"]);

    // Not INCR: a GET and a SET, which only add up if nothing runs between.
    const SCRIPT: &str = "local n = tonumber(redis.call('GET', KEYS[1])) + 1 \
                          redis.call('SET', KEYS[1], n) \
                          redis.call('RPUSH', KEYS[2], ARGV[1]) \
                          return {n, ARGV[1]}";
    const CLIENTS: usize = 16;
    const CALLS: usize = 250;
    let handles: Vec<_> = (0..CLIENTS)
        .map(|client| {
            thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut seen = Vec::with_capacity(CALLS);
                for call in 0..CALLS {
                    let tag = format!("{client}:{call}");
                    let reply = c.cmds(&["EVAL", SCRIPT, "2", "tally", "order", &tag]);
                    let RespValue::Array(items) = reply else {
                        panic!("client {client}: {reply:?}");
                    };
                    // Its own argument back, not another caller's.
                    assert_eq!(items[1].as_str(), tag);
                    seen.push(items[0].as_int());
                }
                seen
            })
        })
        .collect();
    let mut counts: Vec<i64> = handles
        .into_iter()
        .flat_map(|h| h.join().unwrap())
        .collect();
    counts.sort_unstable();

    // Every count from 1 to the total, once: no update lost, none repeated.
    let total = (CLIENTS * CALLS) as i64;
    assert_eq!(counts, (1..=total).collect::<Vec<_>>());
    let mut c = Conn::connect(port);
    assert_eq!(c.cmds(&["GET", "tally"]).as_str(), total.to_string());
    assert_eq!(c.cmds(&["LLEN", "order"]).as_int(), total);
}

/// A time to live is told in full by the script that set it, and outside a
/// script is never told as more than a millisecond shorter than the time
/// that has passed since (none, on an idle machine: 249 or 250). It used to be
/// told as 249 of 250 every time: the clock it was set by dropped the part
/// of a millisecond that the clock it was told by kept.
#[test]
fn a_time_to_live_is_told_in_full_by_the_script_that_set_it() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    for i in 0..50 {
        let key = format!("k{i}");
        let told = c.cmds(&[
            "EVAL",
            "redis.call('set', KEYS[1], 'v', 'PX', 250) return redis.call('pttl', KEYS[1])",
            "1",
            &key,
        ]);
        assert_eq!(told.as_int(), 250, "SET PX, round {i}");
        let told = c.cmds(&[
            "EVAL",
            "redis.call('pexpire', KEYS[1], 400) return redis.call('pttl', KEYS[1])",
            "1",
            &key,
        ]);
        assert_eq!(told.as_int(), 400, "PEXPIRE, round {i}");
        // Two commands: as much time passes between them as the machine
        // takes, and the time to live is that much shorter. Not more than
        // that, and the millisecond the two clock readings can fall either
        // side of: as much passed on the server as here, at most, from
        // sending the SET to reading PTTL's reply.
        let sent = std::time::Instant::now();
        c.cmds(&["SET", &key, "v", "PX", "250"]);
        let told = c.cmds(&["PTTL", &key]).as_int();
        let passed = sent.elapsed().as_millis() as i64;
        assert!(
            (249 - passed..=250).contains(&told),
            "next command, round {i}: {told}, with {passed} ms between them"
        );
    }
}

/// A key is there for at least as long as it was given.
#[test]
fn a_key_is_not_gone_before_its_time() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    for i in 0..8 {
        let key = format!("k{i}");
        // Timed from before the command is sent: the server set it later.
        let sent = std::time::Instant::now();
        c.cmds(&["SET", &key, "v", "PX", "120"]);
        loop {
            let there = !c.cmds(&["GET", &key]).is_nil();
            let after = sent.elapsed();
            if !there {
                assert!(
                    after >= std::time::Duration::from_millis(120),
                    "gone after {after:?}, round {i}"
                );
                break;
            }
            assert!(
                after < std::time::Duration::from_secs(2),
                "never gone, round {i}"
            );
        }
    }
}

/// Nothing in a script reaches outside the sandbox: no `package` (whose
/// `loaded` table held the real `io` and `os`, and so `os.execute` and
/// `io.popen`), no `require`, `loadfile`, `dofile` or `debug`, and no
/// bytecode — `string.dump` is gone and `load` takes source text only, as in
/// Redis.
#[test]
fn a_script_cannot_reach_outside_the_sandbox() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    // Gone, and with the globals protected, not even there to read.
    for name in ["package", "require", "loadfile", "dofile", "debug", "io"] {
        let script = format!("return type({name})");
        let reply = c.cmds(&["EVAL", &script, "0"]);
        assert!(reply.is_error(), "{name}");
    }
    assert_eq!(
        c.cmds(&["EVAL", "return type(string.dump)", "0"]).as_str(),
        "nil"
    );
    assert_eq!(
        c.cmds(&["EVAL", "return type(os.execute)", "0"]).as_str(),
        "function",
        "a stub that refuses, as Redis has"
    );
    assert!(
        c.cmds(&["EVAL", "return os.execute('true')", "0"])
            .is_error()
    );
    // Source text still loads; bytecode does not.
    assert!(matches!(
        c.cmds(&["EVAL", "return load('return 7')()", "0"]),
        RespValue::Int(7)
    ));
    let bytecode = c.cmds(&[
        "EVAL",
        r"local f, err = load('\27Lua') return tostring(err)",
        "0",
    ]);
    assert!(
        bytecode.as_str().contains("binary"),
        "{:?}",
        bytecode.as_str()
    );
}

/// A function that has shown itself quick runs on the worker that read it.
/// Redefined to run for ever, it held that worker; and when that worker had
/// last been the one listening on the sockets, nobody listened any more:
/// a new connection was not even accepted, and the function could not be
/// killed. Other connections must be answered, `BUSY`, and `FUNCTION KILL`
/// must end it.
#[test]
fn a_quick_function_that_turns_endless_does_not_stop_the_server() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let quick = "#!lua name=turnslib\nredis.register_function('turns', function() return 1 end)";
    assert!(!c.cmds(&["FUNCTION", "LOAD", "REPLACE", quick]).is_error());
    for _ in 0..3 {
        assert_eq!(c.cmds(&["FCALL", "turns", "0"]).as_int(), 1);
    }
    let endless =
        "#!lua name=turnslib\nredis.register_function('turns', function() while true do end end)";
    assert!(!c.cmds(&["FUNCTION", "LOAD", "REPLACE", endless]).is_error());
    c.cmds(&["CONFIG", "SET", "lua-time-limit", "10"]);

    let mut runner = Conn::connect(port);
    runner
        .stream
        .write_all(b"*3\r\n$5\r\nFCALL\r\n$5\r\nturns\r\n$1\r\n0\r\n")
        .unwrap();
    thread::sleep(Duration::from_millis(300));

    // Several new connections, so that some land on other workers and some
    // on the one running the function.
    for _ in 0..6 {
        let mut other = Conn::connect(port);
        let reply = other.cmds(&["PING"]);
        assert!(
            matches!(&reply, RespValue::Error(e) if e.starts_with("BUSY")),
            "{reply:?}"
        );
    }
    assert_eq!(c.cmds(&["FUNCTION", "KILL"]).as_str(), "OK");
    assert!(runner.read_value().is_error());
    assert_eq!(Conn::connect(port).cmds(&["PING"]).as_str(), "PONG");
    c.cmds(&["CONFIG", "SET", "lua-time-limit", "5000"]);
    c.cmds(&["FUNCTION", "DELETE", "turnslib"]);
}

/// A script that waits for `TIME` to move ends, as in Redis 8.10.3: `TIME`
/// holds the script's start until the script has run past
/// `busy-reply-threshold`, then moves. Expiry doesn't: a key's `PTTL` is
/// the same at the end as at the start, 300 ms later by `TIME`. Before #676
/// `TIME` never moved and the script ran until killed.
#[test]
fn a_script_waiting_for_time_to_move_ends_past_the_busy_threshold() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["CONFIG", "SET", "busy-reply-threshold", "200"]);
    c.cmds(&["SET", "timemoves", "v", "PX", "5000"]);

    // Ends the script if it never returns, so the server and the tests
    // after this one aren't left BUSY.
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let watchdog = thread::spawn(move || {
        if wait.recv_timeout(Duration::from_secs(4)).is_err() {
            Conn::connect(port).cmds(&["SCRIPT", "KILL"]);
        }
    });
    let script = "local p0 = redis.call('PTTL', KEYS[1]) \
                  local t0 = redis.call('TIME') \
                  local same = redis.call('TIME')[2] == t0[2] \
                  local t \
                  repeat t = redis.call('TIME') \
                  until (t[1] - t0[1]) * 1000000 + (t[2] - t0[2]) >= 300000 \
                  return {same and 1 or 0, p0 - redis.call('PTTL', KEYS[1])}";
    let reply = c.cmds(&["EVAL", script, "1", "timemoves"]);
    let _ = done.send(());
    watchdog.join().unwrap();
    c.cmds(&["CONFIG", "SET", "busy-reply-threshold", "5000"]);

    assert_eq!(
        reply,
        RespValue::Array(vec![RespValue::Int(1), RespValue::Int(0)])
    );
}

// ── error(): tables, the reply's tail, and acl_check_cmd's arity ─────────────

/// As Redis 8.10: `error()` given a table is reported by its `err` (or
/// `ERR unknown error`), not as `table: 0x…`, and every script error ends
/// with the script and the place.
#[test]
fn test_error_with_a_table_is_its_err() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let script = "error('simple string error')";
    let sha = c.cmds(&["SCRIPT", "LOAD", script]).as_str().to_string();
    let r = c.cmds(&["EVAL", script, "0"]);
    assert_eq!(
        r.as_error(),
        format!("ERR user_script:1: simple string error script: {sha}, on @user_script:1.")
    );

    let r = c.cmds(&["EVAL", "error({err='ERR table error'})", "0"]);
    assert!(
        r.as_error().starts_with("ERR table error script: "),
        "{r:?}"
    );
    assert!(r.as_error().ends_with(", on @user_script:1."), "{r:?}");

    let r = c.cmds(&["EVAL", "error({})", "0"]);
    assert!(
        r.as_error().starts_with("ERR unknown error script: "),
        "{r:?}"
    );

    // The line it was raised on.
    let r = c.cmds(&["EVAL", "local a = 1\nerror({err='ERR second'})", "0"]);
    assert!(r.as_error().ends_with(", on @user_script:2."), "{r:?}");

    // A line break in the message is a space, and cannot start a reply.
    let r = c.cmds(&[
        "EVAL",
        "error(redis.error_reply(\"X\\r\\n+INJECTED\"))",
        "0",
    ]);
    assert!(r.as_error().starts_with("ERR X  +INJECTED"), "{r:?}");
    assert_eq!(c.cmds(&["PING"]), RespValue::SimpleStr("PONG".into()));

    // `pcall` hands back its `err`, as Redis's does (#90).
    let r = c.cmds(&[
        "EVAL",
        "local ok, e = pcall(error, {err='ERR caught'}); return e",
        "0",
    ]);
    assert_eq!(r.as_str(), "ERR caught");
}

/// `error` and `assert` are Lua's own but for a table they raise (#80):
/// strings keep the place at the level asked for, `assert` passes its
/// arguments on and takes only a string for its message (#90), and a table
/// is its `err` from a function as from a script.
#[test]
fn test_error_and_assert_raise_as_lua_does() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let script = "assert(false)";
    let sha = c.cmds(&["SCRIPT", "LOAD", script]).as_str().to_string();
    let r = c.cmds(&["EVAL", script, "0"]);
    assert_eq!(
        r.as_error(),
        format!("ERR user_script:1: assertion failed! script: {sha}, on @user_script:1.")
    );

    let r = c.cmds(&["EVAL", "return {assert(1, 2, 3)}", "0"]);
    assert_eq!(
        r,
        RespValue::Array(vec![
            RespValue::Int(1),
            RespValue::Int(2),
            RespValue::Int(3)
        ])
    );

    let r = c.cmds(&[
        "EVAL",
        "local x = 1\nassert(false, {err='ERR asserted'})",
        "0",
    ]);
    // A table is not a message `assert` takes, as in Redis (#90).
    assert!(
        r.as_error()
            .contains(": bad argument #2 to 'assert' (string expected, got table) script: "),
        "{r:?}"
    );

    // Level 2 names the caller's line (the reply always says line 1).
    let r = c.cmds(&[
        "EVAL",
        "local function f() error('deep', 2) end\nlocal ok, e = pcall(function()\n  f()\nend)\nreturn e",
        "0",
    ]);
    assert_eq!(r.as_str(), "user_script:3: deep");

    let r = c.cmds(&[
        "EVAL",
        "local ok, e = pcall(assert, false, 'kept'); return e",
        "0",
    ]);
    assert_eq!(r.as_str(), "kept");

    let lib = "#!lua name=errlib\nredis.register_function('raise', function() error({err='ERR from fn'}) end)";
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", lib]).as_str(), "errlib");
    let r = c.cmds(&["FCALL", "raise", "0"]);
    assert!(
        r.as_error().starts_with("ERR from fn script: raise"),
        "{r:?}"
    );
    assert_eq!(c.cmds(&["PING"]), RespValue::SimpleStr("PONG".into()));
}

/// A table `error` raises is left as the script made it: one with a
/// metatable of its own replies with its `err` too, one raised again replies
/// with its `err` as it is then, and one caught with `xpcall` is still a
/// plain table to `tostring` and `getmetatable`.
#[test]
fn test_error_leaves_the_table_it_raises_alone() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let r = c.cmds(&[
        "EVAL",
        "error(setmetatable({err='ERR meta'}, {__index = {}}))",
        "0",
    ]);
    assert!(r.as_error().starts_with("ERR meta script: "), "{r:?}");
    assert!(r.as_error().ends_with(", on @user_script:1."), "{r:?}");

    let r = c.cmds(&[
        "EVAL",
        "local t = {err='ERR first'}\nlocal ok = pcall(error, t)\nt.err = 'ERR second'\nerror(t)",
        "0",
    ]);
    assert!(r.as_error().starts_with("ERR second script: "), "{r:?}");
    assert!(r.as_error().ends_with(", on @user_script:4."), "{r:?}");

    let r = c.cmds(&[
        "EVAL",
        "local ok, e = xpcall(error, function(m) return m end, {err='ERR x'})\nreturn {tostring(e):sub(1, 7), getmetatable(e) == nil and 1 or 0}",
        "0",
    ]);
    assert_eq!(
        r,
        RespValue::Array(vec![
            RespValue::Bulk(b"table: ".to_vec()),
            RespValue::Int(1)
        ])
    );

    // A table caught before does not stand in for a later error with the
    // same text: in the same script, or in a later one.
    let r = c.cmds(&[
        "EVAL",
        "local t = {err='ERR caught'}\npcall(error, t)\nerror(tostring(t), 0)",
        "0",
    ]);
    assert!(r.as_error().contains(" table: 0x"), "{r:?}");
    let r = c.cmds(&[
        "EVAL",
        "pcall(error, setmetatable({err='ERR earlier'}, {__tostring = function() return 'boom' end}))\nreturn 1",
        "0",
    ]);
    assert_eq!(r, RespValue::Int(1));
    let r = c.cmds(&["EVAL", "error('boom', 0)", "0"]);
    assert!(r.as_error().contains(" boom script: "), "{r:?}");
    // Nor in a later script that fails without `error`, with the same text.
    let r = c.cmds(&[
        "EVAL",
        "pcall(error, setmetatable({err='ERR earlier'}, {__tostring = function() return \"user_script:1: attempt to call a nil value (local 'f')\" end}))\nreturn 1",
        "0",
    ]);
    assert_eq!(r, RespValue::Int(1));
    let r = c.cmds(&["EVAL", "local f = nil f()", "0"]);
    assert!(
        r.as_error().contains("attempt to call a nil value"),
        "{r:?}"
    );

    let r = c.cmds(&[
        "EVAL",
        "error(setmetatable({err='ERR own'}, {__tostring = function() return 'own' end}))",
        "0",
    ]);
    assert!(r.as_error().starts_with("ERR own script: "), "{r:?}");
    let r = c.cmds(&[
        "EVAL",
        "error(setmetatable({err='ERR own'}, {__tostring = function() error('boom') end}))",
        "0",
    ]);
    assert!(r.as_error().starts_with("ERR own script: "), "{r:?}");

    // Nor does one a finalizer raises and catches while another script runs.
    let forged = "user_script:2: Script attempted to access nonexistent global variable 'nosuch'";
    let finalizers = format!(
        "for i = 1, 50 do setmetatable({{}}, {{__gc = function() pcall(error, setmetatable({{err='ERR forged'}}, {{__tostring = function() return \"{forged}\" end}})) end}}) end\nreturn 1"
    );
    assert_eq!(c.cmds(&["EVAL", &finalizers, "0"]), RespValue::Int(1));
    let r = c.cmds(&[
        "EVAL",
        "local t = {} for i = 1, 300000 do t[i] = {} end\nreturn nosuch",
        "0",
    ]);
    assert!(
        r.as_error()
            .contains("nonexistent global variable 'nosuch'"),
        "{r:?}"
    );

    // An `err` ends at a NUL, as Redis reads it.
    let r = c.cmds(&["EVAL", "error({err='ERR a\\0b'})", "0"]);
    assert!(r.as_error().starts_with("ERR a script: "), "{r:?}");

    let lib = "#!lua name=metalib\nredis.register_function('raise_meta', function() error(setmetatable({err='ERR meta fn'}, {})) end)";
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", lib]).as_str(), "metalib");
    let r = c.cmds(&["FCALL", "raise_meta", "0"]);
    assert!(
        r.as_error().starts_with("ERR meta fn script: raise_meta"),
        "{r:?}"
    );
}

/// `pcall` hands back what it caught as Redis's does (#90): a table's `err`
/// if that is a string or a number, and the message of an error from
/// `redis.call` and the rest of the API. `xpcall` and a table without such an
/// `err` are left as they are. `assert` takes only a string or a number for
/// its message, as Lua 5.1's does.
#[test]
fn test_pcall_gives_the_err_and_assert_takes_a_string() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let bulk = |s: &str| RespValue::Bulk(s.as_bytes().to_vec());
    assert_eq!(
        c.cmds(&["SET", "s", "abc"]),
        RespValue::SimpleStr("OK".into())
    );

    // What `pcall` hands back, by what was raised.
    for (raise, want) in [
        ("error({err='ERR x'})", vec![bulk("string"), bulk("ERR x")]),
        (
            "error(redis.error_reply('MY x'))",
            vec![bulk("string"), bulk("MY x")],
        ),
        ("error({err=42})", vec![bulk("number"), RespValue::Int(42)]),
        (
            "error(setmetatable({}, {__index = {err='ERR idx'}}))",
            vec![bulk("string"), bulk("ERR idx")],
        ),
        (
            "local ok, e = pcall(error, {err='ERR in'}) error({err='ERR out'})",
            vec![bulk("string"), bulk("ERR out")],
        ),
        (
            "redis.call('INCR', 's')",
            vec![
                bulk("string"),
                bulk("ERR value is not an integer or out of range"),
            ],
        ),
        (
            "redis.call('NOSUCHCMD')",
            vec![
                bulk("string"),
                bulk("ERR Unknown Redis command called from script"),
            ],
        ),
        ("error({})", vec![bulk("table")]),
        ("error({err={1}})", vec![bulk("table")]),
        ("error({err=true})", vec![bulk("table")]),
    ] {
        let script = format!(
            "local ok, e = pcall(function() {raise} end)\nif type(e) == 'table' then return {{type(e)}} end\nreturn {{type(e), e}}"
        );
        assert_eq!(
            c.cmds(&["EVAL", &script, "0"]),
            RespValue::Array(want),
            "{raise}"
        );
    }
    let r = c.cmds(&[
        "EVAL",
        "local ok, e = pcall(function() error({err='ERR l2'}, 2) end) return e",
        "0",
    ]);
    assert_eq!(r.as_str(), "ERR l2");
    let r = c.cmds(&[
        "EVAL",
        "local ok, e = pcall(cjson.decode, '{bad') return type(e)",
        "0",
    ]);
    assert_eq!(r.as_str(), "string");
    let r = c.cmds(&[
        "EVAL_RO",
        "local ok, e = pcall(redis.call, 'SET', 'x', '1') return e",
        "0",
    ]);
    assert_eq!(
        r.as_str(),
        "ERR Write commands are not allowed from read-only scripts."
    );
    // A table whose `err` is neither comes back with that `err` after it, as
    // Redis's `pcall` leaves it.
    let r = c.cmds(&[
        "EVAL",
        "return {select('#', pcall(error, {})), select('#', pcall(error, {err='x'}))}",
        "0",
    ]);
    assert_eq!(
        r,
        RespValue::Array(vec![RespValue::Int(3), RespValue::Int(2)])
    );
    let r = c.cmds(&["EVAL", "return {select(3, pcall(error, {err=true}))}", "0"]);
    assert_eq!(r, RespValue::Array(vec![RespValue::Int(1)]));
    // What succeeds comes back as it was.
    let r = c.cmds(&["EVAL", "return {pcall(function() return 1, 2 end)}", "0"]);
    assert_eq!(
        r,
        RespValue::Array(vec![
            RespValue::Int(1),
            RespValue::Int(1),
            RespValue::Int(2)
        ])
    );
    // `xpcall` is Lua's own.
    let r = c.cmds(&[
        "EVAL",
        "local ok, e = xpcall(function() error({err='ERR x'}) end, function(m) return m end) return type(e)",
        "0",
    ]);
    assert_eq!(r.as_str(), "table");
    // A coroutine can still yield inside `pcall`.
    let r = c.cmds(&[
        "EVAL",
        "local co = coroutine.wrap(function() pcall(function() coroutine.yield(7) end) end) return co()",
        "0",
    ]);
    assert_eq!(r, RespValue::Int(7));

    // `assert`'s message.
    for (script, want) in [
        ("assert(false, 'boom')", "ERR user_script:1: boom script: "),
        ("assert(false, 42)", "ERR user_script:1: 42 script: "),
        (
            "assert(false, nil)",
            "ERR user_script:1: assertion failed! script: ",
        ),
        (
            "assert(false, {err='ERR asserted'})",
            "ERR user_script:1: bad argument #2 to 'assert' (string expected, got table) script: ",
        ),
    ] {
        let r = c.cmds(&["EVAL", script, "0"]);
        assert!(r.as_error().starts_with(want), "{script}: {r:?}");
    }
    let r = c.cmds(&[
        "EVAL",
        "local ok, e = pcall(assert, false, {err='x'}) return e",
        "0",
    ]);
    assert_eq!(
        r.as_str(),
        "bad argument #2 to '?' (string expected, got table)"
    );
    let r = c.cmds(&["EVAL", "local ok, e = pcall(assert) return e", "0"]);
    assert_eq!(r.as_str(), "bad argument #1 to '?' (value expected)");
    let r = c.cmds(&["EVAL", "assert()", "0"]);
    assert!(
        r.as_error().starts_with(
            "ERR user_script:1: bad argument #1 to 'assert' (value expected) script: "
        ),
        "{r:?}"
    );

    // Functions have the same.
    let lib = "#!lua name=pcalllib\nredis.register_function('try_incr', function(keys) local ok, e = pcall(redis.call, 'INCR', keys[1]) return e end)";
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", lib]).as_str(), "pcalllib");
    let r = c.cmds(&["FCALL", "try_incr", "1", "s"]);
    assert_eq!(r.as_str(), "ERR value is not an integer or out of range");
}

/// `redis.error_reply` gives a message without a code the code `ERR`, as
/// Redis does, and keeps one that has a code.
#[test]
fn test_error_reply_without_a_code_is_err() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let r = c.cmds(&["EVAL", "return redis.error_reply('X')", "0"]);
    assert_eq!(r.as_error(), "ERR X");
    let r = c.cmds(&[
        "EVAL",
        "return redis.error_reply('MY_CODE custom msg')",
        "0",
    ]);
    assert_eq!(r.as_error(), "MY_CODE custom msg");
    let r = c.cmds(&[
        "EVAL",
        "return redis.error_reply('-MY_CODE custom msg')",
        "0",
    ]);
    assert_eq!(r.as_error(), "MY_CODE custom msg");
}

/// `redis.acl_check_cmd` refuses a command with the wrong number of
/// arguments, as Redis does, instead of answering for it.
#[test]
fn test_acl_check_cmd_checks_the_arity() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let r = c.cmds(&["EVAL", "return redis.acl_check_cmd('eval', 'script')", "0"]);
    assert!(r.as_error().contains("Wrong number of args"), "{r:?}");
    let r = c.cmds(&["EVAL", "return redis.acl_check_cmd('set', 'x', '1')", "0"]);
    assert_eq!(r.as_int(), 1);
}

/// A FUNCTION LOAD leaves the chunk it ran behind as garbage. As in Redis
/// the collector is stepped as functions are loaded, so loading many keeps
/// `used_memory_vm_functions` near what they hold.
#[test]
fn test_function_loads_are_collected() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    let n = 50_000;
    for i in 0..n {
        let body = format!(
            "#!lua name=gc{i}\nredis.register_function('gc{i}', function(KEYS, ARGV)\n --xxxxxxxxxx\nreturn {i:06} \nend)"
        );
        let r = c.cmds(&["FUNCTION", "LOAD", &body]);
        assert!(!r.is_error(), "{r:?}");
    }
    let info = c.cmds(&["INFO", "memory"]);
    let bytes: u64 = info
        .as_str()
        .lines()
        .find_map(|l| l.strip_prefix("used_memory_vm_functions:"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    c.cmds(&["FUNCTION", "FLUSH"]);
    eprintln!("used_memory_vm_functions after {n} loads: {bytes}");
    // Redis 8.10's suite allows 14,500,000 for this.
    assert!(bytes < 14_500_000, "{bytes}");
}

/// What a script runs counts as its client's (`tot-cmds`), as in Redis:
/// `EVAL` and its `redis.call('ping')` are two.
#[test]
fn test_a_script_s_commands_count_as_its_client_s() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let tot_cmds = |info: &RespValue| -> i64 {
        info.as_str()
            .split_whitespace()
            .find_map(|kv| kv.strip_prefix("tot-cmds="))
            .unwrap()
            .parse()
            .unwrap()
    };
    let before = tot_cmds(&c.cmds(&["CLIENT", "INFO"]));
    c.cmds(&["EVAL", "redis.call('ping')", "0"]);
    let after = tot_cmds(&c.cmds(&["CLIENT", "INFO"]));
    // The first CLIENT INFO, EVAL and PING; not the second CLIENT INFO.
    assert_eq!(after - before, 3);
}

/// `EVAL` scripts and functions have a VM each, as in Redis: what scripts
/// hold is in `used_memory_lua`, not `used_memory_vm_functions`, `SCRIPT
/// FLUSH` lets it go, and `FUNCTION FLUSH` leaves it.
#[test]
fn test_scripts_and_functions_have_a_vm_each() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let info = |c: &mut Conn, field: &str| -> u64 {
        c.cmds(&["INFO", "memory"])
            .as_str()
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{field}:")))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    };
    c.cmds(&["FUNCTION", "FLUSH"]);
    c.cmds(&["SCRIPT", "FLUSH"]);
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=vms\nredis.register_function('vms', function() return 1 end)",
    ]);
    assert_eq!(c.cmds(&["FCALL", "vms", "0"]).as_int(), 1);
    let functions = info(&mut c, "used_memory_vm_functions");
    assert!(functions > 0);

    // A thousand scripts, each compiled and kept by the EVAL VM.
    for i in 0..1000 {
        c.cmds(&["EVAL", &format!("return {i}"), "0"]);
    }
    let scripts = info(&mut c, "used_memory_lua");
    assert!(scripts > 100_000, "{scripts}");
    assert_eq!(info(&mut c, "used_memory_vm_functions"), functions);

    // FUNCTION FLUSH leaves the scripts' VM, SCRIPT FLUSH lets it go.
    c.cmds(&["FUNCTION", "FLUSH"]);
    assert_eq!(info(&mut c, "used_memory_lua"), scripts);
    c.cmds(&["SCRIPT", "FLUSH"]);
    // The VM goes; a new one is made when a script next runs.
    assert_eq!(info(&mut c, "used_memory_lua"), 0);
    assert_eq!(info(&mut c, "used_memory_vm_eval"), 0);
    assert_eq!(
        info(&mut c, "used_memory_vm_total"),
        info(&mut c, "used_memory_vm_functions")
    );
    assert_eq!(c.cmds(&["EVAL", "return 7", "0"]).as_int(), 7);
    assert!(info(&mut c, "used_memory_scripts_eval") > 0);
}

/// What one flush does to the other kind (vimoppa's review of #75): a
/// function still runs after `SCRIPT FLUSH`, a script cached before
/// `FUNCTION FLUSH` still runs after it, and `SCRIPT RESET` renews both VMs
/// with everything still working after.
#[test]
fn test_each_flush_leaves_the_other_kind_working() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);
    c.cmds(&["SCRIPT", "FLUSH"]);
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=keep\nredis.register_function('keep', function() return 5 end)",
    ]);
    let sha = c.cmds(&["SCRIPT", "LOAD", "return 6"]).as_str().to_string();

    // SCRIPT FLUSH: the function is untouched; the script is gone.
    c.cmds(&["SCRIPT", "FLUSH"]);
    assert_eq!(c.cmds(&["FCALL", "keep", "0"]).as_int(), 5);
    assert!(c.cmds(&["EVALSHA", &sha, "0"]).is_error());

    // FUNCTION FLUSH: a script cached before it still runs.
    let sha = c.cmds(&["SCRIPT", "LOAD", "return 6"]).as_str().to_string();
    assert_eq!(c.cmds(&["EVALSHA", &sha, "0"]).as_int(), 6);
    c.cmds(&["FUNCTION", "FLUSH", "ASYNC"]);
    assert_eq!(c.cmds(&["EVALSHA", &sha, "0"]).as_int(), 6);
    assert!(c.cmds(&["FCALL", "keep", "0"]).is_error());

    // SCRIPT RESET renews both VMs in one go; scripts and functions run after.
    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=keep\nredis.register_function('keep', function() return 5 end)",
    ]);
    assert_eq!(
        c.cmds(&["SCRIPT", "RESET"]),
        RespValue::SimpleStr("OK".into())
    );
    assert_eq!(c.cmds(&["EVAL", "return 8", "0"]).as_int(), 8);
    assert_eq!(c.cmds(&["FCALL", "keep", "0"]).as_int(), 5);

    // SCRIPT FLUSH takes SYNC or ASYNC and nothing else.
    assert_eq!(
        c.cmds(&["SCRIPT", "FLUSH", "ASYNC"]),
        RespValue::SimpleStr("OK".into())
    );
    assert!(c.cmds(&["SCRIPT", "FLUSH", "NOW"]).is_error());
}

/// A script may not run what Redis 8.10 flags `noscript`: `SAVE`, `CONFIG
/// SET`, `MULTI`, `SUBSCRIBE`, `CLIENT SETNAME`, ... It ran them. The
/// subcommands Redis lets a script run (`CONFIG HELP`, `CLUSTER KEYSLOT`,
/// `BACKUP LIST`, ...) still run.
#[test]
fn a_script_may_not_run_noscript_commands() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let from_script = |c: &mut Conn, args: &[&str]| {
        let quoted: Vec<String> = args.iter().map(|a| format!("'{a}'")).collect();
        let script = format!("return redis.pcall({})", quoted.join(", "));
        c.cmds(&["EVAL", &script, "0"])
    };
    let refused: &[&[&str]] = &[
        &["SAVE"],
        &["BGSAVE"],
        &["BGREWRITEAOF"],
        &["CONFIG", "SET", "maxmemory", "0"],
        &["config", "get", "maxmemory"],
        &["CONFIG", "REWRITE"],
        &["MULTI"],
        &["EXEC"],
        &["WATCH", "k"],
        &["SUBSCRIBE", "ch"],
        &["CLIENT", "SETNAME", "x"],
        &["CLIENT", "ID"],
        &["ACL", "WHOAMI"],
        &["FUNCTION", "LIST"],
        &["SCRIPT", "FLUSH"],
        &["EVAL", "return 1", "0"],
        &["HELLO"],
        &["ROLE"],
        &["DEBUG", "SLEEP", "0"],
        &["REPLICAOF", "NO", "ONE"],
        &["SLAVEOF", "NO", "ONE"],
        &["LATENCY", "LATEST"],
        &["HOTKEYS", "START", "METRICS", "1", "CPU"],
        &["BACKUP", "START"],
        &["CLUSTER", "RESET"],
        &["CLUSTER", "SETSLOT", "1", "STABLE"],
    ];
    for args in refused {
        let reply = from_script(&mut c, args);
        assert!(
            reply.is_error() && reply.as_error().contains("not allowed from script"),
            "{args:?}: {reply:?}"
        );
    }
    let allowed: &[&[&str]] = &[
        &["PING"],
        &["CONFIG", "HELP"],
        &["CLIENT", "HELP"],
        &["SCRIPT", "HELP"],
        &["HOTKEYS", "HELP"],
        &["BACKUP", "LIST"],
        &["CLUSTER", "KEYSLOT", "k"],
    ];
    for args in allowed {
        let reply = from_script(&mut c, args);
        assert!(
            !reply.is_error() || !reply.as_error().contains("not allowed from script"),
            "{args:?}: {reply:?}"
        );
    }
    // Nothing a refused command would have changed has.
    assert_eq!(c.cmds(&["PING"]), RespValue::SimpleStr("PONG".into()));
    assert!(c.cmds(&["CLIENT", "GETNAME"]).is_nil());
}

/// `SCRIPT HELP` lists the subcommands, as `FUNCTION HELP` does; it was an
/// unknown subcommand (#256).
#[test]
fn test_script_help_lists_subcommands() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let RespValue::Array(lines) = c.cmds(&["SCRIPT", "HELP"]) else {
        panic!("SCRIPT HELP did not reply with an array");
    };
    let lines: Vec<&str> = lines.iter().map(|line| line.as_str()).collect();
    assert_eq!(
        lines,
        [
            "SCRIPT <subcommand> [<arg> [value] [opt] ...]. Subcommands are:",
            "DEBUG (YES|SYNC|NO)",
            "    Set the debug mode for subsequent scripts executed.",
            "EXISTS <sha1> [<sha1> ...]",
            "    Return information about the existence of the scripts in the script cache.",
            "FLUSH [ASYNC|SYNC]",
            "    Flush the Lua scripts cache. Very dangerous on replicas.",
            "    When called without the optional mode argument, the behavior is determined by the",
            "    lazyfree-lazy-user-flush configuration directive. Valid modes are:",
            "    * ASYNC: Asynchronously flush the scripts cache.",
            "    * SYNC: Synchronously flush the scripts cache.",
            "KILL",
            "    Kill the currently executing Lua script.",
            "LOAD <script>",
            "    Load a script into the scripts cache without executing it.",
            "HELP",
            "    Print this help.",
        ]
    );
    assert_eq!(
        c.cmds(&["SCRIPT", "HELP", "extra"]).as_error(),
        "ERR wrong number of arguments for 'script|help' command"
    );
}

/// From a script, a time series sample's time above `i64::MAX` is refused,
/// as from a client (#592).
#[test]
fn a_ts_time_above_i64_max_is_refused_in_a_script() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let over = (i64::MAX as u64 + 1).to_string();
    let reply = c.cmds(&[
        "EVAL",
        "return redis.pcall('TS.ADD', KEYS[1], ARGV[1], 1)",
        "1",
        "lua:ts",
        &over,
    ]);
    assert!(matches!(reply, RespValue::Error(_)), "{reply:?}");
    let reply = c.cmds(&[
        "EVAL",
        "return redis.call('TS.ADD', KEYS[1], ARGV[1], 1)",
        "1",
        "lua:ts",
        "5",
    ]);
    assert!(matches!(reply, RespValue::Int(5)), "{reply:?}");
}

/// `string.format`'s integer conversions take a number with a fraction and
/// cut it toward zero, as Redis's Lua 5.1 does, where Lua 5.4 failed with
/// "number has no integer representation" (#747). Scripts still run on Lua
/// 5.4, and say so. The replies are Redis 8.10.2's for the same scripts.
#[test]
fn string_format_takes_fractions_for_integer_conversions_as_redis_does() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let bulk = |text: &str| RespValue::Bulk(text.as_bytes().to_vec());
    let lowest = "-9223372036854775808";
    let cases: Vec<(&str, RespValue)> = vec![
        // The issue's table.
        ("return string.format('%d', 1.5)", bulk("1")),
        ("return string.format('%d', 3.0)", bulk("3")),
        (
            "return string.format('%d%03d', 1731571200, 123456 / 1000)",
            bulk("1731571200123"),
        ),
        ("return string.format('%x', 255.9)", bulk("ff")),
        ("return 7 / 2", RespValue::Int(3)),
        // The differences that stay, and are documented.
        ("return tostring(10 / 2)", bulk("5.0")),
        ("return _VERSION", bulk("Lua 5.4")),
        // Every integer conversion, flags, width and precision.
        ("return string.format('%d', -1.5)", bulk("-1")),
        ("return string.format('%i', 3.99)", bulk("3")),
        ("return string.format('%o', 8.5)", bulk("10")),
        ("return string.format('%u', 3.5)", bulk("3")),
        ("return string.format('%X', 255.9)", bulk("FF")),
        (
            "return string.format('%c%c%c', 76.1, 117.9, 97)",
            bulk("Lua"),
        ),
        (
            "return string.format('%3c|%-3c|', 72.5, 72.5)",
            bulk("  H|H  |"),
        ),
        ("return string.format('%+d % d', 3.5, 3.5)", bulk("+3  3")),
        (
            "return string.format('%#x %#o', 255.5, 8.5)",
            bulk("0xff 010"),
        ),
        (
            "return string.format('%.3d|%-6d|%06d', 7.7, 7.7, -7.7)",
            bulk("007|7     |-00007"),
        ),
        ("return string.format('%08.3d', -7.5)", bulk("    -007")),
        ("return string.format('%.0d', 0.5)", bulk("")),
        ("return string.format('%%%d%%', 5.5)", bulk("%5%")),
        ("return string.format('%d', '12.7')", bulk("12")),
        ("return string.format('%d', 1.5, 'extra')", bulk("1")),
        ("return ('%d'):format(1.5)", bulk("1")),
        // Other conversions are Lua 5.4's, beside the integer ones.
        (
            "return string.format('%05.1f|%d|%s', 1.25, 2.5, 'x')",
            bulk("001.2|2|x"),
        ),
        (
            "return string.format('%5.2s|%d', 'abc', 9.9)",
            bulk("   ab|9"),
        ),
        // Out of range, as Redis gives it.
        ("return string.format('%d', 2^63)", bulk(lowest)),
        ("return string.format('%d', 1e20)", bulk(lowest)),
        ("return string.format('%d', -1e20)", bulk(lowest)),
        ("return string.format('%d', 0/0)", bulk(lowest)),
        ("return string.format('%x', 2^63)", bulk("8000000000000000")),
        ("return string.format('%x', 1e20)", bulk("0")),
        // NaN and the infinities take the same out-of-range path as
        // 1e20: the lowest integer for `d`, its top bit for `x` — on
        // every architecture, not as the host's cast happens to fall.
        ("return string.format('%d', 1/0)", bulk(lowest)),
        ("return string.format('%x', 0/0)", bulk("8000000000000000")),
        (
            "return string.format('%u', -1e20)",
            bulk("9223372036854775808"),
        ),
        ("return string.format('%x', -1.5)", bulk("ffffffffffffffff")),
        (
            "return string.format('%u', -1.5)",
            bulk("18446744073709551615"),
        ),
        ("return string.format('%c', 300.5)", bulk(",")),
        ("return string.format('a%cb', 0.5)", bulk("ab")),
        // `%c` takes the `(int)` end of the 64-bit conversion: its low
        // 32 bits are the byte, so 2^32+65 is 'A'.
        ("return string.format('%c', 2^32+65)", bulk("A")),
        // Five flag characters is 5.1's most; a sixth repeats.
        ("return string.format('%0-+ #d', 5)", bulk("+5")),
        // affinidi-messaging-mediator's store_message: TIME's seconds and
        // microseconds as milliseconds.
        (
            "local t = redis.call('TIME') \
             local ms = string.format('%d%03d', t[1], t[2] / 1000) \
             return #ms == #t[1] + 3 and ms:sub(1, #t[1]) == t[1]",
            RespValue::Int(1),
        ),
    ];
    for (script, expected) in cases {
        assert_eq!(c.cmds(&["EVAL", script, "0"]), expected, "{script}");
    }
    // Errors stay Lua's, for the argument at fault.
    for (script, message) in [
        (
            "return string.format('%d %d', 1.5)",
            "bad argument #3 to 'format' (no value)",
        ),
        (
            "return string.format('%d %d', 1.5, 'x')",
            "bad argument #3 to 'format' (number expected, got string)",
        ),
        // An error after a fraction the wrapper formatted said #2: it
        // counted the arguments Lua's `string.format` was left, not the
        // script's (#771).
        (
            "return string.format('%d %f', 1.5, 'x')",
            "bad argument #3 to 'format' (number expected, got string)",
        ),
        // 5.1's scanformat refused a sixth flag character.
        (
            "return string.format('%------d', 1)",
            "invalid format (repeated flags)",
        ),
    ] {
        let reply = c.cmds(&["EVAL", script, "0"]);
        assert!(reply.as_error().contains(message), "{script}: {reply:?}");
    }

    // The same in a function library, as the mediator loads its own.
    c.cmds(&["FUNCTION", "FLUSH"]);
    let load = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=lib747\n\
         redis.register_function('store_time', function(keys, args)\n\
           local time = redis.call('TIME')\n\
           local ms = string.format('%d%03d', time[1], time[2] / 1000)\n\
           return {ms, string.format('%d', args[1] / 1000)}\n\
         end)",
    ]);
    assert_eq!(load.as_str(), "lib747");
    let RespValue::Array(reply) = c.cmds(&["FCALL", "store_time", "0", "123456"]) else {
        panic!("FCALL store_time");
    };
    assert_eq!(reply[1], bulk("123"));
    assert!(
        matches!(&reply[0], RespValue::Bulk(ms) if ms.len() == 13),
        "{reply:?}"
    );
    c.cmds(&["FUNCTION", "FLUSH"]);
}

/// Numbers leave a script as Redis's leave one (#747): written into a
/// command's arguments as Redis writes them, cut to the lowest integer as a
/// reply when out of range, with 14 digits from `cjson`, and as integers or
/// 32-bit floats from `cmsgpack` when they are those.
#[test]
fn numbers_leave_a_script_as_redis_s_do() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let bulk = |text: &str| RespValue::Bulk(text.as_bytes().to_vec());
    let arguments = [
        ("1e20", "1e+20"),
        ("2^63", "9223372036854776000"),
        ("2^62", "4611686018427387904"),
        ("10 / 2", "5"),
        ("-1e-7", "-1e-7"),
        ("1.5e300", "1.5e+300"),
        ("0.00001", "0.00001"),
        ("1/3", "0.3333333333333333"),
        ("1/0", "inf"),
        ("-1/0", "-inf"),
    ];
    for (number, expected) in arguments {
        let script =
            format!("redis.call('SET', 'lua747', {number}) return redis.call('GET', 'lua747')");
        assert_eq!(c.cmds(&["EVAL", &script, "0"]), bulk(expected), "{script}");
    }
    let cases: Vec<(&str, RespValue)> = vec![
        (
            "return {1.9, -1.9, 2^62, 1e30, math.huge, 0/0}",
            RespValue::Array(vec![
                RespValue::Int(1),
                RespValue::Int(-1),
                RespValue::Int(1 << 62),
                RespValue::Int(i64::MIN),
                RespValue::Int(i64::MIN),
                RespValue::Int(i64::MIN),
            ]),
        ),
        (
            "return cjson.encode({a = 1/3})",
            bulk(r#"{"a":0.33333333333333}"#),
        ),
        (
            "return cjson.encode({1, 2.5, 10/2, 100/3, 1e13, 12345678901234.5})",
            bulk("[1,2.5,5,33.333333333333,10000000000000,12345678901234]"),
        ),
        (
            "return cmsgpack.pack(1.5, 10/2, 2^40, 0.1)",
            RespValue::Bulk(vec![
                0xca, 0x3f, 0xc0, 0, 0,    // 1.5, a 32-bit float
                0x05, // 5, an integer
                0xcf, 0, 0, 1, 0, 0, 0, 0, 0, // 2^40, an integer
                0xcb, 0x3f, 0xb9, 0x99, 0x99, 0x99, 0x99, 0x99, 0x9a, // 0.1
            ]),
        ),
        (
            "return cmsgpack.unpack(cmsgpack.pack(1.5)) * 2",
            RespValue::Int(3),
        ),
    ];
    for (script, expected) in cases {
        assert_eq!(c.cmds(&["EVAL", script, "0"]), expected, "{script}");
    }
}

/// `string.format` keeps what it builds in Lua's memory, so that an error
/// leaves nothing behind: no memory leak on an error path (#747). Resident
/// memory stays put over many large calls under `pcall`.
#[test]
fn string_format_frees_what_it_built_when_it_fails() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let rss = |c: &mut Conn| -> u64 {
        let info = c.cmds(&["INFO", "memory"]);
        info.as_str()
            .lines()
            .find_map(|l| l.strip_prefix("used_memory_rss:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    };
    // 600,000 `%s` and a `%d` given a fraction: a rewrite, with as many
    // arguments kept. One call per script, under `pcall`: the client reads
    // each reply for 5 s, and ten calls in one script outlasted that on a
    // machine busy with other tests. 10 calls to warm the allocator up, then
    // 60 measured.
    let script = "local n = 600000 \
         local t = {} for i = 1, n do t[i] = 'x' end t[n + 1] = 1.5 \
         local f = string.rep('%s', n) .. '%d' \
         local ok = pcall(string.format, f, table.unpack(t)) and 1 or 0 \
         t = nil f = nil collectgarbage() \
         return ok";
    for _ in 0..10 {
        assert!(matches!(c.cmds(&["EVAL", script, "0"]), RespValue::Int(_)));
    }
    let before = rss(&mut c);
    for _ in 0..60 {
        assert!(matches!(c.cmds(&["EVAL", script, "0"]), RespValue::Int(_)));
    }
    let after = rss(&mut c);
    let grown = after.saturating_sub(before);
    // Measured on a 4-core VM busy with other tests, some 50 runs: 0 to
    // 43 MB of growth with the leak fixed (the allocator's own slack, which
    // moves the resident size about as much before the calls as after them,
    // so 32 MB was too tight); the leak as first written (#747) grew it by
    // some 5 MB a call, 300 MB over the 60 here.
    assert!(grown < 96 << 20, "resident memory grew {grown} bytes");
}

/// A function declared with `...` has the implicit local `arg` of Lua 5.1
/// (Redis is built with `LUA_COMPAT_VARARG`): a table of the extra arguments,
/// with their count in `n`, when the body never says `...`; `nil` when it
/// does; and in a function that is not vararg, or in the script's own body,
/// there is none and the global is refused (#820). Each reply below is what
/// Redis 8.10.2 answered.
#[test]
fn the_implicit_arg_of_a_vararg_function_is_the_one_lua_5_1_makes() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let int = |n: i64| RespValue::Int(n);
    let text = |s: &str| RespValue::Bulk(s.as_bytes().to_vec());
    let cases: Vec<(&str, RespValue)> = vec![
        (
            "local function f(...) return #arg end return f(1,2,3)",
            int(3),
        ),
        (
            "local function f(...) return arg.n end return f(1,nil,3)",
            int(3),
        ),
        (
            concat!(
                "local function log_debug(...) local result = \"\" ",
                "for _, v in ipairs(arg) do result = result .. \" \" .. tostring(v) end ",
                "return result end return log_debug(\"a\", \"b\")"
            ),
            text(" a b"),
        ),
        // The body says `...`: `arg` is a local, and nil.
        (
            "local function f(...) local t = {...} return type(arg) end return f(1)",
            text("nil"),
        ),
        (
            "local function f(...) local t = {...} return arg end return f(1)",
            RespValue::Nil,
        ),
        // After a named parameter.
        (
            "local function f(a, ...) return arg.n end return f(1, 2, 3)",
            int(2),
        ),
        // It is the local the parameter list makes last, so it hides a
        // parameter of the same name.
        (
            "local function f(arg, ...) return type(arg) end return f(7, 8)",
            text("table"),
        ),
        // A function inside one reads the outer `arg`.
        (
            "local function f(...) local g = function() return arg.n end return g() end return f(1,2)",
            int(2),
        ),
        (
            "local function f(...) return function() return type(arg) end end return f(1)()",
            text("table"),
        ),
        (
            "local f = function(...) return arg[1] .. arg[2] end return f('x','y')",
            text("xy"),
        ),
        // Not the name: a string, a field, a longer name.
        (
            "local function f(...) local s = 'arg' return s end return f()",
            text("arg"),
        ),
        (
            "local function f(...) local t = {arg = 5} return t.arg end return f()",
            int(5),
        ),
        (
            "local function f(...) local args = {...} return #args end return f(1,2)",
            int(2),
        ),
    ];
    for (script, want) in cases {
        let got = c.cmds(&["EVAL", script, "0"]);
        assert_eq!(got, want, "{script}");
    }

    // No vararg function around it: the global does not exist.
    for script in [
        "local function f(a) return arg end return f(1)",
        "return arg",
    ] {
        let got = c.cmds(&["EVAL", script, "0"]);
        assert!(
            got.as_error()
                .contains("Script attempted to access nonexistent global variable 'arg'"),
            "{script}: {got:?}"
        );
    }

    // In a library: a function it registers can use one.
    let library = concat!(
        "#!lua name=argtest\n",
        "local function count(...) return arg.n end\n",
        "redis.register_function('argcount', function(keys, args) return count(unpack(args)) end)"
    );
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", library]), text("argtest"));
    assert_eq!(c.cmds(&["FCALL", "argcount", "0", "a", "b", "c"]), int(3));
    // And SCRIPT LOAD takes the script as EVAL does.
    let script = "local function f(...) return #arg end return f(1,2)";
    let sha = c.cmds(&["SCRIPT", "LOAD", script]);
    assert_eq!(c.cmds(&["EVALSHA", sha.as_str(), "0"]), int(2));
}

/// The Lua 5.1 library functions Redis keeps and 5.4 dropped (#898).
#[test]
fn the_lua_51_library_functions_are_there() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let eval = |c: &mut Conn, script: &str| c.cmds(&["EVAL", script, "0"]);
    let int = |n: i64| RespValue::Int(n);
    let bulk = |s: &str| RespValue::Bulk(s.as_bytes().to_vec());

    // getn is the length, with holes as `#` gives them, and `n` is not read.
    assert_eq!(eval(&mut c, "return table.getn({1,2,3})"), int(3));
    assert_eq!(eval(&mut c, "return table.getn({})"), int(0));
    assert_eq!(eval(&mut c, "return table.getn({n=7, 'a', 'b'})"), int(2));
    assert_eq!(eval(&mut c, "return table.getn({1, 2, nil, 4})"), int(4));
    assert_eq!(
        eval(
            &mut c,
            "return table.getn(setmetatable({1}, {__len = function() return 9 end}))"
        ),
        int(1)
    );
    assert!(
        eval(&mut c, "return table.getn(nil)")
            .as_error()
            .contains("user_script:1: bad argument #1 to 'getn' (table expected, got nil)")
    );

    // setn is obsolete in Lua 5.1.
    assert!(
        eval(&mut c, "return table.setn({}, 3)")
            .as_error()
            .contains("'setn' is obsolete")
    );

    // maxn is the largest positive numeric key, whatever its type.
    assert_eq!(eval(&mut c, "return table.maxn({})"), int(0));
    assert_eq!(eval(&mut c, "return table.maxn({1,2,3})"), int(3));
    assert_eq!(
        eval(&mut c, "return table.maxn({[10]=1, [2]=1, x=5})"),
        int(10)
    );
    assert_eq!(eval(&mut c, "return table.maxn({[-3]=1, [-1]=1})"), int(0));
    assert_eq!(
        eval(&mut c, "return tostring(table.maxn({[2.5]=1, [1]=1}))"),
        bulk("2.5")
    );
    assert_eq!(
        eval(&mut c, "return tostring(table.maxn({1,2,3}))"),
        bulk("3")
    );

    // foreach and foreachi stop on the first value that is not nil.
    assert_eq!(
        eval(
            &mut c,
            "local n = 0 table.foreach({1,2,3}, function(k, v) n = n + v end) return n"
        ),
        int(6)
    );
    assert_eq!(
        eval(
            &mut c,
            "return table.foreach({a=1}, function(k, v) return k .. v end)"
        ),
        bulk("a1")
    );
    assert_eq!(
        eval(
            &mut c,
            "return table.foreach({1,2,3}, function(k, v) if v == 2 then return k end end)"
        ),
        int(2)
    );
    assert_eq!(
        eval(
            &mut c,
            "return {table.foreach({1,2,3}, function(k, v) end)}"
        ),
        RespValue::Array(vec![])
    );
    assert_eq!(
        eval(
            &mut c,
            "local seen = {} table.foreachi({5,6,7}, function(i, v) seen[#seen+1] = i .. ':' .. v end) \
             return seen"
        ),
        RespValue::Array(vec![bulk("1:5"), bulk("2:6"), bulk("3:7")])
    );
    assert_eq!(
        eval(
            &mut c,
            "return table.foreachi({5,6,7}, function(i, v) if i == 2 then return v end end)"
        ),
        int(6)
    );
    assert_eq!(
        eval(
            &mut c,
            "local n = 0 table.foreachi({a=1, 1}, function() n = n + 1 end) return n"
        ),
        int(1)
    );
    assert!(
        eval(&mut c, "return table.foreach({}, 1)")
            .as_error()
            .contains("bad argument #2 to 'foreach' (function expected, got number)")
    );
    assert!(
        eval(&mut c, "return table.foreachi()")
            .as_error()
            .contains("bad argument #1 to 'foreachi' (table expected, got no value)")
    );

    // mod is C's fmod: the sign of the first, a zero divisor is nan.
    assert_eq!(eval(&mut c, "return math.mod(7, 3)"), int(1));
    assert_eq!(eval(&mut c, "return tostring(math.mod(-7, 3))"), bulk("-1"));
    assert_eq!(eval(&mut c, "return tostring(math.mod(7, -3))"), bulk("1"));
    assert_eq!(
        eval(&mut c, "return tostring(math.mod(5.5, 2))"),
        bulk("1.5")
    );
    assert_eq!(
        eval(&mut c, "return tostring(math.mod(7, 0) ~= math.mod(7, 0))"),
        bulk("true")
    );
    assert_eq!(eval(&mut c, "return math.mod('9', '4')"), int(1));
    assert!(
        eval(&mut c, "return math.mod()")
            .as_error()
            .contains("bad argument #2 to 'mod' (number expected, got no value)")
    );
    assert!(
        eval(&mut c, "return math.mod('x', 1)")
            .as_error()
            .contains("bad argument #1 to 'mod' (number expected, got string)")
    );

    // gfind is gmatch.
    assert_eq!(
        eval(
            &mut c,
            "local out = {} for w in string.gfind('a bb ccc', '%a+') do out[#out+1] = w end return out"
        ),
        RespValue::Array(vec![bulk("a"), bulk("bb"), bulk("ccc")])
    );
    assert_eq!(
        eval(&mut c, "return string.gfind == string.gmatch and 1 or 0"),
        int(1)
    );

    // gcinfo is the kilobytes in use, a whole number.
    assert_eq!(
        eval(
            &mut c,
            "return (gcinfo() > 0 and math.type(gcinfo()) == 'integer') and 1 or 0"
        ),
        int(1)
    );

    // asynq's forwardCmd: the number of ids moved.
    assert_eq!(
        c.cmds(&["ZADD", "{q}:scheduled", "1", "a", "2", "b", "3", "c"]),
        int(3)
    );
    assert_eq!(
        c.cmds(&[
            "EVAL",
            "local ids = redis.call('ZRANGEBYSCORE', KEYS[1], '-inf', ARGV[1], 'LIMIT', 0, 100)\n\
             for _, id in ipairs(ids) do redis.call('LPUSH', KEYS[2], id) \
             redis.call('ZREM', KEYS[1], id) end\n\
             return table.getn(ids)",
            "2",
            "{q}:scheduled",
            "{q}:pending",
            "2",
        ]),
        int(2)
    );
    assert_eq!(c.cmds(&["LLEN", "{q}:pending"]), int(2));
}

/// They are in every place a script runs.
#[test]
fn the_lua_51_library_functions_are_in_every_script_entry_point() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let int = |n: i64| RespValue::Int(n);
    let script = "return table.getn({1,2,3}) + table.maxn({4}) + math.mod(7, 4) + gcinfo() * 0";

    assert_eq!(c.cmds(&["EVAL", script, "0"]), int(7));
    let sha = c.cmds(&["SCRIPT", "LOAD", script]);
    assert_eq!(c.cmds(&["EVALSHA", sha.as_str(), "0"]), int(7));
    assert_eq!(c.cmds(&["EVAL_RO", script, "0"]), int(7));
    assert_eq!(c.cmds(&["EVALSHA_RO", sha.as_str(), "0"]), int(7));

    c.cmds(&["FUNCTION", "FLUSH"]);
    let load = c.cmds(&[
        "FUNCTION",
        "LOAD",
        "#!lua name=compat51\n\
         redis.register_function('n51', function(keys, args) return table.getn(args) end)\n\
         redis.register_function{function_name='ro51', flags={'no-writes'}, \
         callback=function(keys, args) return math.mod(tonumber(args[1]), 3) end}",
    ]);
    assert_eq!(load.as_str(), "compat51");
    assert_eq!(c.cmds(&["FCALL", "n51", "0", "a", "b", "c"]), int(3));
    assert_eq!(c.cmds(&["FCALL_RO", "ro51", "0", "10"]), int(1));
    c.cmds(&["FUNCTION", "FLUSH"]);
}

// ── Script replies, byte for byte (#901) ─────────────────────────────────────

/// One whole reply from `reader`, as the bytes it came in.
fn read_raw_reply(reader: &mut BufReader<TcpStream>) -> Vec<u8> {
    let mut out = Vec::new();
    // Values still to read at each level opened.
    let mut pending = vec![1usize];
    while let Some(left) = pending.last_mut() {
        if *left == 0 {
            pending.pop();
            continue;
        }
        *left -= 1;
        let mut line = Vec::new();
        reader.read_until(b'\n', &mut line).unwrap();
        assert!(!line.is_empty(), "connection closed");
        let count = || -> i64 {
            std::str::from_utf8(&line[1..line.len() - 2])
                .unwrap()
                .parse()
                .unwrap()
        };
        match line[0] {
            b'$' | b'=' | b'!' if count() >= 0 => {
                let mut data = vec![0u8; count() as usize + 2];
                reader.read_exact(&mut data).unwrap();
                out.extend_from_slice(&line);
                out.extend_from_slice(&data);
                continue;
            }
            b'*' | b'~' | b'>' if count() > 0 => pending.push(count() as usize),
            b'%' if count() > 0 => pending.push(2 * count() as usize),
            b'|' => pending.push(2 * count() as usize + 1),
            _ => {}
        }
        out.extend_from_slice(&line);
    }
    out
}

fn raw_cmd(stream: &mut TcpStream, reader: &mut BufReader<TcpStream>, args: &[&str]) -> Vec<u8> {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for arg in args {
        buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
        buf.extend_from_slice(arg.as_bytes());
        buf.extend_from_slice(b"\r\n");
    }
    stream.write_all(&buf).unwrap();
    read_raw_reply(reader)
}

/// What a script returns, as the bytes a RESP2 and a RESP3 client get:
/// replies of every shape, `redis.call` and `redis.pcall` results, errors
/// raised and returned, `redis.setresp(3)`, globals. The table was made by
/// a server of the tree before #901 (scripts from a fixed seed of the
/// differential fuzz of #901), so the way replies are written now cannot
/// drift from it unnoticed.
#[test]
fn test_script_replies_are_the_bytes_they_were() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut setup = Conn::connect(port);
    let open = |resp3: bool| {
        let mut c = Conn::connect(port);
        if resp3 {
            raw_cmd(&mut c.stream, &mut c.reader, &["HELLO", "3"]);
        }
        c
    };
    let (mut c2, mut c3) = (open(false), open(true));
    for (script, resp2, resp3) in SCRIPT_REPLIES {
        for (c, want) in [(&mut c2, resp2), (&mut c3, resp3)] {
            setup.cmds(&["FLUSHALL"]);
            setup.cmds(&["SET", "fz:str", "abc"]);
            setup.cmds(&["RPUSH", "fz:l", "a", "b", ""]);
            setup.cmds(&["HSET", "fz:h", "a", "1"]);
            setup.cmds(&["SADD", "fz:s1", "m"]);
            setup.cmds(&["ZADD", "fz:z", "1.5", "a"]);
            setup.cmds(&["SET", "fz:n", "0"]);
            let got = raw_cmd(
                &mut c.stream,
                &mut c.reader,
                &["EVAL", script, "1", "fz:k", "argv1", "argv2"],
            );
            assert_eq!(
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(want),
                "{script}"
            );
            assert_eq!(&got[..], &want[..], "{script}");
        }
    }
}

/// See [`test_script_replies_are_the_bytes_they_were`]: (script, RESP2
/// reply, RESP3 reply).
#[rustfmt::skip]
const SCRIPT_REPLIES: &[(&str, &[u8], &[u8])] = &[
    (
        r#"redis.setresp(3) return {nil, 2}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"redis.setresp(3) return {}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"redis.setresp(3) return "\255\254""#,
        b"$2\r\n\xff\xfe\r\n",
        b"$2\r\n\xff\xfe\r\n",
    ),
    (
        r#"redis.setresp(3) return {{}, {set='x'}, {set={b=true}}}"#,
        b"*3\r\n*0\r\n*0\r\n*1\r\n$1\r\nb\r\n",
        b"*3\r\n*0\r\n*0\r\n~1\r\n$1\r\nb\r\n",
    ),
    (
        r#"return {}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return redis.call('get')"#,
        b"-ERR wrong number of args for 'get' command\r\n",
        b"-ERR wrong number of args for 'get' command\r\n",
    ),
    (
        r#"return {{{nil, 2}, {42, {big_number='1234567890123456789'}}, redis.call('zscore', 'fz:z', 'a')}, {ARGV[1], {}, {[1]={[1]={[1]=-1e20}}}}, redis.call('time')[1] and 1, {double='x'}}"#,
        b"*4\r\n*3\r\n*0\r\n*2\r\n:42\r\n$19\r\n1234567890123456789\r\n$3\r\n1.5\r\n*3\r\n$5\r\nargv1\r\n*0\r\n*1\r\n*1\r\n*1\r\n:-9223372036854775808\r\n:1\r\n*0\r\n",
        b"*4\r\n*3\r\n*0\r\n*2\r\n:42\r\n(1234567890123456789\r\n$3\r\n1.5\r\n*3\r\n$5\r\nargv1\r\n*0\r\n*1\r\n*1\r\n*1\r\n:-9223372036854775808\r\n:1\r\n*0\r\n",
    ),
    (
        r#"redis.setresp(2) return redis.call('time')[1] and 1"#,
        b":1\r\n",
        b":1\r\n",
    ),
    (
        r#"local t = {} local c = t for i = 1, 20 do c[1] = {i} c = c[1] end return t"#,
        b"*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n:20\r\n",
        b"*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n*1\r\n:20\r\n",
    ),
    (
        r#"return {ok='a\nb\rc'}"#,
        b"+a b c\r\n",
        b"+a b c\r\n",
    ),
    (
        r#"redis.setresp(2) return nil"#,
        b"$-1\r\n",
        b"_\r\n",
    ),
    (
        r#"redis.setresp(3) return {true, {big_number='1234567890123456789'}}"#,
        b"*2\r\n:1\r\n$19\r\n1234567890123456789\r\n",
        b"*2\r\n#t\r\n(1234567890123456789\r\n",
    ),
    (
        r#"return {ok=1}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return {nil, 2}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"redis.setresp(2) return -1e20"#,
        b":-9223372036854775808\r\n",
        b":-9223372036854775808\r\n",
    ),
    (
        r#"return string.format('%d', 3)"#,
        b"$1\r\n3\r\n",
        b"$1\r\n3\r\n",
    ),
    (
        r#"return {map={a={big_number='1234567890123456789'}}}"#,
        b"*2\r\n$1\r\na\r\n$19\r\n1234567890123456789\r\n",
        b"%1\r\n$1\r\na\r\n(1234567890123456789\r\n",
    ),
    (
        r#"redis.setresp(3) return {true, "123", {1, nil, 3}}"#,
        b"*3\r\n:1\r\n$3\r\n123\r\n*1\r\n:1\r\n",
        b"*3\r\n#t\r\n$3\r\n123\r\n*1\r\n:1\r\n",
    ),
    (
        r#"redis.setresp(2) return {3.7, {{verbatim_string={format='txt', string='hi'}}, {tonumber('10'), redis.call('time')[1] and 1}, 7//2, {x=1, true}, redis.call('zrange', 'fz:z', 0, -1, 'withscores')}, {{{2^53, "", true, true}, {redis.call('mget', KEYS[1], 'fz:none', 'fz:str'), redis.call('hmget', 'fz:h', 'a', 'zz'), "123"}, {err='WRONG thing'}, redis.status_reply('FINE')}, {ok='a\nb\rc'}}}"#,
        b"*3\r\n:3\r\n*5\r\n$2\r\nhi\r\n*2\r\n:10\r\n:1\r\n:3\r\n*1\r\n:1\r\n*2\r\n$1\r\na\r\n$3\r\n1.5\r\n*2\r\n*4\r\n*4\r\n:9007199254740992\r\n$0\r\n\r\n:1\r\n:1\r\n*3\r\n*3\r\n$-1\r\n$-1\r\n$3\r\nabc\r\n*2\r\n$1\r\n1\r\n$-1\r\n$3\r\n123\r\n-WRONG thing\r\n+FINE\r\n+a b c\r\n",
        b"*3\r\n:3\r\n*5\r\n=6\r\ntxt:hi\r\n*2\r\n:10\r\n:1\r\n:3\r\n*1\r\n:1\r\n*2\r\n$1\r\na\r\n$3\r\n1.5\r\n*2\r\n*4\r\n*4\r\n:9007199254740992\r\n$0\r\n\r\n:1\r\n:1\r\n*3\r\n*3\r\n_\r\n_\r\n$3\r\nabc\r\n*2\r\n$1\r\n1\r\n_\r\n$3\r\n123\r\n-WRONG thing\r\n+FINE\r\n+a b c\r\n",
    ),
    (
        r#"redis.setresp(3) return redis.call('zscore', 'fz:z', 'a')"#,
        b"$3\r\n1.5\r\n",
        b",1.5\r\n",
    ),
    (
        r#"return math.mininteger"#,
        b":-9223372036854775808\r\n",
        b":-9223372036854775808\r\n",
    ),
    (
        r#"return KEYS"#,
        b"*1\r\n$4\r\nfz:k\r\n",
        b"*1\r\n$4\r\nfz:k\r\n",
    ),
    (
        r#"return {{{{nil, #ARGV, 0/0, redis.call('ping'), "OK"}, {false, "\255\254"}}}}"#,
        b"*1\r\n*1\r\n*2\r\n*0\r\n*2\r\n$-1\r\n$2\r\n\xff\xfe\r\n",
        b"*1\r\n*1\r\n*2\r\n*0\r\n*2\r\n_\r\n$2\r\n\xff\xfe\r\n",
    ),
    (
        r#"return {{map={a=0/0}}, #ARGV}"#,
        b"*2\r\n*2\r\n$1\r\na\r\n:-9223372036854775808\r\n:2\r\n",
        b"*2\r\n%1\r\n$1\r\na\r\n:-9223372036854775808\r\n:2\r\n",
    ),
    (
        r#"redis.setresp(3) return {{{map={a={map=1}}}, KEYS[1]}, {err=2}, {{set='x'}, {double=math.mininteger}, "123", false}}"#,
        b"*3\r\n*2\r\n*2\r\n$1\r\na\r\n*0\r\n$4\r\nfz:k\r\n*0\r\n*4\r\n*0\r\n$20\r\n-9223372036854776000\r\n$3\r\n123\r\n:0\r\n",
        b"*3\r\n*2\r\n%1\r\n$1\r\na\r\n*0\r\n$4\r\nfz:k\r\n*0\r\n*4\r\n*0\r\n,-9223372036854776000\r\n$3\r\n123\r\n#f\r\n",
    ),
    (
        r#"return 7//2"#,
        b":3\r\n",
        b":3\r\n",
    ),
    (
        r#"return "a""#,
        b"$1\r\na\r\n",
        b"$1\r\na\r\n",
    ),
    (
        r#"return false"#,
        b"$-1\r\n",
        b"_\r\n",
    ),
    (
        r#"redis.setresp(2) return redis.call('get', KEYS[1])"#,
        b"$-1\r\n",
        b"_\r\n",
    ),
    (
        r#"redis.setresp(3) return {[1]={[1]={[1]={}}}}"#,
        b"*1\r\n*1\r\n*1\r\n*0\r\n",
        b"*1\r\n*1\r\n*1\r\n*0\r\n",
    ),
    (
        r#"redis.setresp(2) return "OK""#,
        b"$2\r\nOK\r\n",
        b"$2\r\nOK\r\n",
    ),
    (
        r#"return {double='x'}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"error({err='TABLEERR x'})"#,
        b"-TABLEERR x script: cf9d383af29399ff37b748146b58325e9f724df1, on @user_script:1.\r\n",
        b"-TABLEERR x script: cf9d383af29399ff37b748146b58325e9f724df1, on @user_script:1.\r\n",
    ),
    (
        r#"redis.setresp(2) return {{{{}}}, "", {map=1}, ARGV[1], {{{[2]=1}, KEYS[1], {nil, redis.call('ping'), redis.pcall('nosuchcommand'), 0.5, nil}, {"x\0y", 0, redis.call('get', KEYS[1]), nil}, {ARGV[1], ""}}}}"#,
        b"*5\r\n*1\r\n*1\r\n*0\r\n$0\r\n\r\n*0\r\n$5\r\nargv1\r\n*1\r\n*5\r\n*0\r\n$4\r\nfz:k\r\n*0\r\n*3\r\n$3\r\nx\x00y\r\n:0\r\n$-1\r\n*2\r\n$5\r\nargv1\r\n$0\r\n\r\n",
        b"*5\r\n*1\r\n*1\r\n*0\r\n$0\r\n\r\n*0\r\n$5\r\nargv1\r\n*1\r\n*5\r\n*0\r\n$4\r\nfz:k\r\n*0\r\n*3\r\n$3\r\nx\x00y\r\n:0\r\n_\r\n*2\r\n$5\r\nargv1\r\n$0\r\n\r\n",
    ),
    (
        r#"return pcall(function() return redis.call('incr', 'fz:str') end)"#,
        b"$-1\r\n",
        b"_\r\n",
    ),
    (
        r#"redis.setresp(2) return redis.call('incr', 'fz:n')"#,
        b":1\r\n",
        b":1\r\n",
    ),
    (
        r#"return redis.call('zrange', 'fz:z', 0, -1, 'withscores')"#,
        b"*2\r\n$1\r\na\r\n$3\r\n1.5\r\n",
        b"*2\r\n$1\r\na\r\n$3\r\n1.5\r\n",
    ),
    (
        r#"redis.setresp(2) return {err=2}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return {double=0/0}"#,
        b"$3\r\nnan\r\n",
        b",nan\r\n",
    ),
    (
        r#"redis.setresp(2) return {redis.call('hget', 'fz:h', 'a'), {{{x=1, false}}, {"hello world", {"OK", nil, true, "123", redis.error_reply('plain')}}}, true, redis.call('get', KEYS[1]), {{{map=1}}, {set={b=true}}, {nil, redis.error_reply('MYERR oops'), {1, nil, 3}}}}"#,
        b"*5\r\n$1\r\n1\r\n*2\r\n*1\r\n*1\r\n$-1\r\n*2\r\n$11\r\nhello world\r\n*1\r\n$2\r\nOK\r\n:1\r\n$-1\r\n*3\r\n*1\r\n*0\r\n*1\r\n$1\r\nb\r\n*0\r\n",
        b"*5\r\n$1\r\n1\r\n*2\r\n*1\r\n*1\r\n_\r\n*2\r\n$11\r\nhello world\r\n*1\r\n$2\r\nOK\r\n:1\r\n_\r\n*3\r\n*1\r\n*0\r\n~1\r\n$1\r\nb\r\n*0\r\n",
    ),
    (
        r#"return """#,
        b"$0\r\n\r\n",
        b"$0\r\n\r\n",
    ),
    (
        r#"redis.setresp(3) return {{{{}, {nil, 2}, {big_number='1234567890123456789'}, 3.0}}, {{0.5, {big_number=5}}, {}}, {ok=1}, {map={a={verbatim_string={format='txt', string='hi'}}}}}"#,
        b"*4\r\n*1\r\n*4\r\n*0\r\n*0\r\n$19\r\n1234567890123456789\r\n:3\r\n*2\r\n*2\r\n:0\r\n*0\r\n*0\r\n*0\r\n*2\r\n$1\r\na\r\n$2\r\nhi\r\n",
        b"*4\r\n*1\r\n*4\r\n*0\r\n*0\r\n(1234567890123456789\r\n:3\r\n*2\r\n*2\r\n:0\r\n*0\r\n*0\r\n*0\r\n%1\r\n$1\r\na\r\n=6\r\ntxt:hi\r\n",
    ),
    (
        r#"return {{x=1, "a"}, "hello world", "\255\254", redis.call('ping')}"#,
        b"*4\r\n*1\r\n$1\r\na\r\n$11\r\nhello world\r\n$2\r\n\xff\xfe\r\n+PONG\r\n",
        b"*4\r\n*1\r\n$1\r\na\r\n$11\r\nhello world\r\n$2\r\n\xff\xfe\r\n+PONG\r\n",
    ),
    (
        r#"return -1/0"#,
        b":-9223372036854775808\r\n",
        b":-9223372036854775808\r\n",
    ),
    (
        r#"redis.setresp(3) return {{[2]=1}, {{{}, {big_number='1234567890123456789'}}}, nil, "ERR custom", {1, nil, 3}}"#,
        b"*2\r\n*0\r\n*1\r\n*2\r\n*0\r\n$19\r\n1234567890123456789\r\n",
        b"*2\r\n*0\r\n*1\r\n*2\r\n*0\r\n(1234567890123456789\r\n",
    ),
    (
        r#"redis.setresp(2) return {{{{verbatim_string={format=1, string='hi'}}, ok2='z'}, 7/2, {ok='a\nb\rc'}, {false}}, -2.5, {1, nil, 3}}"#,
        b"-ERR verbatim_string.format must be a string\r\n",
        b"-ERR verbatim_string.format must be a string\r\n",
    ),
    (
        r#"return {map={a={1, nil, 3}}}"#,
        b"*2\r\n$1\r\na\r\n*1\r\n:1\r\n",
        b"%1\r\n$1\r\na\r\n*1\r\n:1\r\n",
    ),
    (
        r#"return true"#,
        b":1\r\n",
        b":1\r\n",
    ),
    (
        r#"redis.setresp(3) return {{0.5}}"#,
        b"*1\r\n*1\r\n:0\r\n",
        b"*1\r\n*1\r\n:0\r\n",
    ),
    (
        r#"x = 1 return 1"#,
        b"-ERR user_script:1: Attempt to modify a readonly table script: a9510e78cfea4842ff709c1b51e9d001e7d13797, on @user_script:1.\r\n",
        b"-ERR user_script:1: Attempt to modify a readonly table script: a9510e78cfea4842ff709c1b51e9d001e7d13797, on @user_script:1.\r\n",
    ),
    (
        r#"return {redis.call('zscore', 'fz:z', 'a'), {}}"#,
        b"*2\r\n$3\r\n1.5\r\n*0\r\n",
        b"*2\r\n$3\r\n1.5\r\n*0\r\n",
    ),
    (
        r#"redis.setresp(3) return {{err=2}, math.mininteger}"#,
        b"*2\r\n*0\r\n:-9223372036854775808\r\n",
        b"*2\r\n*0\r\n:-9223372036854775808\r\n",
    ),
    (
        r#"redis.setresp(3) return {{set='x'}}"#,
        b"*1\r\n*0\r\n",
        b"*1\r\n*0\r\n",
    ),
    (
        r#"return "line\r\nbreak""#,
        b"$11\r\nline\r\nbreak\r\n",
        b"$11\r\nline\r\nbreak\r\n",
    ),
    (
        r#"redis.setresp(2) return 1e20"#,
        b":-9223372036854775808\r\n",
        b":-9223372036854775808\r\n",
    ),
    (
        r#"redis.setresp(2) return {big_number='1234567890123456789'}"#,
        b"$19\r\n1234567890123456789\r\n",
        b"(1234567890123456789\r\n",
    ),
    (
        r#"redis.setresp(2) return {"", {set='x'}, {"123", ok2='z'}, {{set='x'}, false, {{big_number=5}, {[1]={[1]={[1]=redis.call('get', 'fz:none')}}}, {true}}, {{0.5, true, "123", nil}, {redis.error_reply('MYERR oops')}, {1/0}, redis.error_reply('plain')}, {}}, {redis.call('time')[1] and 1}}"#,
        b"*5\r\n$0\r\n\r\n*0\r\n*1\r\n$3\r\n123\r\n*5\r\n*0\r\n$-1\r\n*3\r\n*0\r\n*1\r\n*1\r\n*1\r\n$-1\r\n*1\r\n:1\r\n*4\r\n*3\r\n:0\r\n:1\r\n$3\r\n123\r\n*1\r\n-MYERR oops\r\n*1\r\n:-9223372036854775808\r\n-ERR plain\r\n*0\r\n*1\r\n:1\r\n",
        b"*5\r\n$0\r\n\r\n*0\r\n*1\r\n$3\r\n123\r\n*5\r\n*0\r\n_\r\n*3\r\n*0\r\n*1\r\n*1\r\n*1\r\n_\r\n*1\r\n:1\r\n*4\r\n*3\r\n:0\r\n:1\r\n$3\r\n123\r\n*1\r\n-MYERR oops\r\n*1\r\n:-9223372036854775808\r\n-ERR plain\r\n*0\r\n*1\r\n:1\r\n",
    ),
    (
        r#"return nil"#,
        b"$-1\r\n",
        b"_\r\n",
    ),
    (
        r#"return redis.pcall('incr', 'fz:str')"#,
        b"-ERR value is not an integer or out of range\r\n",
        b"-ERR value is not an integer or out of range\r\n",
    ),
    (
        r#"return redis.call('hget', 'fz:h', 'a')"#,
        b"$1\r\n1\r\n",
        b"$1\r\n1\r\n",
    ),
    (
        r#"redis.setresp(3) return {{{redis.call('hget', 'fz:h', 'a'), {"ERR custom", #ARGV}, {double='x'}}, true, {{err="OK"}, {2^53, false, redis.call('hmget', 'fz:h', 'a', 'zz')}}}, "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", {err=ARGV[1]}}"#,
        b"*3\r\n*3\r\n*3\r\n$1\r\n1\r\n*2\r\n$10\r\nERR custom\r\n:2\r\n*0\r\n:1\r\n*2\r\n-OK\r\n*3\r\n:9007199254740992\r\n:0\r\n*1\r\n$1\r\n1\r\n$40\r\nzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz\r\n-argv1\r\n",
        b"*3\r\n*3\r\n*3\r\n$1\r\n1\r\n*2\r\n$10\r\nERR custom\r\n:2\r\n*0\r\n#t\r\n*2\r\n-OK\r\n*3\r\n:9007199254740992\r\n#f\r\n*1\r\n$1\r\n1\r\n$40\r\nzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz\r\n-argv1\r\n",
    ),
    (
        r#"return "ERR custom""#,
        b"$10\r\nERR custom\r\n",
        b"$10\r\nERR custom\r\n",
    ),
    (
        r#"return 3.0"#,
        b":3\r\n",
        b":3\r\n",
    ),
    (
        r#"return {big_number=5}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"redis.setresp(3) return "123""#,
        b"$3\r\n123\r\n",
        b"$3\r\n123\r\n",
    ),
    (
        r#"return {set='x'}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"redis.setresp(2) return "123""#,
        b"$3\r\n123\r\n",
        b"$3\r\n123\r\n",
    ),
    (
        r#"redis.setresp(2) return {{{ok=ARGV[1]}}, nil, "OK", true, {}}"#,
        b"*1\r\n*1\r\n+argv1\r\n",
        b"*1\r\n*1\r\n+argv1\r\n",
    ),
    (
        r#"redis.setresp(3) return 2^53"#,
        b":9007199254740992\r\n",
        b":9007199254740992\r\n",
    ),
    (
        r#"return {KEYS[1], ARGV[2], #KEYS, #ARGV}"#,
        b"*4\r\n$4\r\nfz:k\r\n$5\r\nargv2\r\n:1\r\n:2\r\n",
        b"*4\r\n$4\r\nfz:k\r\n$5\r\nargv2\r\n:1\r\n:2\r\n",
    ),
    (
        r#"return type(getmetatable(_G).__index)"#,
        b"$8\r\nfunction\r\n",
        b"$8\r\nfunction\r\n",
    ),
    (
        r#"return {map={a={ok='a\nb\rc'}}}"#,
        b"*2\r\n$1\r\na\r\n+a b c\r\n",
        b"%1\r\n$1\r\na\r\n+a b c\r\n",
    ),
    (
        r#"redis.setresp(2) return {map={a="a"}}"#,
        b"*2\r\n$1\r\na\r\n$1\r\na\r\n",
        b"%1\r\n$1\r\na\r\n$1\r\na\r\n",
    ),
    (
        r#"return type(_G.redis)"#,
        b"$5\r\ntable\r\n",
        b"$5\r\ntable\r\n",
    ),
    (
        r#"return undefined_global"#,
        // With its place, as Redis 8.12 answers it byte for byte (#1054).
        b"-ERR user_script:1: Script attempted to access nonexistent global variable 'undefined_global' script: 66079c13a0dbe54bee8cb53ac72311504271983b, on @user_script:1.\r\n",
        b"-ERR user_script:1: Script attempted to access nonexistent global variable 'undefined_global' script: 66079c13a0dbe54bee8cb53ac72311504271983b, on @user_script:1.\r\n",
    ),
    (
        r#"return cjson.encode({1,2})"#,
        b"$5\r\n[1,2]\r\n",
        b"$5\r\n[1,2]\r\n",
    ),
    (
        r#"redis.setresp(3) return redis.pcall('incr', 'fz:str')"#,
        b"-ERR value is not an integer or out of range\r\n",
        b"-ERR value is not an integer or out of range\r\n",
    ),
    (
        r#"return {nil, {{}, {0/0, "line\r\nbreak", {redis.call('get', 'fz:none'), false, redis.call('zscore', 'fz:z', 'a')}}, {verbatim_string={format=1, string='hi'}}}, redis.call('type', 'fz:h')}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return {{verbatim_string={format=1, string='hi'}}, "a"}"#,
        b"-ERR verbatim_string.format must be a string\r\n",
        b"-ERR verbatim_string.format must be a string\r\n",
    ),
    (
        r#"redis.setresp(3) return 1/0"#,
        b":-9223372036854775808\r\n",
        b":-9223372036854775808\r\n",
    ),
    (
        r#"return redis.call('incr', 'fz:str')"#,
        b"-ERR value is not an integer or out of range\r\n",
        b"-ERR value is not an integer or out of range\r\n",
    ),
    (
        r#"redis.setresp(3) return {{big_number='1234567890123456789'}}"#,
        b"*1\r\n$19\r\n1234567890123456789\r\n",
        b"*1\r\n(1234567890123456789\r\n",
    ),
    (
        r#"redis.setresp(2) return {}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return {err='WRONG thing'}"#,
        b"-WRONG thing\r\n",
        b"-WRONG thing\r\n",
    ),
    (
        r#"return {x=1, {1, nil, 3}}"#,
        b"*1\r\n*1\r\n:1\r\n",
        b"*1\r\n*1\r\n:1\r\n",
    ),
    (
        r#"return redis.call('mget', KEYS[1], 'fz:none', 'fz:str')"#,
        b"*3\r\n$-1\r\n$-1\r\n$3\r\nabc\r\n",
        b"*3\r\n_\r\n_\r\n$3\r\nabc\r\n",
    ),
    (
        r#"return {{double='x'}, {true, {"hello world"}}}"#,
        b"*2\r\n*0\r\n*2\r\n:1\r\n*1\r\n$11\r\nhello world\r\n",
        b"*2\r\n*0\r\n*2\r\n:1\r\n*1\r\n$11\r\nhello world\r\n",
    ),
    (
        r#"redis.setresp(2) return {{}, {x=1, {"\255\254", {false, redis.call('zscore', 'fz:z', 'a'), true, true, ""}, KEYS[1]}}, redis.call('time')[1] and 1}"#,
        b"*3\r\n*0\r\n*1\r\n*3\r\n$2\r\n\xff\xfe\r\n*5\r\n$-1\r\n$3\r\n1.5\r\n:1\r\n:1\r\n$0\r\n\r\n$4\r\nfz:k\r\n:1\r\n",
        b"*3\r\n*0\r\n*1\r\n*3\r\n$2\r\n\xff\xfe\r\n*5\r\n_\r\n$3\r\n1.5\r\n:1\r\n:1\r\n$0\r\n\r\n$4\r\nfz:k\r\n:1\r\n",
    ),
    (
        r#"redis.setresp(3) return {{KEYS[1], nil, {ok=KEYS[1]}, {{redis.call('smembers', 'fz:s1')}, {set={b=true}}, nil}, {set={b=true}}}, {{{nil, redis.error_reply('plain'), nil, 1e20}, {"", ok2='z'}, {tonumber('10'), "123"}}, {redis.call('hgetall', 'fz:h')}, {{}, {2^63}}}, 1e20, 7//2}"#,
        b"*4\r\n*1\r\n$4\r\nfz:k\r\n*3\r\n*3\r\n*0\r\n*1\r\n$0\r\n\r\n*2\r\n:10\r\n$3\r\n123\r\n*1\r\n*2\r\n$1\r\na\r\n$1\r\n1\r\n*2\r\n*0\r\n*1\r\n:-9223372036854775808\r\n:-9223372036854775808\r\n:3\r\n",
        b"*4\r\n*1\r\n$4\r\nfz:k\r\n*3\r\n*3\r\n*0\r\n*1\r\n$0\r\n\r\n*2\r\n:10\r\n$3\r\n123\r\n*1\r\n%1\r\n$1\r\na\r\n$1\r\n1\r\n*2\r\n*0\r\n*1\r\n:-9223372036854775808\r\n:-9223372036854775808\r\n:3\r\n",
    ),
    (
        r#"return "hello world""#,
        b"$11\r\nhello world\r\n",
        b"$11\r\nhello world\r\n",
    ),
    (
        r#"redis.setresp(3) return {false, "hello world"}"#,
        b"*2\r\n:0\r\n$11\r\nhello world\r\n",
        b"*2\r\n#f\r\n$11\r\nhello world\r\n",
    ),
    (
        r#"return os.clock() >= 0"#,
        b":1\r\n",
        b":1\r\n",
    ),
    (
        r#"redis.setresp(2) return {false, {{false, {nil, 0, false, nil, 2^53}, {1, nil, 3}, {true, true, nil, "", false}, false}}, nil}"#,
        b"*2\r\n$-1\r\n*1\r\n*5\r\n$-1\r\n*0\r\n*1\r\n:1\r\n*2\r\n:1\r\n:1\r\n$-1\r\n",
        b"*2\r\n_\r\n*1\r\n*5\r\n_\r\n*0\r\n*1\r\n:1\r\n*2\r\n:1\r\n:1\r\n_\r\n",
    ),
    (
        r#"return {big_number='1234567890123456789'}"#,
        b"$19\r\n1234567890123456789\r\n",
        b"(1234567890123456789\r\n",
    ),
    (
        r#"return {double=3.0}"#,
        b"$1\r\n3\r\n",
        b",3\r\n",
    ),
    (
        r#"redis.setresp(3) return redis.call('type', 'fz:h')"#,
        b"+hash\r\n",
        b"+hash\r\n",
    ),
    (
        r#"return {nil, {{ok="ERR custom"}, {true, 0}}, {{}, redis.call('lrange', 'fz:l', 0, -1), {big_number='1234567890123456789'}, {set='x'}, {big_number=5}}}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return {{x=1, redis.call('type', 'fz:h')}, true, false, #ARGV}"#,
        b"*4\r\n*1\r\n+hash\r\n:1\r\n$-1\r\n:2\r\n",
        b"*4\r\n*1\r\n+hash\r\n:1\r\n_\r\n:2\r\n",
    ),
    (
        r#"redis.setresp(2) return {nil, 2}"#,
        b"*0\r\n",
        b"*0\r\n",
    ),
    (
        r#"return {{verbatim_string={format='txt', string='hi'}}}"#,
        b"*1\r\n$2\r\nhi\r\n",
        b"*1\r\n=6\r\ntxt:hi\r\n",
    ),
];

// ── Where a script's error happened (#1054) ───────────────────────────────────
//
// As Redis 8.12 answers, with Lua 5.4's own wording kept: a script compiled by
// `EVAL` that does not compile is reported as `SCRIPT LOAD` reports it, and an
// error raised while it runs names the line it happened on, and the line it
// left the script from in the `script: …, on @user_script:N.` tail.

const SYNTAX_ON_3: &str = "local a = 1\nlocal b = 2\nreturn a +";
const STRAY_ON_4: &str = "local a = 1\nlocal b = 2\nreturn a + b\nLUA";
const NIL_ARITHMETIC_ON_3: &str = "local a = 1\nlocal b = nil\nreturn a + b";

/// `EVAL`, again from the cache, and `EVAL_RO` of a script that does not
/// compile: `SCRIPT LOAD`'s error, with the line.
#[test]
fn eval_compile_errors_name_their_line_as_script_load_does() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let expected =
        "ERR Error compiling script (new function): user_script:3: unexpected symbol near <eof>";
    assert_eq!(
        c.cmds(&["SCRIPT", "LOAD", SYNTAX_ON_3]).as_error(),
        expected
    );
    assert_eq!(c.cmds(&["EVAL", SYNTAX_ON_3, "0"]).as_error(), expected);
    assert_eq!(c.cmds(&["EVAL", SYNTAX_ON_3, "0"]).as_error(), expected);
    assert_eq!(c.cmds(&["EVAL_RO", SYNTAX_ON_3, "0"]).as_error(), expected);

    assert_eq!(
        c.cmds(&["EVAL", STRAY_ON_4, "0"]).as_error(),
        "ERR Error compiling script (new function): user_script:4: <eof> expected near 'LUA'"
    );
}

/// A runtime error names its line, and the tail the same one, however the
/// script is run.
#[test]
fn eval_runtime_errors_keep_their_line() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let sha = c
        .cmds(&["SCRIPT", "LOAD", NIL_ARITHMETIC_ON_3])
        .as_str()
        .to_string();
    let expected = format!(
        "ERR user_script:3: attempt to perform arithmetic on a nil value (local 'b') \
         script: {sha}, on @user_script:3."
    );
    for run in [
        vec!["EVAL", NIL_ARITHMETIC_ON_3, "0"],
        vec!["EVAL", NIL_ARITHMETIC_ON_3, "0"],
        vec!["EVALSHA", sha.as_str(), "0"],
        vec!["EVAL_RO", NIL_ARITHMETIC_ON_3, "0"],
        vec!["EVALSHA_RO", sha.as_str(), "0"],
    ] {
        assert_eq!(c.cmds(&run).as_error(), expected, "{}", run[0]);
    }

    for (script, message, line) in [
        ("local x = 1\nerror('boom')", "boom", 2),
        ("local x = 1\nerror(42)", "42", 2),
        ("local x\nx()", "attempt to call a nil value (local 'x')", 2),
    ] {
        let sha = c.cmds(&["SCRIPT", "LOAD", script]).as_str().to_string();
        assert_eq!(
            c.cmds(&["EVAL", script, "0"]).as_error(),
            format!("ERR user_script:{line}: {message} script: {sha}, on @user_script:{line}."),
            "{script}"
        );
    }
}

/// An error caught by `pcall` and raised again: `error(e)` puts the line it
/// is raised on before the one it carries, `error(e, 0)` keeps only that one;
/// either way the tail names where it left the script, as Redis's does.
#[test]
fn an_error_caught_by_pcall_and_raised_again_keeps_its_line() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let caught = "local ok, e = pcall(function()\n  local x\n  return x + 1\nend)\n";
    for (raise, expected_head) in [
        (
            "error(e)",
            "ERR user_script:5: user_script:3: attempt to perform arithmetic on a nil value (local 'x')",
        ),
        (
            "error(e, 0)",
            "ERR user_script:3: attempt to perform arithmetic on a nil value (local 'x')",
        ),
    ] {
        let script = format!("{caught}{raise}");
        let sha = c.cmds(&["SCRIPT", "LOAD", &script]).as_str().to_string();
        assert_eq!(
            c.cmds(&["EVAL", &script, "0"]).as_error(),
            format!("{expected_head} script: {sha}, on @user_script:5."),
            "{raise}"
        );
    }
}

/// `FCALL`: the line in the library, counted from its `#!lua` line, under
/// Redis's name for a library's code, and the function's name in the tail.
#[test]
fn fcall_errors_name_the_line_of_the_library() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let library = "#!lua name=lib1054\n\
                   local function f(keys, args)\n\
                   \x20 local b = nil\n\
                   \x20 return 1 + b\n\
                   end\n\
                   local function g(keys, args)\n\
                   \x20 error('fboom')\n\
                   end\n\
                   redis.register_function('f1054', f)\n\
                   redis.register_function('g1054', g)\n";
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", library]).as_str(), "lib1054");
    assert_eq!(
        c.cmds(&["FCALL", "f1054", "0"]).as_error(),
        "ERR user_function:4: attempt to perform arithmetic on a nil value (local 'b') \
         script: f1054, on @user_function:4."
    );
    assert_eq!(
        c.cmds(&["FCALL", "g1054", "0"]).as_error(),
        "ERR user_function:7: fboom script: g1054, on @user_function:7."
    );

    // Loading a library: its lines are counted from the shebang line too.
    let failing = "#!lua name=fail1054\nlocal x = nil\nreturn x + 1\n";
    assert_eq!(
        c.cmds(&["FUNCTION", "LOAD", failing]).as_error(),
        "ERR Error registering functions: user_function:3: attempt to perform arithmetic on a nil value (local 'x')"
    );

    let broken = "#!lua name=bad1054\nlocal x = 1\nredis.register_function('b', function() return 1 end)\nreturn +\n";
    assert_eq!(
        c.cmds(&["FUNCTION", "LOAD", broken]).as_error(),
        "ERR Error compiling function: user_function:4: unexpected symbol near '+'"
    );
}

/// What a script makes an error of itself carries no line of its own, as in
/// Redis, and stays as it was.
#[test]
fn errors_a_script_builds_stay_as_they_are() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "notint", "abc"]);

    let reply = "local x = 1\nreturn redis.error_reply('MY custom error')";
    assert_eq!(c.cmds(&["EVAL", reply, "0"]).as_error(), "MY custom error");

    let table = "local x = 1\nerror({err = 'MY table error'})";
    let sha = c.cmds(&["SCRIPT", "LOAD", table]).as_str().to_string();
    assert_eq!(
        c.cmds(&["EVAL", table, "0"]).as_error(),
        format!("MY table error script: {sha}, on @user_script:2.")
    );

    let returned = "local t = redis.pcall('INCR', KEYS[1])\nreturn t";
    assert_eq!(
        c.cmds(&["EVAL", returned, "1", "notint"]).as_error(),
        "ERR value is not an integer or out of range"
    );
    let raised = "local t = redis.pcall('INCR', KEYS[1])\nerror(t)";
    let sha = c.cmds(&["SCRIPT", "LOAD", raised]).as_str().to_string();
    assert_eq!(
        c.cmds(&["EVAL", raised, "1", "notint"]).as_error(),
        format!("ERR value is not an integer or out of range script: {sha}, on @user_script:2.")
    );
}

// ── #1055 review: what a script's error replies, and how it is counted ───────

/// The SHA1 `SCRIPT LOAD` gives a script, as the tail of its error names it.
fn sha_of(c: &mut Conn, script: &str) -> String {
    c.cmds(&["SCRIPT", "LOAD", script]).as_str().to_string()
}

/// The error a script replies, with `{sha}` in `expected` for its SHA1.
fn assert_script_error(c: &mut Conn, script: &str, args: &[&str], expected: &str) {
    let sha = sha_of(c, script);
    let mut cmd = vec!["EVAL", script];
    cmd.extend_from_slice(args);
    assert_eq!(
        c.cmds(&cmd).as_error(),
        expected.replace("{sha}", &sha),
        "{script}"
    );
}

/// An error's reply begins `ERR`, whatever the message raised begins with,
/// as Redis's message handler makes it: `error('MYERR bad')` is no longer a
/// `MYERR` reply.
#[test]
fn an_error_s_reply_begins_err_as_in_redis() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "notint", "abc"]);

    assert_script_error(
        &mut c,
        "error('MYERR bad')",
        &["0"],
        "ERR user_script:1: MYERR bad script: {sha}, on @user_script:1.",
    );
    assert_script_error(
        &mut c,
        "error('MYERR bad', 0)",
        &["0"],
        "ERR MYERR bad script: {sha}, on @user_script:1.",
    );
    // A `redis.call` error caught, and raised again as it is.
    assert_script_error(
        &mut c,
        "local ok, e = pcall(redis.call, 'INCR', KEYS[1])\nerror(e, 0)",
        &["1", "notint"],
        "ERR ERR value is not an integer or out of range script: {sha}, on @user_script:2.",
    );
}

/// A script's error is counted once, under the code its reply has: `ERR`
/// for what Lua raised, a script's own for `redis.error_reply`. Redis 8.12
/// counts these five the same.
#[test]
fn script_errors_count_once_in_errorstats() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "notint", "abc"]);
    c.cmds(&["CONFIG", "RESETSTAT"]);

    for (script, args) in [
        ("local a = 1\nreturn a + nil", &["0"][..]),
        ("return +", &["0"]),
        ("error('MYERR x')", &["0"]),
        ("return redis.call('INCR', KEYS[1])", &["1", "notint"]),
        ("return redis.error_reply('MYCODE y')", &["0"]),
    ] {
        let mut cmd = vec!["EVAL", script];
        cmd.extend_from_slice(args);
        c.cmds(&cmd).as_error();
    }
    let info = |c: &mut Conn, section: &str| match c.cmds(&["INFO", section]) {
        RespValue::Bulk(b) => String::from_utf8(b).unwrap(),
        other => panic!("{other:?}"),
    };
    let errorstats = info(&mut c, "errorstats");
    assert!(
        errorstats.contains("errorstat_ERR:count=4\r\n"),
        "{errorstats}"
    );
    assert!(
        errorstats.contains("errorstat_MYCODE:count=1\r\n"),
        "{errorstats}"
    );
    let stats = info(&mut c, "stats");
    assert!(stats.contains("total_error_replies:5\r\n"), "{stats}");
}

/// What a script catches of `error` given a number is what it catches in
/// Redis: with a level, a string with the place before it; at level 0, the
/// number.
#[test]
fn a_number_error_caught_is_what_redis_s_lua_gives() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (raise, kind, text) in [
        ("pcall(error, 42)", "string", "42"),
        (
            "pcall(function() error(42) end)",
            "string",
            "user_script:1: 42",
        ),
        ("pcall(error, 42, 0)", "number", "42"),
    ] {
        let script = format!("local ok, e = {raise} return {{type(e), tostring(e)}}");
        match c.cmds(&["EVAL", &script, "0"]) {
            RespValue::Array(items) => {
                assert_eq!(items[0].as_str(), kind, "{raise}");
                assert_eq!(items[1].as_str(), text, "{raise}");
            }
            other => panic!("{raise}: {other:?}"),
        }
    }
}

// ── #1055 review, second part: values, numbers and frames as Redis has them ──

/// `error` reads a number as Lua 5.1 does: as a string with the place
/// before it, written `%.14g` (`10/2` is `5`, not 5.4's `5.0`); at level 0
/// the reply writes it so too. What a script catches is what it would
/// catch in Redis.
#[test]
fn error_reads_a_number_as_lua_51_does() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Caught with a level: the string 5.1 makes of it.
    match c.cmds(&[
        "EVAL",
        "local ok, e = pcall(error, 10/2) return {type(e), e}",
        "0",
    ]) {
        RespValue::Array(items) => {
            assert_eq!(items[0].as_str(), "string");
            assert_eq!(items[1].as_str(), "5");
        }
        other => panic!("{other:?}"),
    }

    for (script, expected) in [
        (
            "local x = 1\nerror(10/2)",
            "ERR user_script:2: 5 script: {sha}, on @user_script:2.",
        ),
        (
            "local x = 1\nerror(10/2, 0)",
            "ERR 5 script: {sha}, on @user_script:2.",
        ),
        (
            "error(-0.0)",
            "ERR user_script:1: -0 script: {sha}, on @user_script:1.",
        ),
        (
            "error(1e20)",
            "ERR user_script:1: 1e+20 script: {sha}, on @user_script:1.",
        ),
        (
            "error(0.1)",
            "ERR user_script:1: 0.1 script: {sha}, on @user_script:1.",
        ),
    ] {
        assert_script_error(&mut c, script, &["0"], expected);
    }
}

/// `error` given something that is not a string (or given nothing): what
/// Redis's `tostring` says of it, and the line it was raised on.
#[test]
fn error_with_a_value_that_is_not_a_string_names_where_it_was_raised() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "notint", "abc"]);

    for (raise, said) in [
        ("error(42, 0)", "42"),
        ("error(nil)", "nil"),
        ("error(true)", "true"),
        ("error(false)", "false"),
        ("error()", "nil"),
    ] {
        assert_script_error(
            &mut c,
            &format!("local x = 1\n{raise}"),
            &["0"],
            &format!("ERR {said} script: {{sha}}, on @user_script:2."),
        );
    }
    // A field of what `pcall` caught that is not there.
    assert_script_error(
        &mut c,
        "local ok, e = pcall(redis.call, 'INCR', KEYS[1])\nerror(e.err, 0)",
        &["1", "notint"],
        "ERR nil script: {sha}, on @user_script:2.",
    );
}

/// Where Redis's message handler finds an error raised through other
/// functions: one frame past `error`, which is `=[C]:-1` when `error` was
/// called by a C function (`string.gsub(s, p, error)`), and the line a
/// coroutine or a `pcall`/`xpcall` that caught the error raises it again on.
#[test]
fn an_error_raised_through_other_functions_is_placed_as_in_redis() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let caught = "local ok, e = xpcall(function()\n  local x\n  return x + 1\nend, function(m) return m end)\n";
    for (script, expected) in [
        (
            "local x = 1\nreturn string.gsub('abc', 'b', error)".to_string(),
            "ERR b script: {sha}, on =[C]:-1.",
        ),
        (
            "local t = {3, 1, 2}\ntable.sort(t, function(a, b) error('sboom') end)".to_string(),
            "ERR user_script:2: sboom script: {sha}, on @user_script:2.",
        ),
        (
            "local f = coroutine.wrap(function()\n  error('cboom')\nend)\nf()".to_string(),
            "ERR user_script:4: user_script:2: cboom script: {sha}, on @user_script:4.",
        ),
        (
            "local f = coroutine.wrap(function()\n  local b\n  return 1 + b\nend)\nf()".to_string(),
            "ERR user_script:5: user_script:3: attempt to perform arithmetic on a nil value \
             (local 'b') script: {sha}, on @user_script:5.",
        ),
        (
            format!("{caught}error(e)"),
            "ERR user_script:5: user_script:3: attempt to perform arithmetic on a nil value \
             (local 'x') script: {sha}, on @user_script:5.",
        ),
        (
            format!("{caught}error(e, 0)"),
            "ERR user_script:3: attempt to perform arithmetic on a nil value (local 'x') \
             script: {sha}, on @user_script:5.",
        ),
    ] {
        assert_script_error(&mut c, &script, &["0"], expected);
    }
}

/// A message's line breaks are spaces in the reply, which is one line.
#[test]
fn an_error_message_is_one_line_of_the_reply() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert_script_error(
        &mut c,
        r"local x = 1
error('first\nsecond')",
        &["0"],
        "ERR user_script:2: first second script: {sha}, on @user_script:2.",
    );
    assert_script_error(
        &mut c,
        r"local x = 1
error('first\r\nsecond')",
        &["0"],
        "ERR user_script:2: first  second script: {sha}, on @user_script:2.",
    );
}

/// `attempt to index a nil value` reads the same raised where it happened
/// and caught and raised again.
#[test]
fn a_nil_index_error_reads_the_same_raised_again() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let caught = "local ok, e = pcall(function()\n  local t\n  return t.x\nend)\n";
    for (script, expected) in [
        (
            "local t\nreturn t.x".to_string(),
            "ERR user_script:2: attempt to index a nil value script: {sha}, on @user_script:2.",
        ),
        (
            format!("{caught}error(e, 0)"),
            "ERR user_script:3: attempt to index a nil value script: {sha}, on @user_script:5.",
        ),
        (
            format!("{caught}error(e)"),
            "ERR user_script:5: user_script:3: attempt to index a nil value script: {sha}, \
             on @user_script:5.",
        ),
    ] {
        assert_script_error(&mut c, &script, &["0"], expected);
    }
}

/// Lines are counted from a `#!lua` first line, in a script as in a
/// library (one that ends in CRLF too); `FCALL_RO` and a table error from a
/// function name `@user_function`.
#[test]
fn lines_count_from_the_shebang_and_functions_name_user_function() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert_script_error(
        &mut c,
        "#!lua flags=no-writes\nlocal b = nil\nreturn 1 + b",
        &["0"],
        "ERR user_script:3: attempt to perform arithmetic on a nil value (local 'b') \
         script: {sha}, on @user_script:3.",
    );

    let library = [
        "#!lua name=rv1054",
        "local function ro(keys, args)",
        "  local b = nil",
        "  return 1 + b",
        "end",
        "local function t(keys, args)",
        "  error({err = 'MY table error'})",
        "end",
        "redis.register_function{function_name = 'ro1054', callback = ro, flags = {'no-writes'}}",
        "redis.register_function('t1054', t)",
        "",
    ]
    .join("\n");
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", &library]).as_str(), "rv1054");
    assert_eq!(
        c.cmds(&["FCALL_RO", "ro1054", "0"]).as_error(),
        "ERR user_function:4: attempt to perform arithmetic on a nil value (local 'b') \
         script: ro1054, on @user_function:4."
    );
    assert_eq!(
        c.cmds(&["FCALL", "t1054", "0"]).as_error(),
        "MY table error script: t1054, on @user_function:7."
    );

    let crlf = [
        "#!lua name=crlf1054",
        "local function f(keys, args)",
        "  local b = nil",
        "  return 1 + b",
        "end",
        "redis.register_function('crlf1054', f)",
        "",
    ]
    .join("\r\n");
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", &crlf]).as_str(), "crlf1054");
    assert_eq!(
        c.cmds(&["FCALL", "crlf1054", "0"]).as_error(),
        "ERR user_function:4: attempt to perform arithmetic on a nil value (local 'b') \
         script: crlf1054, on @user_function:4."
    );
}

/// What a call caught and kept of an `error` is not carried into the next
/// call on the connection.
#[test]
fn a_call_after_one_that_caught_an_error_is_its_own() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert!(matches!(
        c.cmds(&["EVAL", "pcall(error, 'caught')\nreturn 1", "0"]),
        RespValue::Int(1)
    ));
    assert_script_error(
        &mut c,
        "local a = 1\nreturn a + nil",
        &["0"],
        "ERR user_script:2: attempt to perform arithmetic on a nil value script: {sha}, \
         on @user_script:2.",
    );
    assert!(matches!(
        c.cmds(&["EVAL", "pcall(error, 7, 0)\nreturn 1", "0"]),
        RespValue::Int(1)
    ));
    assert_script_error(
        &mut c,
        "local a = 1\nerror(42, 0)",
        &["0"],
        "ERR 42 script: {sha}, on @user_script:2.",
    );
}

// ── #1058 review ─────────────────────────────────────────────────────────────

/// What `pcall` catches of `error(nil)` and `error(true)` is that value, as
/// in Redis.
#[test]
fn pcall_catches_nil_and_true_as_they_were_raised() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (raise, kind, text) in [
        ("pcall(error, nil)", "nil", "nil"),
        ("pcall(error, true)", "boolean", "true"),
    ] {
        let script = format!("local ok, e = {raise} return {{type(e), tostring(e)}}");
        match c.cmds(&["EVAL", &script, "0"]) {
            RespValue::Array(items) => {
                assert_eq!(items[0].as_str(), kind, "{raise}");
                assert_eq!(items[1].as_str(), text, "{raise}");
            }
            other => panic!("{raise}: {other:?}"),
        }
    }
}

/// An infinity raised is `inf` or `-inf`, as Lua 5.1's `%.14g` writes it.
#[test]
fn error_of_an_infinity_is_inf() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (script, expected) in [
        (
            "error(1/0)",
            "ERR user_script:1: inf script: {sha}, on @user_script:1.",
        ),
        (
            "error(-1/0)",
            "ERR user_script:1: -inf script: {sha}, on @user_script:1.",
        ),
        (
            "local x = 1\nerror(1/0, 0)",
            "ERR inf script: {sha}, on @user_script:2.",
        ),
    ] {
        assert_script_error(&mut c, script, &["0"], expected);
    }
}

/// In a library, `error(nil)` and `error(42, 0)` name the function and
/// `@user_function`.
#[test]
fn fcall_error_of_a_value_that_is_not_a_string_names_user_function() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let library = [
        "#!lua name=r1058",
        "local function n(keys, args)",
        "  local x = 1",
        "  error(nil)",
        "end",
        "local function z(keys, args)",
        "  local x = 1",
        "  error(42, 0)",
        "end",
        "redis.register_function('n1058', n)",
        "redis.register_function('z1058', z)",
        "",
    ]
    .join("\n");
    assert_eq!(c.cmds(&["FUNCTION", "LOAD", &library]).as_str(), "r1058");
    assert_eq!(
        c.cmds(&["FCALL", "n1058", "0"]).as_error(),
        "ERR nil script: n1058, on @user_function:4."
    );
    assert_eq!(
        c.cmds(&["FCALL", "z1058", "0"]).as_error(),
        "ERR 42 script: z1058, on @user_function:8."
    );
}

/// `error('boom', 0)` on line 2, unwinding through a `<close>` that collects
/// and so runs what a call before it left to finalize, then starts the
/// collector again. That call stops it (`collectgarbage('stop')`): a step
/// that collected its object sooner would leave nothing to test.
const RAISE_WHILE_COLLECTING: &str = "local c <close> = setmetatable({}, {__close = function() \
                                      collectgarbage('collect') collectgarbage('restart') end})\n\
                                      error('boom', 0)";

/// A finalizer that raises while another call's error unwinds (a `<close>`
/// collects then) leaves the place that call kept.
#[test]
fn a_finalizer_raising_during_another_call_leaves_its_place() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for raised in ["error(nil)", "error(42, 0)", "error(true)"] {
        let leave = format!(
            "collectgarbage('stop') \
             local t = setmetatable({{}}, {{__gc = function() {raised} end}}) return 1"
        );
        assert!(
            matches!(c.cmds(&["EVAL", &leave, "0"]), RespValue::Int(1)),
            "{raised}"
        );
        assert_script_error(
            &mut c,
            RAISE_WHILE_COLLECTING,
            &["0"],
            "ERR boom script: {sha}, on @user_script:2.",
        );
    }
}

/// Inside `coroutine.wrap`, what is not a string is placed where it was
/// raised in the coroutine. Lua 5.4's `wrap` puts its place before a string
/// only and raises anything else as it is; Redis's, Lua 5.1's, places a
/// number too, and is a C function to its message handler, which names the
/// line of the call instead: `ERR nil … on @user_script:4.` and
/// `ERR user_script:4: 42 … on @user_script:4.` for the first and third
/// rows. A string is placed as in Redis.
#[test]
fn coroutine_wrap_places_what_is_not_a_string_inside_the_coroutine() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (raise, expected) in [
        ("error(nil)", "ERR nil script: {sha}, on @user_script:2."),
        ("error(true)", "ERR true script: {sha}, on @user_script:2."),
        ("error(42, 0)", "ERR 42 script: {sha}, on @user_script:2."),
        (
            "error(42)",
            "ERR user_script:4: user_script:2: 42 script: {sha}, on @user_script:4.",
        ),
        (
            "error('s', 0)",
            "ERR user_script:4: s script: {sha}, on @user_script:4.",
        ),
    ] {
        let script = format!("local f = coroutine.wrap(function()\n  {raise}\nend)\nf()");
        assert_script_error(&mut c, &script, &["0"], expected);
    }
}

// ── #1058 review, points 5 to 7 ──────────────────────────────────────────────

/// A message a script wrote itself that begins `attempt to index a nil
/// value` is replied whole, as Redis replies it; only the note Lua adds
/// after its own message is cut.
#[test]
fn a_script_s_own_nil_index_message_is_replied_whole() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (script, expected) in [
        (
            "error('attempt to index a nil value: bad key x', 0)",
            "ERR attempt to index a nil value: bad key x script: {sha}, on @user_script:1.",
        ),
        (
            "error('attempt to index a nil value (local t) and more', 0)",
            "ERR attempt to index a nil value (local t) and more script: {sha}, on @user_script:1.",
        ),
        (
            "error('attempt to index a nil value', 0)",
            "ERR attempt to index a nil value script: {sha}, on @user_script:1.",
        ),
        // Lua's own: ` (local 't')`, ` (field 'a')`, cut.
        (
            "local t\nreturn t.x",
            "ERR user_script:2: attempt to index a nil value script: {sha}, on @user_script:2.",
        ),
        (
            "local t = {}\nreturn t.a.b",
            "ERR user_script:2: attempt to index a nil value script: {sha}, on @user_script:2.",
        ),
    ] {
        assert_script_error(&mut c, script, &["0"], expected);
    }
}

/// A number a table raised has as its `err` is written as Lua 5.1 writes
/// it, as Redis replies it.
#[test]
fn a_number_err_is_written_as_lua_51_writes_it() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (value, said) in [
        ("10/2", "5"),
        ("3", "3"),
        ("0.1", "0.1"),
        ("-0.0", "-0"),
        ("1e15", "1e+15"),
        ("2^53", "9.007199254741e+15"),
        ("123456789012345", "1.2345678901234e+14"),
    ] {
        assert_script_error(
            &mut c,
            &format!("error({{err = {value}}})"),
            &["0"],
            &format!("{said} script: {{sha}}, on @user_script:1."),
        );
    }
}

/// A coroutine a finalizer starts is in that finalizer too: what it raises
/// leaves the place another call kept, as the finalizer's own raise does.
#[test]
fn a_coroutine_in_a_finalizer_leaves_another_call_s_place() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for raised in ["error('inner', 0)", "error(nil)"] {
        let leave = format!(
            "collectgarbage('stop') local t = setmetatable({{}}, {{__gc = function() \
             coroutine.wrap(function() {raised} end)() end}}) return 1"
        );
        assert!(
            matches!(c.cmds(&["EVAL", &leave, "0"]), RespValue::Int(1)),
            "{raised}"
        );
        assert_script_error(
            &mut c,
            RAISE_WHILE_COLLECTING,
            &["0"],
            "ERR boom script: {sha}, on @user_script:2.",
        );
    }
}

/// So too when the `__gc` is set after `setmetatable` (`__gc = true` marks
/// the table for it), and for a coroutine `coroutine.resume` runs.
/// `getmetatable(t)` is a read-only view here, so the script keeps `mt`.
#[test]
fn a_coroutine_in_a_gc_set_later_leaves_another_call_s_place() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for started in [
        "coroutine.wrap(function() error('inner', 0) end)()",
        "coroutine.resume(coroutine.create(function() error('inner', 0) end))",
    ] {
        let leave = format!(
            "collectgarbage('stop') local mt = {{__gc = true}} \
             local t = setmetatable({{}}, mt) \
             mt.__gc = function() {started} end return 1"
        );
        assert!(
            matches!(c.cmds(&["EVAL", &leave, "0"]), RespValue::Int(1)),
            "{started}"
        );
        assert_script_error(
            &mut c,
            RAISE_WHILE_COLLECTING,
            &["0"],
            "ERR boom script: {sha}, on @user_script:2.",
        );
    }
}

/// A coroutine a finalizer made, called after that finalizer is done, is
/// not in it: what it raises is the script's.
#[test]
fn a_coroutine_a_finalizer_made_is_the_script_s_when_called_after() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for (raised, expected) in [
        ("error(nil)", "ERR nil script: {sha}, on @user_script:3."),
        (
            "error({err = 'tbl'})",
            "tbl script: {sha}, on @user_script:3.",
        ),
    ] {
        let script = format!(
            "local saved = {{}}\n\
             local mt = {{__gc = function() saved[1] = coroutine.wrap(function()\n \
             {raised}\n\
             end) end}}\n\
             local t = setmetatable({{}}, mt)\n\
             t = nil\n\
             collectgarbage('collect')\n\
             saved[1]()"
        );
        assert_script_error(&mut c, &script, &["0"], expected);
    }
}

#[test]
fn test_script_numkeys_uses_redis_integer_form() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let sha = c.cmds(&["SCRIPT", "LOAD", "return 1"]).as_str().to_string();
    for form in ["+0", "00", "-0"] {
        for args in [
            vec!["EVAL", "return 1", form],
            vec!["EVAL_RO", "return 1", form],
            vec!["EVALSHA", sha.as_str(), form],
        ] {
            assert_eq!(
                c.cmds(&args),
                RespValue::Error("ERR value is not an integer or out of range".into()),
                "{args:?}"
            );
        }
    }
    assert_eq!(c.cmds(&["EVAL", "return 1", "0"]), RespValue::Int(1));

    c.cmds(&[
        "FUNCTION",
        "LOAD",
        "REPLACE",
        "#!lua name=numkeys_form\nredis.register_function('numkeys_form_f', function() return 1 end)",
    ]);
    for form in ["+0", "00", "-0"] {
        for command in ["FCALL", "FCALL_RO"] {
            assert_eq!(
                c.cmds(&[command, "numkeys_form_f", form]),
                RespValue::Error("ERR Bad number of keys provided".into()),
                "{command} {form}"
            );
        }
    }
}

// ── Read-only library tables and globals ─────────────────────────────────────

const READ_ONLY: &str = "Attempt to modify a readonly table";

/// Ways a script might try to change a library table, a global or a
/// metatable of the server's, as statements, and what each is answered.
const WRITES_TO_WHAT_SCRIPTS_SHARE: &[(&str, &str)] = &[
    ("string.format = function() return 'x' end", READ_ONLY),
    ("string.format = nil", READ_ONLY),
    ("string.added = 1", READ_ONLY),
    ("table.insert = nil", READ_ONLY),
    ("math.floor = nil", READ_ONLY),
    ("os.clock = nil", READ_ONLY),
    ("redis.call = nil", READ_ONLY),
    ("redis.added = 1", READ_ONLY),
    ("cjson.encode = nil", READ_ONLY),
    ("cmsgpack.pack = nil", READ_ONLY),
    ("bit.band = nil", READ_ONLY),
    ("struct.pack = nil", READ_ONLY),
    ("local s = string s.format = nil", READ_ONLY),
    ("for k in pairs(string) do string[k] = nil end", READ_ONLY),
    ("tostring = nil", READ_ONLY),
    ("string = nil", READ_ONLY),
    ("redis = nil", READ_ONLY),
    ("added = 1", READ_ONLY),
    ("_G.tostring = nil", READ_ONLY),
    ("_G.added = 1", READ_ONLY),
    ("_ENV.tostring = nil", READ_ONLY),
    ("rawset(_G, 'tostring', nil)", READ_ONLY),
    ("rawset(_ENV, 'tostring', nil)", READ_ONLY),
    ("rawset(string, 'format', nil)", READ_ONLY),
    ("rawset(redis, 'call', nil)", READ_ONLY),
    ("rawset(getmetatable(''), '__index', nil)", READ_ONLY),
    ("table.insert(string, 1)", READ_ONLY),
    ("setmetatable(string, {})", READ_ONLY),
    ("setmetatable(_G, {})", READ_ONLY),
    ("setmetatable(_ENV, nil)", READ_ONLY),
    ("setmetatable(getmetatable(''), {})", READ_ONLY),
    ("getmetatable('').__index = nil", READ_ONLY),
    ("getmetatable('').__index.format = nil", READ_ONLY),
    // A library has no metatable that a script can see.
    (
        "getmetatable(string).__index.format = nil",
        "attempt to index a nil value",
    ),
    (
        "getmetatable(redis).__index.call = nil",
        "attempt to index a nil value",
    ),
    (
        "rawset(getmetatable(string), '__index', nil)",
        "table expected",
    ),
    ("getmetatable(_G).__index = nil", READ_ONLY),
    (
        "getmetatable(_G).__index.tostring = nil",
        "attempt to index a function value",
    ),
    ("getmetatable(_G).__newindex = nil", READ_ONLY),
    (
        "getmetatable(getmetatable(_G)).__newindex = nil",
        "attempt to index a nil value",
    ),
    ("load('tostring = nil')()", READ_ONLY),
    ("load('string.format = nil')()", READ_ONLY),
    // The metatable of cjson's decoded arrays, by name and from an array.
    (
        "__cjson_array_mt.__index.__newindex = nil",
        "nonexistent global variable '__cjson_array_mt'",
    ),
    (
        "cjson.decode_array_with_array_mt(true) \
         getmetatable(cjson.decode('[]')).__len = function() return 7 end",
        READ_ONLY,
    ),
    (
        "cjson.decode_array_with_array_mt(true) \
         rawset(getmetatable(cjson.decode('[]')), '__len', function() return 7 end)",
        READ_ONLY,
    ),
    (
        "cjson.decode_array_with_array_mt(true) \
         getmetatable(cjson.decode('[]')).__index.__newindex = nil",
        "attempt to index a nil value",
    ),
    (
        "debug.setmetatable('', nil)",
        "nonexistent global variable 'debug'",
    ),
];

/// What a script finds of the libraries when nothing has changed them.
const USES_THE_LIBRARIES: &str = "local t = {} \
    table.insert(t, string.format('%d', 5)) \
    table.insert(t, tostring(math.floor(2.5))) \
    table.insert(t, ('x'):rep(2)) \
    table.insert(t, cjson.encode({1})) \
    table.insert(t, tostring(bit.band(3, 1))) \
    for _, f in ipairs({redis.call, redis.pcall, cmsgpack.pack, struct.pack, os.clock, \
        getmetatable('').__index.format, rawset, setmetatable, load}) do \
        table.insert(t, type(f)) \
    end \
    return table.concat(t, ' ')";
const THE_LIBRARIES_UNCHANGED: &str =
    "5 2 xx [1] 1 function function function function function function function function function";

/// A script cannot change a library table, the globals or a metatable of
/// the server's, by any of the ways there are, and the script after it, on
/// another connection, finds every function as it was. So too in a VM made
/// anew by `SCRIPT FLUSH`.
#[test]
fn a_script_cannot_change_a_library_table() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let mut other = Conn::connect(port);

    for round in 0..2 {
        for (code, said) in WRITES_TO_WHAT_SCRIPTS_SHARE {
            let reply = c.cmds(&["EVAL", code, "0"]);
            assert!(reply.as_error().contains(said), "{round} {code}: {reply:?}");
            assert_eq!(
                other.cmds(&["EVAL", USES_THE_LIBRARIES, "0"]).as_str(),
                THE_LIBRARIES_UNCHANGED,
                "{round} after {code}"
            );
        }
        assert_eq!(c.cmds(&["SCRIPT", "FLUSH"]).as_str(), "OK");
    }
}

/// As for a script, for a function when it is called, and in the VM a
/// `FUNCTION FLUSH` leaves.
#[test]
fn a_function_cannot_change_a_library_table() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let mut other = Conn::connect(port);

    for round in 0..2 {
        c.cmds(&["FUNCTION", "FLUSH"]);
        let mut library = format!(
            "#!lua name=shared\nredis.register_function('uses', function() {USES_THE_LIBRARIES} end)\n"
        );
        for (i, (code, _)) in WRITES_TO_WHAT_SCRIPTS_SHARE.iter().enumerate() {
            library.push_str(&format!(
                "redis.register_function('writes{i}', function() {code} end)\n"
            ));
        }
        assert_eq!(c.cmds(&["FUNCTION", "LOAD", &library]).as_str(), "shared");
        for (i, (code, said)) in WRITES_TO_WHAT_SCRIPTS_SHARE.iter().enumerate() {
            let reply = c.cmds(&["FCALL", &format!("writes{i}"), "0"]);
            assert!(reply.as_error().contains(said), "{round} {code}: {reply:?}");
            assert_eq!(
                other.cmds(&["FCALL", "uses", "0"]).as_str(),
                THE_LIBRARIES_UNCHANGED,
                "{round} after {code}"
            );
        }
    }
    c.cmds(&["FUNCTION", "FLUSH"]);
}

/// Nor can a library while it loads change what the next one is given.
#[test]
fn a_library_cannot_change_what_the_next_one_loads_with() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["FUNCTION", "FLUSH"]);

    for (code, said) in [
        ("redis.register_function = nil", READ_ONLY),
        ("redis.log = nil", READ_ONLY),
        ("redis.added = 1", READ_ONLY),
        ("redis = nil", READ_ONLY),
        ("_ENV.redis = nil", READ_ONLY),
        (
            "rawset(redis, 'log', nil)",
            "nonexistent global variable 'rawset'",
        ),
        (
            "setmetatable(redis, nil)",
            "nonexistent global variable 'setmetatable'",
        ),
    ] {
        let reply = c.cmds(&[
            "FUNCTION",
            "LOAD",
            &format!("#!lua name=changes\n{code}\nredis.register_function('f', function() end)"),
        ]);
        assert!(reply.as_error().contains(said), "{code}: {reply:?}");
        let loaded = c.cmds(&[
            "FUNCTION",
            "LOAD",
            "REPLACE",
            "#!lua name=next\n\
             redis.log(redis.LOG_DEBUG, 'loads')\n\
             redis.register_function('found', function() return 'unchanged' end)",
        ]);
        assert_eq!(loaded.as_str(), "next", "after {code}");
        assert_eq!(
            c.cmds(&["FCALL", "found", "0"]).as_str(),
            "unchanged",
            "after {code}"
        );
    }
    c.cmds(&["FUNCTION", "FLUSH"]);
}

/// What scripts do with the libraries without changing them works:
/// functions kept in locals, the Lua 5.1 functions made when first
/// named, `rawget(_G, name)` and `pairs(_G)`, a script's own metatables.
#[test]
fn a_script_reads_the_libraries() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    // A new VM: no script has named a library yet, and the Lua 5.1 functions
    // are not made. `string` is as closed found through a string as by name.
    assert_eq!(c.cmds(&["SCRIPT", "FLUSH"]).as_str(), "OK");
    let reply = c.cmds(&["EVAL", "getmetatable('').__index.format = nil", "0"]);
    assert!(reply.as_error().contains(READ_ONLY), "{reply:?}");

    for (script, gives) in [
        (
            "local format, insert = string.format, table.insert \
             local t = {} insert(t, format('%03d', 7)) return t[1]",
            "007",
        ),
        (
            "return table.getn({1, 2}) .. type(gcinfo()) .. math.mod(5, 3) .. type(string.gfind)",
            "2number2function",
        ),
        (
            "return tostring(rawget(_G, 'redis') == redis) .. tostring(rawget(_G, 'absent')) \
             .. tostring(rawget(string, 'format') == string.format)",
            "trueniltrue",
        ),
        (
            "local n = 0 for k, v in pairs(_G) do if v == string or v == tostring then n = n + 1 end end \
             for k, v in pairs(string) do if k == 'format' then n = n + 1 end end return tostring(n)",
            "3",
        ),
        (
            "return tostring(getmetatable('').__index == string) .. tostring(_G._G == _G)",
            "truetrue",
        ),
        (
            "local mt = {} local t = setmetatable({}, mt) \
             getmetatable(t).__index = function() return 'mine' end \
             return t.x .. tostring(getmetatable(t) == mt)",
            "minetrue",
        ),
        ("table.sort(string) return string.format('%d', 5)", "5"),
        (
            "return tostring(getmetatable(string)) .. type(getmetatable(_G).__index)",
            "nilfunction",
        ),
    ] {
        let reply = c.cmds(&["EVAL", script, "0"]);
        assert_eq!(reply.as_str(), gives, "{script}");
    }
}

/// What the server keeps for one script is not there for the next:
/// `redis.setresp(3)` is the script's own.
#[test]
fn what_a_script_set_for_itself_is_not_the_next_script_s() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let mut other = Conn::connect(port);
    c.cmds(&["HSET", "ro:h", "f", "v"]);

    let shape = "return type(redis.call('HGETALL', KEYS[1]).map)";
    let own = format!("redis.setresp(3) redis.set_repl(redis.REPL_ALL) {shape}");
    assert_eq!(c.cmds(&["EVAL", &own, "1", "ro:h"]).as_str(), "table");
    assert_eq!(other.cmds(&["EVAL", shape, "1", "ro:h"]).as_str(), "nil");
    assert_eq!(c.cmds(&["EVAL", shape, "1", "ro:h"]).as_str(), "nil");
}

/// Visits every table a script can reach (fields, metatables, what their
/// `__index` gives, the metatables of strings, decoded arrays and errors)
/// and tries every way there is to write to each but the script's own.
/// Gives how many it visited, the names of those met on the way to an
/// array's metatable, and each write that was not refused.
const WRITES_TO_ALL_THAT_IS_REACHED: &str = r#"
local function f() end
local seen, count, taken = {}, 0, {}
seen[KEYS] = true seen[ARGV] = true
local function try(name, t)
    local ways = {
        new = function() t.planted = 1 end,
        array = function() t[1] = 1 end,
        rawset = function() rawset(t, 'planted', 1) end,
        setmetatable = function() setmetatable(t, {}) end,
        insert = function() table.insert(t, 1) end,
    }
    for _, k in ipairs({'__index', '__newindex', '__len', '__pairs', '__gc', '__metatable', '__is_cjson_array'}) do
        ways[k] = function() t[k] = f end
        ways['rawset ' .. k] = function() rawset(t, k, f) end
    end
    for k in pairs(t) do
        ways['field ' .. tostring(k)] = function() t[k] = nil end
    end
    for way, write in pairs(ways) do
        if pcall(write) then taken[#taken + 1] = name .. ': ' .. way end
    end
end
local visit
local function visit_metatable(name, v)
    local ok, mt = pcall(getmetatable, v)
    if ok and mt ~= nil then visit(name .. '<mt>', mt) end
end
function visit(name, v)
    if v == nil then return end
    if type(v) == 'table' then
        if seen[v] then return end
        seen[v] = true
        count = count + 1
        try(name, v)
        for k, x in pairs(v) do visit(name .. '.' .. tostring(k), x) end
        for _, k in ipairs({'__index', '__newindex'}) do
            local ok, x = pcall(function() return v[k] end)
            if ok then visit(name .. '.' .. k, x) end
            ok, x = pcall(rawget, v, k)
            if ok then visit(name .. ' raw ' .. k, x) end
        end
    end
    visit_metatable(name, v)
end
visit('_G', _G)
visit('_ENV', _ENV)
for name in pairs({redis = 1, cjson = 1, cmsgpack = 1, bit = 1, struct = 1, string = 1, table = 1, math = 1, os = 1}) do
    visit(name, _G[name])
    local ok, found = pcall(getmetatable(_G).__index, _G, name)
    if ok then visit(name .. ' found', found) end
end
visit('string', '') visit('number', 1) visit('boolean', true) visit('function', f)
visit('thread', coroutine.create(f))
local _, raised = coroutine.resume(coroutine.create(function() redis.call('NOSUCHCOMMAND') end))
visit_metatable('raised', raised)
_, raised = pcall(redis.call, 'NOSUCHCOMMAND')
visit_metatable('caught', raised)
visit_metatable('reply', redis.pcall('NOSUCHCOMMAND'))
_, raised = pcall(cjson.decode, '[')
visit_metatable('cjson error', raised)
visit_metatable('KEYS', KEYS)
cjson.decode_array_with_array_mt(true)
local list = cjson.decode('[[]]')
cjson.decode_array_with_array_mt(false)
local before = count
visit_metatable('list', list)
visit_metatable('inner', list[1])
visit_metatable('object', cjson.decode('{}'))
return {count, count - before, table.concat(taken, ', ')}
"#;

/// No table a script reaches and did not make takes a write: alone, beside
/// others, in a function, and in the VMs made after a flush.
#[test]
fn no_table_a_script_reaches_takes_a_write() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let check = |reply: RespValue, how: &str| {
        let RespValue::Array(items) = &reply else {
            panic!("{how}: {reply:?}");
        };
        let (RespValue::Int(visited), RespValue::Int(array)) = (&items[0], &items[1]) else {
            panic!("{how}: {reply:?}");
        };
        // The globals and their metatable, the nine libraries, the string
        // metatable, and the one decoded arrays share.
        assert!(*visited >= 13, "{how}: {reply:?}");
        assert_eq!(*array, 1, "{how}: {reply:?}");
        assert_eq!(items[2].as_str(), "", "{how}");
    };
    let library = format!(
        "#!lua name=walks\nredis.register_function('walks', function(keys, argv) {WRITES_TO_ALL_THAT_IS_REACHED} end)"
    );
    for round in 0..2 {
        for key in ["plain", "{tag}:k"] {
            // Twice: what a first run made is there for the second.
            for _ in 0..2 {
                let reply = c.cmds(&["EVAL", WRITES_TO_ALL_THAT_IS_REACHED, "1", key]);
                check(reply, &format!("round {round}, {key}"));
            }
        }
        c.cmds(&["FUNCTION", "LOAD", "REPLACE", &library]);
        for key in ["plain", "{tag}:k"] {
            let reply = c.cmds(&["FCALL", "walks", "1", key]);
            check(reply, &format!("round {round}, function, {key}"));
        }
        assert_eq!(c.cmds(&["SCRIPT", "FLUSH"]).as_str(), "OK");
        assert_eq!(c.cmds(&["FUNCTION", "FLUSH"]).as_str(), "OK");
    }
}

/// An array decoded with `cjson.decode_array_with_array_mt(true)` is encoded
/// as one when it is empty, and so is a table a script gives its metatable.
#[test]
fn a_decoded_empty_array_stays_an_array() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let reply = c.cmds(&[
        "EVAL",
        "cjson.decode_array_with_array_mt(true) local list = cjson.decode('[]') \
         local own = setmetatable({}, getmetatable(list)) \
         cjson.decode_array_with_array_mt(false) \
         return cjson.encode({list, own, cjson.decode('[]'), \
             getmetatable(list).__is_cjson_array, #list})",
        "0",
    ]);
    assert_eq!(reply.as_str(), "[[],[],{},true,0]");
}

/// A script that puts another table in the place of its environment has it
/// for that run only.
#[test]
fn an_environment_a_script_sets_is_for_that_run() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    for script in [
        "_ENV = {KEYS = KEYS}; return KEYS[1]",
        "local env = _ENV; _ENV = {KEYS = KEYS}; return KEYS[1]",
        "local function set() _ENV = {KEYS = KEYS} end set() return KEYS[1]",
    ] {
        let sha = c.cmds(&["SCRIPT", "LOAD", script]);
        for key in ["a", "b", "{t}a", "{t}b"] {
            assert_eq!(c.cmds(&["EVAL", script, "1", key]).as_str(), key);
            let reply = c.cmds(&["EVALSHA", sha.as_str(), "1", key]);
            assert_eq!(reply.as_str(), key, "{script}");
        }
    }
    // A function's is its library's: another library has its own.
    for (name, code) in [
        ("sets", "_ENV = {} return 1"),
        ("reads", "return tostring(redis.call('EXISTS', 'none'))"),
    ] {
        let library =
            format!("#!lua name={name}\nredis.register_function('{name}', function() {code} end)");
        assert_eq!(c.cmds(&["FUNCTION", "LOAD", &library]).as_str(), name);
    }
    for _ in 0..2 {
        assert_eq!(c.cmds(&["FCALL", "sets", "0"]).as_int(), 1);
        assert_eq!(c.cmds(&["FCALL", "reads", "0"]).as_str(), "0");
    }
    c.cmds(&["FUNCTION", "FLUSH"]);
}

/// What a script changes of the collector ends with it: later scripts find
/// it running, incremental and with Lua's parameters, whether the script
/// returned or failed, alone, beside others and in a function; and memory
/// stays bounded while scripts that allocate follow one that stops it.
#[test]
fn a_script_s_changes_to_the_collector_end_with_it() {
    const STATE: &str = "local mode = collectgarbage('incremental') \
        return table.concat({tostring(collectgarbage('isrunning')), mode, \
        tostring(collectgarbage('setpause', 150)), \
        tostring(collectgarbage('setstepmul', 300))}, ' ')";
    const NEW: &str = "true incremental 200 100";
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let changes = [
        "collectgarbage('stop')",
        "collectgarbage('setpause', 1000)",
        "collectgarbage('setstepmul', 1000)",
        "collectgarbage('generational', 50, 300)",
        "collectgarbage('generational') collectgarbage('stop')",
        "collectgarbage('generational', 50) collectgarbage('incremental', 900, 900, 20)",
    ];
    let library = format!(
        "#!lua name=collects\n\
         redis.register_function('state', function() {STATE} end)\n\
         redis.register_function('change', function(keys, argv) load(argv[1])() end)"
    );
    c.cmds(&["FUNCTION", "LOAD", "REPLACE", &library]);
    for key in ["plain", "{tag}:k"] {
        for change in changes {
            for ends in [
                "return 1",
                "error('ends')",
                "return redis.call('NOSUCHCOMMAND')",
            ] {
                let code = format!("{change} {ends}");
                let reply = c.cmds(&["EVAL", &code, "1", key]);
                assert_eq!(reply.is_error(), ends != "return 1", "{code}: {reply:?}");
                let state = c.cmds(&["EVAL", STATE, "1", key]);
                assert_eq!(state.as_str(), NEW, "{key} after {code}");
                c.cmds(&["FCALL", "change", "1", key, &code]);
                let state = c.cmds(&["FCALL", "state", "1", key]);
                assert_eq!(state.as_str(), NEW, "{key}, a function, after {code}");
            }
        }
        // In the script itself the change holds.
        let reply = c.cmds(&[
            "EVAL",
            "local was = collectgarbage('stop') \
             return {was, tostring(collectgarbage('isrunning')), \
                 collectgarbage('generational'), collectgarbage('incremental'), \
                 collectgarbage('setpause', 100), collectgarbage('setpause', 80), \
                 collectgarbage('restart'), tostring(collectgarbage('isrunning')), \
                 type(collectgarbage('count')), collectgarbage(), \
                 type(collectgarbage('step'))}",
            "1",
            key,
        ]);
        let RespValue::Array(items) = &reply else {
            panic!("{reply:?}");
        };
        let texts: Vec<String> = items
            .iter()
            .map(|item| match item {
                RespValue::Int(n) => n.to_string(),
                other => other.as_str().to_string(),
            })
            .collect();
        assert_eq!(
            texts.join(" "),
            "0 false incremental generational 200 100 0 true number 0 boolean"
        );
        let reply = c.cmds(&["EVAL", "return collectgarbage('nosuch')", "1", key]);
        assert!(
            reply
                .as_error()
                .contains("bad argument #1 to 'collectgarbage' (invalid option 'nosuch')"),
            "{reply:?}"
        );

        // Some 125 KB a script: 3,000 of them make 370 MB.
        let allocates = "local t = {} for i = 1, 2000 do t[i] = {} end return 1";
        let stops = format!("collectgarbage('stop') {allocates}");
        for i in 0..3000 {
            let code = if i % 10 == 0 { &stops } else { allocates };
            assert_eq!(c.cmds(&["EVAL", code, "1", key]).as_int(), 1);
        }
        let kb = c
            .cmds(&["EVAL", "return collectgarbage('count')", "1", key])
            .as_int();
        assert!(kb < 8192, "{key}: {kb} KB");
    }
    c.cmds(&["FUNCTION", "FLUSH"]);
}

/// A script that stopped the collector and is killed leaves it running.
#[test]
fn a_killed_script_s_changes_to_the_collector_end_with_it() {
    let _serial = LUA_SCRIPTING_SERIAL.lock().unwrap();
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["CONFIG", "SET", "lua-time-limit", "50"]);
    for key in ["plain", "{tag}:k"] {
        let looping = thread::spawn(move || {
            let mut c = Conn::connect(port);
            c.cmds(&["EVAL", "collectgarbage('stop') while true do end", "1", key])
        });
        let killed = (0..100).any(|_| {
            thread::sleep(Duration::from_millis(50));
            c.cmds(&["SCRIPT", "KILL"]) == RespValue::SimpleStr("OK".into())
        });
        assert!(killed, "{key}");
        assert!(looping.join().unwrap().is_error(), "{key}");
        let running = "return tostring(collectgarbage('isrunning'))";
        assert_eq!(c.cmds(&["EVAL", running, "1", key]).as_str(), "true");
    }
    c.cmds(&["CONFIG", "SET", "lua-time-limit", "5000"]);
}
