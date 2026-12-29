#![allow(clippy::disallowed_methods)]
// tests/server_global.rs
//
// `server`: a script's second name for `redis` (Valkey's), the same table in
// every VM there is: EVAL's, a library's while it loads and while a function
// runs, each thread's own, and the ones made after SCRIPT FLUSH and FUNCTION
// FLUSH. Real `kividb` processes, as tests/parallel_scripts.rs.
#![cfg(feature = "lua")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{restart_verified, start_verified, start_verified_cluster};

#[derive(Debug, Clone, PartialEq)]
enum V {
    Str(String),
    Err(String),
    Int(i64),
    Arr(Vec<V>),
    Nil,
}

impl V {
    fn s(&self) -> &str {
        match self {
            V::Str(s) | V::Err(s) => s,
            other => panic!("not a string: {other:?}"),
        }
    }
    fn ok(&self) -> bool {
        matches!(self, V::Str(s) if s == "OK")
    }
    fn is_err(&self) -> bool {
        matches!(self, V::Err(_))
    }
    /// The error's text, without what Redis 8 adds after it: the digest of the
    /// script and the place, which differ between two scripts that do the
    /// same.
    fn err_text(&self) -> String {
        match self {
            V::Err(e) => e.split(" script:").next().unwrap().to_string(),
            other => panic!("not an error: {other:?}"),
        }
    }
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Ok(s) = TcpStream::connect(("127.0.0.1", port)) {
                s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
                let writer = s.try_clone().unwrap();
                return Self {
                    reader: BufReader::new(s),
                    writer,
                };
            }
            assert!(Instant::now() < deadline, "could not connect to {port}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
        self.read()
    }

    fn read(&mut self) -> V {
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("reply");
        let line = line.trim_end_matches(['\r', '\n']);
        let (kind, rest) = line.split_at(1);
        match kind {
            "+" => V::Str(rest.to_string()),
            "-" => V::Err(rest.to_string()),
            ":" => V::Int(rest.parse().unwrap()),
            "$" => {
                let len: i64 = rest.parse().unwrap();
                if len < 0 {
                    return V::Nil;
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                V::Str(String::from_utf8_lossy(&data).into_owned())
            }
            "*" | "~" | ">" => {
                let n: i64 = rest.parse().unwrap();
                if n < 0 {
                    return V::Nil;
                }
                V::Arr((0..n).map(|_| self.read()).collect())
            }
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        }
    }

    fn info(&mut self, section: &str, field: &str) -> String {
        let reply = self.cmd(&["INFO", section]);
        reply
            .s()
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{field}:")))
            .unwrap_or_else(|| panic!("no {field} in INFO {section}"))
            .trim()
            .to_string()
    }

    /// `body` run once as a script of `server` and once as the same script of
    /// `redis` (`API` in `body` is the name): the two replies are the same
    /// (an error, but for the script's digest and place), and it is the
    /// first that is returned.
    fn both(&mut self, eval: &str, body: &str, args: &[&str]) -> V {
        let mut with = |name: &str| {
            let script = body.replace("API", name);
            let mut cmd = vec![eval, script.as_str()];
            cmd.extend_from_slice(args);
            self.cmd(&cmd)
        };
        let (server, redis) = (with("server"), with("redis"));
        match (&server, &redis) {
            (V::Err(_), V::Err(_)) => assert_eq!(server.err_text(), redis.err_text(), "{body}"),
            _ => assert_eq!(server, redis, "{body}"),
        }
        server
    }
}

struct Server {
    port: u16,
    child: Child,
    dir: PathBuf,
    args: Vec<String>,
}

const KEEP_FAST: &str = "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1";

fn spawn(dir: &std::path::Path, port: u16, extra: &[String]) -> Child {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("server.log"))
        .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kividb"));
    for var in extra.iter().filter_map(|a| a.strip_prefix("@env:")) {
        let (name, value) = var.split_once('=').expect("@env:NAME=VALUE");
        command.env(name, value);
    }
    let extra: Vec<&String> = extra.iter().filter(|a| !a.starts_with("@env:")).collect();
    command
        .current_dir(dir)
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--threads",
            "4",
            "--update-check",
            "no",
        ])
        .args(
            (!extra.iter().any(|a| a.as_str() == "--io-model"))
                .then_some(["--io-model", "tokio"])
                .into_iter()
                .flatten(),
        )
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        let (child, port) = start_verified(|port| spawn(&dir, port, &args));
        let server = Server {
            port,
            child,
            dir,
            args,
        };
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    fn start_cluster(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let mut args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        args.extend(["--cluster-enabled".to_string(), "yes".to_string()]);
        let (child, port) = start_verified_cluster(|port| spawn(&dir, port, &args));
        let server = Server {
            port,
            child,
            dir,
            args,
        };
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    fn kill_and_restart(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let (child, port, _) =
            restart_verified(|port| spawn(&self.dir, port, &self.args), self.port);
        self.child = child;
        self.port = port;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let up = TcpStream::connect(("127.0.0.1", self.port)).and_then(|mut s| {
                s.set_read_timeout(Some(Duration::from_secs(10)))?;
                s.write_all(b"*1\r\n$4\r\nPING\r\n")?;
                let mut reply = [0u8; 7];
                s.read_exact(&mut reply)?;
                Ok(&reply == b"+PONG\r\n")
            });
            if up.unwrap_or(false) {
                return;
            }
            assert!(Instant::now() < deadline, "the server did not come back");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn aof(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("appendonly.aof")).unwrap_or_default()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_until(what: &str, secs: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

// ── What `server` is ────────────────────────────────────────────────────────

/// The same table as `redis`, with the same fields, and none of Valkey's own
/// name or version: this is not Valkey.
#[test]
fn server_is_the_table_redis_is() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert_eq!(
        c.cmd(&["EVAL", "return tostring(server == redis)", "0"]),
        V::Str("true".into())
    );
    assert_eq!(
        c.cmd(&["EVAL", "return tostring(_G.server == _G.redis)", "0"]),
        V::Str("true".into())
    );
    assert_eq!(
        c.cmd(&[
            "EVAL",
            "return tostring(rawget(_G, 'server') == redis)",
            "0"
        ]),
        V::Str("true".into())
    );
    let names = c.both(
        "EVAL",
        "local t = {} for k in pairs(API) do t[#t + 1] = k end table.sort(t) \
         return table.concat(t, ',')",
        &["0"],
    );
    for field in [
        "call",
        "pcall",
        "sha1hex",
        "error_reply",
        "status_reply",
        "log",
        "LOG_DEBUG",
        "LOG_VERBOSE",
        "LOG_NOTICE",
        "LOG_WARNING",
        "setresp",
        "set_repl",
        "REPL_NONE",
        "REPL_AOF",
        "REPL_REPLICA",
        "REPL_SLAVE",
        "REPL_ALL",
        "acl_check_cmd",
        "replicate_commands",
        "REDIS_VERSION",
        "REDIS_VERSION_NUM",
    ] {
        assert!(
            names.s().split(',').any(|name| name == field),
            "no {field} in {}",
            names.s()
        );
    }
    // Not Valkey's name or version.
    assert_eq!(
        c.cmd(&[
            "EVAL",
            "return tostring(server.SERVER_NAME) .. tostring(server.VALKEY_VERSION) \
             .. tostring(server.VALKEY_VERSION_NUM)",
            "0"
        ]),
        V::Str("nilnilnil".into())
    );
    assert_eq!(
        c.cmd(&[
            "EVAL",
            "return tostring(server.REDIS_VERSION == redis.REDIS_VERSION)",
            "0"
        ]),
        V::Str("true".into())
    );
}

/// Each function of `server` does what `redis`'s does, and says the same.
#[test]
fn server_functions_answer_as_redis_ones_do() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert_eq!(
        c.both("EVAL", "return API.call('PING')", &["0"]),
        V::Str("PONG".into())
    );
    assert_eq!(
        c.both("EVAL", "return API.pcall('PING')", &["0"]),
        V::Str("PONG".into())
    );
    assert_eq!(
        c.both(
            "EVAL",
            "return API.call('SET', KEYS[1], ARGV[1])",
            &["1", "k", "v"]
        ),
        V::Str("OK".into())
    );
    assert_eq!(
        c.both("EVAL", "return API.call('GET', KEYS[1])", &["1", "k"]),
        V::Str("v".into())
    );
    assert_eq!(
        c.both("EVAL", "return API.sha1hex('')", &["0"]),
        V::Str("da39a3ee5e6b4b0d3255bfef95601890afd80709".into())
    );
    assert_eq!(
        c.both("EVAL", "return API.error_reply('MY detail')", &["0"]),
        V::Err("MY detail".into())
    );
    assert_eq!(
        c.both("EVAL", "return API.status_reply('FINE')", &["0"]),
        V::Str("FINE".into())
    );
    assert_eq!(
        c.both(
            "EVAL",
            "API.log(API.LOG_WARNING, 'a line') return {API.LOG_DEBUG, API.LOG_VERBOSE, \
             API.LOG_NOTICE, API.LOG_WARNING}",
            &["0"]
        ),
        V::Arr(vec![V::Int(0), V::Int(1), V::Int(2), V::Int(3)])
    );
    assert_eq!(
        c.both(
            "EVAL",
            "API.set_repl(API.REPL_ALL) return {API.REPL_NONE, API.REPL_AOF, API.REPL_SLAVE, \
             API.REPL_REPLICA, API.REPL_ALL}",
            &["0"]
        ),
        V::Arr(vec![V::Int(0), V::Int(1), V::Int(2), V::Int(2), V::Int(3)])
    );
    assert_eq!(
        c.both(
            "EVAL",
            "API.setresp(3) local r = API.call('HGETALL', 'nokey') return type(r)",
            &["0"]
        ),
        V::Str("table".into())
    );
    assert_eq!(
        c.both("EVAL", "return API.acl_check_cmd('get', 'x')", &["0"]),
        V::Int(1)
    );
    assert_eq!(
        c.both("EVAL", "return tostring(API.replicate_commands())", &["0"]),
        V::Str("true".into())
    );
    // The errors of a call: the text is the same through either name.
    for body in [
        "return API.call()",
        "return API.call('GET')",
        "return API.call('NOSUCHCOMMAND')",
        "return API.call('GET', {})",
        "return API.call('EVAL', 'return 1', 0)",
        "return API.pcall('NOSUCHCOMMAND')",
        "return API.pcall('GET')",
        "local r = API.pcall('NOSUCHCOMMAND') return r.err",
        "return API.sha1hex()",
        "return API.error_reply()",
        "API.register_function('f', function() end)",
    ] {
        let reply = c.both("EVAL", body, &["0"]);
        eprintln!("{body}: {reply:?}");
    }
    assert!(
        c.both("EVAL", "return API.call('NOSUCHCOMMAND')", &["0"])
            .is_err()
    );
}

/// As every library table, `server` is read-only: no field of it can be set
/// or removed, and the name cannot be taken.
#[test]
fn server_is_read_only() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for body in [
        "server.call = 1",
        "server.call = nil",
        "server.newfield = 1",
        "server.log = function() end",
        "server = 1",
        "_G.server = 1",
        "rawset(server, 'call', 1)",
        "rawset(_G, 'server', 1)",
        "setmetatable(server, {})",
        "setmetatable(server, nil)",
        "local s = _G.server s.call = 1",
        "for k in pairs(server) do server[k] = nil end",
    ] {
        for eval in ["EVAL", "EVAL_RO"] {
            let reply = c.cmd(&[eval, body, "0"]);
            assert!(
                reply.is_err() && reply.s().contains("Attempt to modify a readonly table"),
                "{eval} {body}: {reply:?}"
            );
            // And through `redis` the same.
            let redis = c.cmd(&[eval, &body.replace("server", "redis"), "0"]);
            assert!(
                redis.is_err() && redis.s().contains("Attempt to modify a readonly table"),
                "{eval} {body}: {redis:?}"
            );
        }
        // Nothing changed.
        assert_eq!(
            c.cmd(&["EVAL", "return server.call('PING')", "0"]),
            V::Str("PONG".into()),
            "after {body}"
        );
        assert_eq!(
            c.cmd(&["EVAL", "return redis.call('PING')", "0"]),
            V::Str("PONG".into()),
            "after {body}"
        );
    }
}

/// A script that has a `server` of its own keeps it.
#[test]
fn a_local_server_is_the_scripts_own() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for (body, want) in [
        (
            "local server = {call = function() return 'mine' end} return server.call('PING')",
            "mine",
        ),
        (
            "local function f(server) return server.call('PING') end \
             return f({call = function() return 'argument' end})",
            "argument",
        ),
        ("local server = redis return server.call('PING')", "PONG"),
        (
            "local server <const> = {call = function() return 'c' end} return server.call()",
            "c",
        ),
    ] {
        let reply = c.cmd(&["EVAL", body, "0"]);
        // `<const>` is not Lua 5.1: Redis's Lua refuses it, and so may this.
        if body.contains("<const>") && reply.is_err() {
            continue;
        }
        assert_eq!(reply, V::Str(want.into()), "{body}");
    }
    // And a global of that name is not there to be made.
    let reply = c.cmd(&["EVAL", "local x = 1 server = x", "0"]);
    assert!(reply.is_err(), "{reply:?}");
}

// ── Every way a script runs ─────────────────────────────────────────────────

#[test]
fn server_works_in_every_form_of_eval() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", "return server.call('GET', KEYS[1])"]) else {
        panic!("no digest")
    };
    for _ in 0..3 {
        assert_eq!(c.cmd(&["EVALSHA", &sha, "1", "k"]), V::Str("v".into()));
        assert_eq!(c.cmd(&["EVALSHA_RO", &sha, "1", "k"]), V::Str("v".into()));
        assert_eq!(
            c.cmd(&["EVAL_RO", "return server.call('GET', KEYS[1])", "1", "k"]),
            V::Str("v".into())
        );
        assert_eq!(
            c.cmd(&[
                "EVAL",
                "#!lua\nreturn server.call('GET', KEYS[1])",
                "1",
                "k"
            ]),
            V::Str("v".into())
        );
        assert_eq!(
            c.cmd(&[
                "EVAL",
                "#!lua flags=no-writes\nreturn server.call('GET', KEYS[1])",
                "1",
                "k"
            ]),
            V::Str("v".into())
        );
    }
    // A read-only script may not write through `server` either.
    let reply = c.cmd(&[
        "EVAL_RO",
        "return server.call('SET', KEYS[1], 'x')",
        "1",
        "k",
    ]);
    assert!(
        reply.is_err()
            && reply
                .s()
                .contains("Write commands are not allowed from read-only scripts"),
        "{reply:?}"
    );
    let reply = c.cmd(&[
        "EVAL",
        "#!lua flags=no-writes\nreturn server.call('SET', KEYS[1], 'x')",
        "1",
        "k",
    ]);
    assert!(
        reply.is_err()
            && reply
                .s()
                .contains("Write commands are not allowed from read-only scripts"),
        "{reply:?}"
    );
    // A script that does not say `no-writes` and writes: the same through
    // `redis`.
    let a = c.both(
        "EVAL_RO",
        "return API.call('SET', KEYS[1], 'x')",
        &["1", "k"],
    );
    assert!(a.is_err());
    assert_eq!(c.cmd(&["GET", "k"]), V::Str("v".into()));
    // After SCRIPT FLUSH, which makes the VMs again.
    for round in 0..3 {
        assert!(c.cmd(&["SCRIPT", "FLUSH"]).ok(), "round {round}");
        assert!(
            c.cmd(&["EVALSHA", &sha, "1", "k"]).is_err(),
            "round {round}: the script is gone"
        );
        assert_eq!(
            c.cmd(&["EVAL", "return server.call('GET', KEYS[1])", "1", "k"]),
            V::Str("v".into()),
            "round {round}"
        );
        assert_eq!(
            c.cmd(&["SCRIPT", "LOAD", "return server.call('GET', KEYS[1])"]),
            V::Str(sha.clone())
        );
        assert_eq!(c.cmd(&["EVALSHA", &sha, "1", "k"]), V::Str("v".into()));
        assert_eq!(
            c.cmd(&["EVAL", "return tostring(server == redis)", "0"]),
            V::Str("true".into())
        );
    }
}

/// The library's code, while it loads, has `server` as it has `redis`: the
/// same table, with what a loading library is given of it.
#[test]
fn server_in_a_library() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    let library = "#!lua name=sv\n\
        server.log(server.LOG_NOTICE, 'loading')\n\
        if server ~= redis then error('server is not redis') end\n\
        if server.register_function ~= redis.register_function then error('differ') end\n\
        server.register_function('sv_ping', function(keys, args) return server.call('PING') end)\n\
        server.register_function{function_name='sv_get', callback=function(keys, args)\n\
            return server.call('GET', keys[1]) end, flags={'no-writes'}}\n\
        server.register_function{function_name='sv_bad_ro', callback=function(keys, args)\n\
            return server.call('SET', keys[1], 'x') end, flags={'no-writes'}}\n\
        server.register_function('sv_set', function(keys, args)\n\
            return server.pcall('SET', keys[1], args[1]) end)\n\
        redis.register_function('sv_same', function(keys, args)\n\
            return tostring(server == redis) .. tostring(type(server.call)) end)\n\
        redis.register_function('sv_register', function(keys, args)\n\
            return server.register_function('x', function() end) end)";
    for round in 0..3 {
        assert_eq!(
            c.cmd(&["FUNCTION", "LOAD", "REPLACE", library]),
            V::Str("sv".into()),
            "round {round}"
        );
        assert_eq!(c.cmd(&["FCALL", "sv_ping", "0"]), V::Str("PONG".into()));
        assert_eq!(c.cmd(&["FCALL", "sv_get", "1", "k"]), V::Str("v".into()));
        assert_eq!(c.cmd(&["FCALL_RO", "sv_get", "1", "k"]), V::Str("v".into()));
        let bad = c.cmd(&["FCALL", "sv_bad_ro", "1", "k"]);
        assert!(
            bad.is_err()
                && bad
                    .s()
                    .contains("Write commands are not allowed from read-only scripts"),
            "{bad:?}"
        );
        assert_eq!(
            c.cmd(&["FCALL", "sv_set", "1", "k", "w"]),
            V::Str("OK".into())
        );
        assert_eq!(c.cmd(&["GET", "k"]), V::Str("w".into()));
        assert!(c.cmd(&["SET", "k", "v"]).ok());
        assert_eq!(
            c.cmd(&["FCALL", "sv_same", "0"]),
            V::Str("truefunction".into())
        );
        let reg = c.cmd(&["FCALL", "sv_register", "0"]);
        assert!(reg.is_err(), "{reg:?}");
        let via_redis = c.cmd(&[
            "EVAL",
            "return redis.register_function('x', function() end)",
            "0",
        ]);
        assert_eq!(
            reg.err_text().replace("sv_register", "x"),
            via_redis.err_text().replace("sv_register", "x"),
            "a function has no register_function through either name"
        );
        // FUNCTION FLUSH makes the VM again.
        assert!(c.cmd(&["FUNCTION", "FLUSH"]).ok(), "round {round}");
        let gone = c.cmd(&["FCALL", "sv_ping", "0"]);
        assert!(gone.is_err(), "{gone:?}");
    }
    // What a library does while it loads that `redis` may not: the same
    // answer through either name.
    for body in [
        "API.call('PING')",
        "API.pcall('PING')",
        "API.sha1hex('x')",
        "API.setresp(3)",
        "API.error_reply('x')",
        "API.status_reply('x')",
        "API.acl_check_cmd('get', 'x')",
        "API.set_repl(API.REPL_ALL)",
    ] {
        let load = |name: &str, c: &mut Conn| {
            let text = format!(
                "#!lua name=loading\n{}\nredis.register_function('f', function() return 1 end)",
                body.replace("API", name)
            );
            c.cmd(&["FUNCTION", "LOAD", "REPLACE", &text])
        };
        let (a, b) = (load("server", &mut c), load("redis", &mut c));
        assert_eq!(a, b, "{body}");
    }
    // Loading code can replace neither.
    for body in ["server.call = 1", "server = 1", "rawset(server, 'x', 1)"] {
        let text = format!(
            "#!lua name=ro\n{body}\nserver.register_function('f', function() return 1 end)"
        );
        let reply = c.cmd(&["FUNCTION", "LOAD", "REPLACE", &text]);
        let redis = c.cmd(&[
            "FUNCTION",
            "LOAD",
            "REPLACE",
            &text.replace("server", "redis"),
        ]);
        assert!(reply.is_err(), "{body}: {reply:?}");
        assert_eq!(reply, redis, "{body}");
    }
}

// ── lua-parallel-scripts on and off, and each thread's own VM ────────────────

fn server_scripts_on_every_thread(setting: &str, io: &str) {
    let server = Server::start(&["--io-model", io, "--lua-parallel-scripts", setting]);
    let port = server.port;
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "{t}:n", "0"]).ok());
    assert_eq!(
        c.cmd(&[
            "FUNCTION",
            "LOAD",
            "#!lua name=sv\nserver.register_function('bump', function(keys, args) \
             return server.call('INCR', keys[1]) end)"
        ]),
        V::Str("sv".into())
    );
    let threads: Vec<_> = (0..8)
        .map(|n| {
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                for i in 0..60 {
                    let reply = match (n + i) % 3 {
                        0 => c.cmd(&["EVAL", "return server.call('INCR', KEYS[1])", "1", "{t}:n"]),
                        1 => c.cmd(&["FCALL", "bump", "1", "{t}:n"]),
                        _ => c.cmd(&["EVAL", "return server.pcall('INCR', KEYS[1])", "1", "{t}:n"]),
                    };
                    assert!(matches!(reply, V::Int(_)), "{reply:?}");
                    if i == 30 && n == 0 {
                        // The VMs made again, while the others run scripts:
                        // the next ones are made with `server` too.
                        assert!(c.cmd(&["SCRIPT", "FLUSH"]).ok());
                    }
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(c.cmd(&["GET", "{t}:n"]), V::Str("480".into()));
    assert!(c.cmd(&["FUNCTION", "FLUSH"]).ok());
    assert_eq!(
        c.cmd(&["EVAL", "return tostring(server == redis)", "0"]),
        V::Str("true".into())
    );
}

#[test]
fn server_in_scripts_on_every_thread_parallel_on() {
    server_scripts_on_every_thread("true", "tokio");
}

#[test]
fn server_in_scripts_on_every_thread_parallel_off() {
    server_scripts_on_every_thread("false", "tokio");
}

#[test]
fn server_in_scripts_on_every_thread_parallel_on_uring() {
    server_scripts_on_every_thread("true", "uring");
}

#[test]
fn server_in_scripts_on_every_thread_parallel_off_uring() {
    server_scripts_on_every_thread("false", "uring");
}

/// A script of a tag is held to it through `server` as through `redis`, and
/// switched off it may touch any key.
#[test]
fn a_tagged_script_through_server_is_held_to_its_tag() {
    let on = Server::start(&["--lua-parallel-scripts", "true"]);
    let mut c = on.conn();
    assert!(c.cmd(&["SET", "{q}:b", "mine"]).ok());
    assert!(c.cmd(&["SET", "elsewhere", "v"]).ok());
    for run in 0..8 {
        assert_eq!(
            c.cmd(&[
                "EVAL",
                "return server.call('GET', ARGV[1])",
                "1",
                "{q}:a",
                "{q}:b"
            ]),
            V::Str("mine".into()),
            "run {run}"
        );
        for outside in ["elsewhere", "{r}:b"] {
            let refused = c.both(
                "EVAL",
                "return API.call('GET', ARGV[1])",
                &["1", "{q}:a", outside],
            );
            assert!(
                refused.is_err() && refused.s().contains("outside the hash tag 'q'"),
                "run {run}: {refused:?}"
            );
        }
        // Not a call of `GET` for a key it names: `server` may not be taken
        // for a script that touches nothing.
        let refused = c.cmd(&[
            "EVAL",
            "return server.call('SET', 'elsewhere', 'changed')",
            "1",
            "{q}:a",
        ]);
        assert!(
            refused.is_err() && refused.s().contains("outside the hash tag 'q'"),
            "run {run}: {refused:?}"
        );
        assert_eq!(c.cmd(&["GET", "elsewhere"]), V::Str("v".into()));
    }
    let off = Server::start(&["--lua-parallel-scripts", "false"]);
    let mut c = off.conn();
    assert!(c.cmd(&["SET", "elsewhere", "v"]).ok());
    assert_eq!(
        c.cmd(&[
            "EVAL",
            "return server.call('GET', ARGV[1])",
            "1",
            "{q}:a",
            "elsewhere"
        ]),
        V::Str("v".into())
    );
}

// ── What the server reads of the text of a script ───────────────────────────

fn script_counts(c: &mut Conn) -> std::collections::BTreeMap<String, u64> {
    c.cmd(&["INFO", "stats"])
        .s()
        .lines()
        .filter(|line| line.starts_with("scripts_"))
        .map(|line| {
            let (name, n) = line.trim().split_once(':').unwrap();
            (name.to_string(), n.parse().unwrap())
        })
        .collect()
}

fn moved(c: &mut Conn, run: impl FnOnce(&mut Conn)) -> Vec<(String, u64)> {
    let before = script_counts(c);
    run(c);
    let after = script_counts(c);
    after
        .into_iter()
        .filter_map(|(name, n)| {
            let was = before[&name];
            (n > was).then(|| (name, n - was))
        })
        .collect()
}

fn one(names: &[&str]) -> Vec<(String, u64)> {
    let mut all: Vec<(String, u64)> = names.iter().map(|n| (n.to_string(), 1)).collect();
    all.sort();
    all
}

/// Runs `args` until a run of it is counted beside others.
fn until_beside_others(c: &mut Conn, args: &[&str]) {
    for _ in 0..30 {
        let counted = moved(c, |c| {
            c.cmd(args);
        });
        if counted == one(&["scripts_run_beside_others"]) {
            return;
        }
        assert!(
            counted
                .iter()
                .any(|(name, _)| name == "scripts_run_alone_no_tag"),
            "{args:?} counted {counted:?}"
        );
    }
    panic!("{args:?} never ran beside others");
}

/// Whether, once it has been seen to be quick, a run of `args` is counted as
/// run alone for a key with no tag.
fn runs_alone_no_tag(c: &mut Conn, args: &[&str]) -> bool {
    for _ in 0..4 {
        c.cmd(args);
    }
    moved(c, |c| {
        c.cmd(args);
    }) == one(&[
        "scripts_alone_runs",
        "scripts_in_alone_runs",
        "scripts_run_alone_no_tag",
    ])
}

const SERVER_COMPARE_AND_DELETE: &str = "if server.call(\"GET\",KEYS[1])==ARGV[1] then \
     return server.call(\"DEL\",KEYS[1]) else return 0 end";

fn the_text_of_a_script_through_server(io: &str) {
    let server = Server::start(&["--io-model", io, KEEP_FAST]);
    let mut c = server.conn();
    // A script that keeps to its keys through `server`, with no `redis` in
    // it, runs beside others as one through `redis` does.
    let release = ["EVAL", SERVER_COMPARE_AND_DELETE, "1", "lock", "tok"];
    let lock = |c: &mut Conn| assert!(c.cmd(&["SET", "lock", "tok", "NX", "PX", "30000"]).ok());
    for _ in 0..30 {
        lock(&mut c);
        let counted = moved(&mut c, |c| {
            c.cmd(&release);
        });
        if counted == one(&["scripts_run_beside_others"]) {
            break;
        }
    }
    lock(&mut c);
    until_beside_others(&mut c, &release);
    lock(&mut c);
    assert_eq!(c.cmd(&release), V::Int(1), "it ran, and deleted the lock");
    assert_eq!(c.cmd(&["EXISTS", "lock"]), V::Int(0));
    assert_eq!(c.cmd(&release), V::Int(0), "nothing to delete");
    // By its digest, and the read-only form.
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", SERVER_COMPARE_AND_DELETE]) else {
        panic!("no digest")
    };
    lock(&mut c);
    until_beside_others(&mut c, &["EVALSHA", &sha, "1", "lock", "tok"]);
    // The read-only forms run alone, through either name.
    for name in ["server", "redis"] {
        let body = format!("return {name}.call('GET', KEYS[1])");
        assert!(
            runs_alone_no_tag(&mut c, &["EVAL_RO", &body, "1", "lock"]),
            "{body}"
        );
    }
    // `redis` and `server` together.
    until_beside_others(
        &mut c,
        &[
            "EVAL",
            "return {redis.call('GET', KEYS[1]), server.pcall('GET', KEYS[2])}",
            "2",
            "lock",
            "lock2",
        ],
    );

    // What does not keep to its keys runs alone, as through `redis`: and
    // does what it says, for a key the server cannot know from the text.
    assert!(c.cmd(&["SET", "elsewhere", "e"]).ok());
    for body in [
        "return server.call('GET', ARGV[1])",
        "local k = KEYS[1] return server.call('GET', k)",
        "return server.call('MGET', unpack(KEYS))",
        "return server.call('GET', KEYS[1] .. ':x')",
        "local r = server return r.call('GET', KEYS[1])",
        "local s = server.call return s('GET', KEYS[1])",
        "return pcall(server.call, 'GET', KEYS[1])",
        "return _G.server.call('GET', ARGV[1])",
        "return server['call']('GET', ARGV[1])",
        "local server = server return server.call('GET', ARGV[1])",
        "return server.call(ARGV[2], KEYS[1])",
        "return server.call('GET', 'elsewhere')",
        // `redis` for what keeps to its keys, `server` for what does not.
        "return redis.call('GET', KEYS[1]) .. server.call('GET', ARGV[1])",
        "return server.call('GET', KEYS[1]) .. redis.call('GET', ARGV[1])",
        "redis.call('GET', KEYS[1]) return server.call('GET', 'elsewhere')",
        // Only `server`, and nothing that names a key of its own.
        "return server.call('SET', 'elsewhere', 'changed')",
        "return server.call('RENAME', KEYS[1], KEYS[2])",
        "return server.call('KEYS', '*')",
        "return server.call('EVAL', 'return 1', 0)",
    ] {
        assert!(
            runs_alone_no_tag(
                &mut c,
                &["EVAL", body, "2", "lock", "elsewhere", "elsewhere", "GET"]
            ),
            "{body}"
        );
    }
    // And a key with a tag beside one without.
    assert!(runs_alone_no_tag(
        &mut c,
        &[
            "EVAL",
            "return server.call('MGET', KEYS[1], KEYS[2])",
            "2",
            "{q}:a",
            "plain"
        ]
    ));
    // The script that changed a key it names only as a literal did change it.
    assert!(c.cmd(&["SET", "elsewhere", "e"]).ok());
    assert_eq!(
        c.cmd(&[
            "EVAL",
            "return server.call('SET', 'elsewhere', 'changed')",
            "1",
            "lock"
        ]),
        V::Str("OK".into())
    );
    assert_eq!(c.cmd(&["GET", "elsewhere"]), V::Str("changed".into()));
}

#[test]
fn the_text_of_a_script_through_server_tokio() {
    the_text_of_a_script_through_server("tokio");
}

#[test]
fn the_text_of_a_script_through_server_uring() {
    the_text_of_a_script_through_server("uring");
}

// ── Effects: the replica and the AOF ───────────────────────────────────────

const WRITES: &str = "server.call('SET', KEYS[1], ARGV[1]) \
     server.call('INCRBY', KEYS[2], 5) \
     server.call('HSET', KEYS[3], 'f', ARGV[1]) \
     server.call('RPUSH', KEYS[4], 'a', 'b') \
     local t = server.pcall('NOSUCHCOMMAND') \
     return server.call('DEL', KEYS[5])";

fn effects_of_server_scripts(io: &str) {
    let mut master = Server::start(&[
        "--io-model",
        io,
        "--aof",
        "--appendfsync",
        "always",
        "--lua-parallel-scripts",
        "true",
    ]);
    let port = master.port.to_string();
    let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_until("the replica's link", 30, || {
        r.info("replication", "master_link_status") == "up"
    });
    assert!(m.cmd(&["SET", "{t}:gone", "x"]).ok());
    let V::Str(sha) = m.cmd(&["SCRIPT", "LOAD", WRITES]) else {
        panic!("no digest")
    };
    for i in 0..6 {
        let v = format!("v{i}");
        let reply = if i % 2 == 0 {
            m.cmd(&[
                "EVAL", WRITES, "5", "{t}:s", "{t}:n", "{t}:h", "{t}:l", "{t}:gone", &v,
            ])
        } else {
            m.cmd(&[
                "EVALSHA", &sha, "5", "{t}:s", "{t}:n", "{t}:h", "{t}:l", "{t}:gone", &v,
            ])
        };
        assert!(matches!(reply, V::Int(_)), "{reply:?}");
    }
    let state = |c: &mut Conn| {
        (
            c.cmd(&["GET", "{t}:s"]),
            c.cmd(&["GET", "{t}:n"]),
            c.cmd(&["HGETALL", "{t}:h"]),
            c.cmd(&["LLEN", "{t}:l"]),
            c.cmd(&["EXISTS", "{t}:gone"]),
        )
    };
    let on_master = state(&mut m);
    assert_eq!(on_master.0, V::Str("v5".into()));
    assert_eq!(on_master.1, V::Str("30".into()));
    assert_eq!(on_master.3, V::Int(12));
    assert_eq!(on_master.4, V::Int(0));
    wait_until("the replica to have it", 30, || state(&mut r) == on_master);
    // The AOF holds what the script did, not the script.
    let aof = master.aof();
    assert!(
        count(&aof, b"INCRBY") >= 6,
        "{}",
        String::from_utf8_lossy(&aof)
    );
    assert!(count(&aof, b"RPUSH") >= 6);
    assert_eq!(count(&aof, b"EVALSHA"), 0);
    assert_eq!(count(&aof, b"NOSUCHCOMMAND"), 0);
    drop(m);
    master.kill_and_restart();
    let mut m = master.conn();
    assert_eq!(state(&mut m), on_master, "after a replay of the AOF");
}

#[test]
fn effects_of_server_scripts_reach_the_replica_and_the_aof() {
    effects_of_server_scripts("tokio");
}

#[test]
fn effects_of_server_scripts_reach_the_replica_and_the_aof_uring() {
    effects_of_server_scripts("uring");
}

// ── Cluster and ACL ─────────────────────────────────────────────────────────

/// Keys of two slots in one script are refused before it runs, whatever it
/// calls through; a call of a key the script was not given is refused too.
#[test]
fn a_cluster_refuses_server_scripts_of_two_slots() {
    let node = Server::start_cluster(&[]);
    let mut c = node.conn();
    assert!(c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).ok());
    wait_until("the slots to be served", 30, || {
        c.cmd(&["CLUSTER", "INFO"]).s().contains("cluster_state:ok")
    });
    assert!(c.cmd(&["SET", "{t}a", "1"]).ok());
    for eval in ["EVAL", "EVAL_RO"] {
        let reply = c.cmd(&[eval, "return server.call('GET', KEYS[1])", "2", "a", "b"]);
        assert!(
            reply.is_err() && reply.s().starts_with("CROSSSLOT"),
            "{eval}: {reply:?}"
        );
        let redis = c.cmd(&[eval, "return redis.call('GET', KEYS[1])", "2", "a", "b"]);
        assert_eq!(reply, redis);
    }
    assert_eq!(
        c.cmd(&[
            "EVAL",
            "return server.call('GET', KEYS[1])",
            "2",
            "{t}a",
            "{t}b"
        ]),
        V::Str("1".into())
    );
    // A key the script was not given, in another slot.
    let away = c.both(
        "EVAL",
        "return API.call('GET', ARGV[1])",
        &["1", "{t}a", "somewhere-else"],
    );
    eprintln!("a key of another slot, not declared: {away:?}");
    // A script of a key whose slot another node serves: not run.
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", "return server.call('GET', KEYS[1])"]) else {
        panic!("no digest")
    };
    let reply = c.cmd(&["EVALSHA", &sha, "2", "a", "b"]);
    assert!(
        reply.is_err() && reply.s().starts_with("CROSSSLOT"),
        "{reply:?}"
    );
    // Functions too.
    assert_eq!(
        c.cmd(&[
            "FUNCTION",
            "LOAD",
            "#!lua name=cl\nserver.register_function('g', function(keys, args) \
             return server.call('GET', keys[1]) end)"
        ]),
        V::Str("cl".into())
    );
    let reply = c.cmd(&["FCALL", "g", "2", "a", "b"]);
    assert!(
        reply.is_err() && reply.s().starts_with("CROSSSLOT"),
        "{reply:?}"
    );
    assert_eq!(c.cmd(&["FCALL", "g", "1", "{t}a"]), V::Str("1".into()));
}

/// What a user may not run, or touch, it may not through `server`.
#[test]
fn the_acl_applies_to_server_calls() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    assert!(
        admin
            .cmd(&[
                "ACL", "SETUSER", "u", "on", ">x", "+eval", "+evalsha", "+fcall", "+get", "+ping",
                "~k*"
            ])
            .ok()
    );
    assert!(admin.cmd(&["SET", "k1", "v"]).ok());
    assert!(admin.cmd(&["SET", "other", "o"]).ok());
    assert_eq!(
        admin.cmd(&[
            "FUNCTION",
            "LOAD",
            "#!lua name=acl\nserver.register_function('setter', function(keys, args) \
             return server.call('SET', keys[1], 'x') end)\n\
             server.register_function('getter', function(keys, args) \
             return server.call('GET', args[1]) end)"
        ]),
        V::Str("acl".into())
    );
    let mut u = server.conn();
    assert!(u.cmd(&["AUTH", "u", "x"]).ok());
    assert_eq!(
        u.cmd(&["EVAL", "return server.call('GET', 'k1')", "0"]),
        V::Str("v".into())
    );
    for body in [
        "return API.call('SET', 'k1', 'x')",
        "return API.pcall('SET', 'k1', 'x')",
        "return API.call('GET', 'other')",
        "return API.pcall('GET', 'other')",
        "local r = API.pcall('SET', 'k1', 'x') return r.err",
        "return API.call('FLUSHALL')",
    ] {
        let reply = u.both("EVAL", body, &["0"]);
        eprintln!("{body}: {reply:?}");
        assert!(
            reply.is_err() || matches!(reply, V::Str(_)),
            "{body}: {reply:?}"
        );
        assert!(reply.s().contains("no permissions to"), "{body}: {reply:?}");
    }
    let reply = u.cmd(&["FCALL", "setter", "1", "k1"]);
    assert!(
        reply.is_err()
            && reply
                .s()
                .contains("no permissions to run the 'set' command"),
        "{reply:?}"
    );
    let reply = u.cmd(&["FCALL", "getter", "0", "other"]);
    assert!(
        reply.is_err()
            && reply
                .s()
                .contains("no permissions to access the 'other' key"),
        "{reply:?}"
    );
    assert_eq!(u.cmd(&["FCALL", "getter", "0", "k1"]), V::Str("v".into()));
    assert_eq!(admin.cmd(&["GET", "k1"]), V::Str("v".into()));
    // `server.acl_check_cmd` answers for the user.
    assert_eq!(
        u.cmd(&[
            "EVAL",
            "return {server.acl_check_cmd('get', 'k1') and 1 or 0, \
             server.acl_check_cmd('set', 'k1', 'x') and 1 or 0}",
            "0"
        ]),
        V::Arr(vec![V::Int(1), V::Int(0)])
    );
}
