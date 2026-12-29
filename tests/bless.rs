#![allow(clippy::disallowed_methods)]
// tests/bless.rs
//
// `BLESS` (Redis 8.12): keys kept out of eviction. The replies, errors,
// events and propagation are the ones Redis 8.12.2 gives, recorded against a
// running 8.12.2 before the command was written. Real `kividb` processes,
// one or two per test: eviction goes by what the process has allocated.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ── RESP client ───────────────────────────────────────────────────────────────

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
    fn i(&self) -> i64 {
        match self {
            V::Int(n) => *n,
            other => panic!("not an integer: {other:?}"),
        }
    }
    fn arr(&self) -> &[V] {
        match self {
            V::Arr(v) => v,
            other => panic!("not an array: {other:?}"),
        }
    }
    fn ok(&self) -> bool {
        matches!(self, V::Str(s) if s == "OK")
    }
    fn err(&self) -> &str {
        match self {
            V::Err(e) => e,
            other => panic!("not an error: {other:?}"),
        }
    }
    fn strings(&self) -> Vec<String> {
        self.arr().iter().map(|v| v.s().to_string()).collect()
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
                s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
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

    /// One command, asked again while the server answers `LOADING`.
    fn cmd(&mut self, args: &[&str]) -> V {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            self.send(args);
            let reply = self.read();
            match &reply {
                V::Err(e) if e.starts_with("LOADING") && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return reply,
            }
        }
    }

    fn send(&mut self, args: &[&str]) {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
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
            "_" => V::Nil,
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
            "*" | ">" | "~" | "%" => {
                let n: i64 = rest.parse().unwrap();
                if n < 0 {
                    return V::Nil;
                }
                let n = if kind == "%" { 2 * n } else { n };
                V::Arr((0..n).map(|_| self.read()).collect())
            }
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        }
    }

    /// One field of `INFO <section>`.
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

    fn info_i(&mut self, section: &str, field: &str) -> i64 {
        self.info(section, field).parse().unwrap()
    }

    /// What eviction goes by: what is in use, less what it does not count.
    fn counted(&mut self) -> i64 {
        self.info_i("memory", "used_memory") - self.info_i("memory", "mem_not_counted_for_evict")
    }

    /// `BLESS GET key`, as a list of flags.
    fn flags(&mut self, key: &str) -> Vec<String> {
        self.cmd(&["BLESS", "GET", key]).strings()
    }

    fn blessed(&mut self, key: &str) -> bool {
        self.flags(key) == ["NO-EVICT"]
    }

    fn wait_for(&mut self, section: &str, field: &str, value: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.info(section, field) != value {
            assert!(Instant::now() < deadline, "{field} never became {value}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Every key `BLESS SCAN` returns, `count` at a time, with how many
    /// calls it took.
    fn bless_scan_all(&mut self, count: &str) -> (Vec<String>, usize) {
        let mut cursor = "0".to_string();
        let mut keys = Vec::new();
        let mut calls = 0;
        loop {
            let reply = self.cmd(&["BLESS", "SCAN", &cursor, "NO-EVICT", "COUNT", count]);
            calls += 1;
            cursor = reply.arr()[0].s().to_string();
            keys.extend(reply.arr()[1].strings());
            if cursor == "0" {
                break;
            }
            assert!(calls < 100_000, "the scan does not end");
        }
        keys.sort();
        (keys, calls)
    }
}

// ── Server fixture ────────────────────────────────────────────────────────────

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
}

/// Whether nothing has `port`, asked with a socket that is bound and never
/// listens (see tests/eviction.rs).
fn port_is_free(port: u16) -> bool {
    let Ok(probe) = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None) else {
        return false;
    };
    #[cfg(unix)]
    let _ = probe.set_reuse_address(true);
    probe
        .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], port)).into())
        .is_ok()
}

/// A free port below the range the system hands out to outgoing
/// connections.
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

impl Server {
    fn start(extra: &[&str]) -> Self {
        Self::start_in(tempfile::tempdir().unwrap().keep(), extra)
    }

    /// Start one in `dir`, on whatever is saved there.
    fn start_in(dir: PathBuf, extra: &[&str]) -> Self {
        Self::start_env(dir, extra, &[])
    }

    /// [`Server::start_in`], with `env` set for the process (test
    /// failpoints).
    fn start_env(dir: PathBuf, extra: &[&str], env: &[(&str, &str)]) -> Self {
        let port = free_port();
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("server.log"))
            .unwrap();
        let io_model: &[&str] = if extra.contains(&"--io-model") {
            &[]
        } else {
            &["--io-model", "tokio"]
        };
        let child = Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(&dir)
            .args([
                "--port",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
                "--threads",
                "4",
                "--configfile",
                "kividb.conf",
                "--enable-debug-command",
                "yes",
            ])
            .args(io_model)
            .args(extra)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, dir, child };
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// Kill it — no final save — and leave what it wrote on disk.
    fn kill_keeping_its_files(mut self) -> PathBuf {
        let _ = self.child.kill();
        let _ = self.child.wait();
        std::mem::take(&mut self.dir)
    }

    /// A replica of this one, connected.
    fn replica(&self, extra: &[&str]) -> Server {
        let replica = Server::start(extra);
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &self.port.to_string()])
                .ok()
        );
        r.wait_for("replication", "master_link_status", "up");
        replica
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if !self.dir.as_os_str().is_empty() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

const MB: i64 = 1024 * 1024;

fn value() -> String {
    "v".repeat(1000)
}

// ── Replies ───────────────────────────────────────────────────────────────────

fn replies_and_errors(io_model: &str) {
    let server = Server::start(&["--io-model", io_model]);
    let mut c = server.conn();
    let arity = |sub: &str| format!("ERR wrong number of arguments for '{sub}' command");

    assert_eq!(c.cmd(&["BLESS"]).err(), arity("bless"));
    assert_eq!(c.cmd(&["BLESS", "SET"]).err(), arity("bless|set"));
    assert_eq!(
        c.cmd(&["BLESS", "SET", "nokey", "NO-EVICT"]).err(),
        "ERR no such key"
    );
    assert!(c.cmd(&["SET", "a", "1"]).ok());
    assert!(c.cmd(&["BLESS", "GET", "a"]).arr().is_empty());
    assert_eq!(c.cmd(&["BLESS", "SET", "a", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "SET", "a", "NO-EVICT"]).i(), 0);
    assert_eq!(c.flags("a"), ["NO-EVICT"]);
    assert_eq!(c.cmd(&["BLESS", "GET", "nokey"]).err(), "ERR no such key");
    // The flag in any case; any other is a syntax error, before the key is
    // looked for.
    assert_eq!(c.cmd(&["bless", "set", "a", "no-evict"]).i(), 0);
    assert_eq!(
        c.cmd(&["BLESS", "SET", "a", "FOO"]).err(),
        "ERR syntax error"
    );
    assert_eq!(
        c.cmd(&["BLESS", "SET", "nokey", "FOO"]).err(),
        "ERR syntax error"
    );
    for args in [
        &["BLESS", "SET", "a", "NO-EVICT", "x"][..],
        &["BLESS", "SET", "a"],
        &["BLESS", "SET", "a", "b", "NO-EVICT"],
    ] {
        assert_eq!(c.cmd(args).err(), arity("bless|set"), "{args:?}");
    }
    assert_eq!(c.cmd(&["BLESS", "GET"]).err(), arity("bless|get"));
    assert_eq!(c.cmd(&["BLESS", "GET", "a", "b"]).err(), arity("bless|get"));
    assert_eq!(
        c.cmd(&["BLESS", "FOO"]).err(),
        "ERR unknown subcommand 'FOO'. Try BLESS HELP."
    );
    assert_eq!(
        c.cmd(&["BLESS", "HELP"]).err(),
        "ERR unknown subcommand 'HELP'. Try BLESS HELP."
    );
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "a", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "a", "NO-EVICT"]).i(), 0);
    assert!(c.cmd(&["BLESS", "GET", "a"]).arr().is_empty());
    assert_eq!(
        c.cmd(&["BLESS", "CLEAR", "nokey", "NO-EVICT"]).err(),
        "ERR no such key"
    );
    assert_eq!(
        c.cmd(&["BLESS", "CLEAR", "a", "FOO"]).err(),
        "ERR syntax error"
    );
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "a"]).err(), arity("bless|clear"));

    // BLESS SCAN's arguments.
    let range = "ERR value is out of range, value must between 1 and 9223372036854775807";
    assert_eq!(
        c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT", "COUNT", "0"])
            .err(),
        range
    );
    assert_eq!(
        c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT", "COUNT", "-1"])
            .err(),
        range
    );
    assert_eq!(
        c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT", "COUNT", "x"])
            .err(),
        "ERR value is not an integer or out of range"
    );
    for args in [
        &["BLESS", "SCAN", "0", "NO-EVICT", "COUNT"][..],
        &["BLESS", "SCAN", "0", "NO-EVICT", "MATCH", "*"],
        &["BLESS", "SCAN", "0", "FOO"],
        &["BLESS", "SCAN", "0", "NO-EVICT", "COUNT", "1", "x"],
    ] {
        assert_eq!(c.cmd(args).err(), "ERR syntax error", "{args:?}");
    }
    for cursor in ["abc", "-1"] {
        assert_eq!(
            c.cmd(&["BLESS", "SCAN", cursor, "NO-EVICT"]).err(),
            "ERR invalid cursor"
        );
    }
    assert_eq!(c.cmd(&["BLESS", "SCAN", "0"]).err(), arity("bless|scan"));
    assert_eq!(c.cmd(&["BLESS", "SCAN"]).err(), arity("bless|scan"));
    let empty = c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT"]);
    assert_eq!(empty.arr()[0].s(), "0");
    assert!(empty.arr()[1].arr().is_empty());

    // RESP3: the same replies.
    assert_eq!(c.cmd(&["HELLO", "3"]).arr().len() % 2, 0);
    assert_eq!(c.cmd(&["BLESS", "SET", "a", "NO-EVICT"]).i(), 1);
    assert_eq!(c.flags("a"), ["NO-EVICT"]);
    assert_eq!(c.cmd(&["BLESS", "GET", "nokey"]).err(), "ERR no such key");
}

#[test]
fn replies_and_errors_are_redis_8_12s() {
    replies_and_errors("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn replies_and_errors_are_redis_8_12s_under_io_uring() {
    replies_and_errors("uring");
}

/// Each type of value can be kept out of eviction; `OBJECT` and `TYPE` see
/// the key as they did.
#[test]
fn every_type_can_be_blessed() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["SET", "s", "v"]);
    c.cmd(&["RPUSH", "l", "a", "b"]);
    c.cmd(&["HSET", "h", "f", "v"]);
    c.cmd(&["SADD", "set", "m"]);
    c.cmd(&["ZADD", "z", "1", "m"]);
    c.cmd(&["XADD", "x", "*", "f", "v"]);
    c.cmd(&["PFADD", "hll", "a"]);
    c.cmd(&["BF.ADD", "bf", "a"]);
    for key in ["s", "l", "h", "set", "z", "x", "hll", "bf"] {
        let kind = c.cmd(&["TYPE", key]);
        assert_eq!(c.cmd(&["BLESS", "SET", key, "NO-EVICT"]).i(), 1, "{key}");
        assert!(c.blessed(key), "{key}");
        assert_eq!(c.cmd(&["TYPE", key]), kind, "{key}");
    }
    assert_eq!(c.info_i("stats", "blessed_keys"), 8);
}

// ── BLESS SCAN ────────────────────────────────────────────────────────────────

/// A whole scan returns each key kept out of eviction once, whatever the
/// `COUNT`, and nothing else: not a plain key, not one past its time, not
/// one of another database.
#[test]
fn bless_scan_returns_each_blessed_key_once() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let mut want = Vec::new();
    for i in 0..1000 {
        let key = format!("k{i}");
        assert!(c.cmd(&["SET", &key, "v"]).ok());
        if i % 3 == 0 {
            assert_eq!(c.cmd(&["BLESS", "SET", &key, "NO-EVICT"]).i(), 1);
            want.push(key);
        }
    }
    want.sort();
    for count in ["1", "7", "100", "100000"] {
        let (keys, calls) = c.bless_scan_all(count);
        assert_eq!(keys, want, "COUNT {count}");
        if count == "100000" {
            assert_eq!(calls, 1);
        }
    }
    // Without COUNT: 1024 at a time, all of these in one call.
    let reply = c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT"]);
    assert_eq!(reply.arr()[0].s(), "0");
    assert_eq!(reply.arr()[1].arr().len(), want.len());

    // One past its time is not returned, and goes.
    assert_eq!(c.cmd(&["PEXPIRE", "k0", "1"]).i(), 1);
    std::thread::sleep(Duration::from_millis(20));
    let (keys, _) = c.bless_scan_all("10");
    assert_eq!(keys.len(), want.len() - 1);
    assert!(!keys.contains(&"k0".to_string()));

    // Another database's are its own.
    assert!(c.cmd(&["SELECT", "1"]).ok());
    let (keys, _) = c.bless_scan_all("10");
    assert!(keys.is_empty());
    assert!(c.cmd(&["SET", "other", "v"]).ok());
    assert_eq!(c.cmd(&["BLESS", "SET", "other", "NO-EVICT"]).i(), 1);
    assert_eq!(c.bless_scan_all("10").0, ["other"]);
    // INFO counts them all.
    assert_eq!(c.info_i("stats", "blessed_keys"), want.len() as i64);
}

// ── The mark's life ───────────────────────────────────────────────────────────

/// What becomes of the mark as the key is written, renamed, copied, moved
/// and deleted: as in Redis 8.12.
#[test]
fn the_mark_goes_with_the_key_as_in_redis() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let bless = |c: &mut Conn, key: &str| {
        assert_eq!(c.cmd(&["BLESS", "SET", key, "NO-EVICT"]).i(), 1, "{key}");
    };

    // Written over, by any command, of any type: it stays.
    c.cmd(&["SET", "b", "old"]);
    bless(&mut c, "b");
    for args in [
        &["SET", "b", "new"][..],
        &["SET", "b", "x", "KEEPTTL"],
        &["APPEND", "b", "y"],
        &["SETEX", "b", "100", "z"],
        &["PERSIST", "b"],
        &["EXPIRE", "b", "100"],
        &["GETSET", "b", "w"],
        &["MSET", "b", "1"],
        &["INCR", "b"],
        &["SET", "b", "q", "NX"],
    ] {
        c.cmd(args);
        assert!(c.blessed("b"), "after {args:?}");
    }
    c.cmd(&["DEL", "l"]);
    c.cmd(&["RPUSH", "l", "a"]);
    bless(&mut c, "l");
    assert!(c.cmd(&["SET", "l", "now a string"]).ok());
    assert!(c.blessed("l"), "a list written over with a string");
    c.cmd(&["SADD", "s1", "a"]);
    c.cmd(&["SADD", "s2", "b"]);
    c.cmd(&["SET", "dest", "x"]);
    bless(&mut c, "dest");
    c.cmd(&["SUNIONSTORE", "dest", "s1", "s2"]);
    assert!(c.blessed("dest"), "SUNIONSTORE");

    // RENAME: the destination is as the source was.
    c.cmd(&["SET", "r1", "v"]);
    bless(&mut c, "r1");
    assert!(c.cmd(&["RENAME", "r1", "r2"]).ok());
    assert_eq!(c.cmd(&["BLESS", "GET", "r1"]).err(), "ERR no such key");
    assert!(c.blessed("r2"));
    c.cmd(&["SET", "plain", "v"]);
    assert!(c.cmd(&["RENAME", "plain", "r2"]).ok());
    assert!(!c.blessed("r2"), "a plain key renamed over a blessed one");
    c.cmd(&["SET", "r3", "v"]);
    bless(&mut c, "r3");
    assert_eq!(c.cmd(&["RENAMENX", "r3", "r4"]).i(), 1);
    assert!(c.blessed("r4"));

    // COPY: the copy is as the source is.
    c.cmd(&["SET", "c1", "v"]);
    bless(&mut c, "c1");
    assert_eq!(c.cmd(&["COPY", "c1", "c2"]).i(), 1);
    assert!(c.blessed("c2"));
    assert!(c.blessed("c1"));
    c.cmd(&["SET", "c3", "plain"]);
    assert_eq!(c.cmd(&["COPY", "c3", "c2", "REPLACE"]).i(), 1);
    assert!(!c.blessed("c2"), "a plain key copied over a blessed one");
    assert_eq!(c.cmd(&["COPY", "c1", "c3", "REPLACE"]).i(), 1);
    assert!(c.blessed("c3"));
    assert_eq!(c.cmd(&["COPY", "c1", "c1db", "DB", "2"]).i(), 1);

    // MOVE carries it; SWAPDB swaps it.
    c.cmd(&["SET", "m", "v"]);
    bless(&mut c, "m");
    assert_eq!(c.cmd(&["MOVE", "m", "3"]).i(), 1);
    assert!(c.cmd(&["SELECT", "3"]).ok());
    assert!(c.blessed("m"));
    assert!(c.cmd(&["SELECT", "2"]).ok());
    assert!(c.blessed("c1db"));
    assert!(c.cmd(&["SWAPDB", "2", "3"]).ok());
    assert!(c.blessed("m"));
    assert_eq!(c.cmd(&["EXISTS", "c1db"]).i(), 0);
    assert!(c.cmd(&["SELECT", "0"]).ok());

    // DUMP carries no mark: RESTORE makes a plain key; RESTORE ... REPLACE
    // over a blessed key keeps the mark.
    c.cmd(&["SET", "d1", "v"]);
    bless(&mut c, "d1");
    let payload = {
        c.send(&["DUMP", "d1"]);
        let mut line = String::new();
        c.reader.read_line(&mut line).unwrap();
        let len: usize = line.trim_end().strip_prefix('$').unwrap().parse().unwrap();
        let mut data = vec![0u8; len + 2];
        c.reader.read_exact(&mut data).unwrap();
        data.truncate(len);
        data
    };
    let restore = |c: &mut Conn, key: &str, extra: &[&str]| {
        let mut buf = format!("*{}\r\n", 4 + extra.len()).into_bytes();
        for arg in [&b"RESTORE"[..], key.as_bytes(), b"0", &payload]
            .into_iter()
            .chain(extra.iter().map(|a| a.as_bytes()))
        {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        c.writer.write_all(&buf).unwrap();
        c.read()
    };
    assert!(restore(&mut c, "d2", &[]).ok());
    assert!(!c.blessed("d2"));
    assert!(restore(&mut c, "d1", &["REPLACE"]).ok());
    assert!(c.blessed("d1"), "RESTORE REPLACE over a blessed key");

    // Gone: deleted, popped empty, expired. A key made again is plain.
    for (key, gone) in [
        ("g1", &["DEL", "g1"][..]),
        ("g2", &["UNLINK", "g2"]),
        ("g3", &["GETDEL", "g3"]),
    ] {
        c.cmd(&["SET", key, "v"]);
        bless(&mut c, key);
        c.cmd(gone);
        assert_eq!(c.cmd(&["BLESS", "GET", key]).err(), "ERR no such key");
        c.cmd(&["SET", key, "again"]);
        assert!(!c.blessed(key), "{key} made again");
    }
    c.cmd(&["RPUSH", "g4", "only"]);
    bless(&mut c, "g4");
    c.cmd(&["LPOP", "g4"]);
    assert_eq!(c.cmd(&["BLESS", "GET", "g4"]).err(), "ERR no such key");
    c.cmd(&["HSET", "g5", "f", "v"]);
    bless(&mut c, "g5");
    c.cmd(&["HDEL", "g5", "f"]);
    assert_eq!(c.cmd(&["BLESS", "GET", "g5"]).err(), "ERR no such key");
    c.cmd(&["SET", "g6", "v"]);
    bless(&mut c, "g6");
    c.cmd(&["PEXPIRE", "g6", "1"]);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(c.cmd(&["BLESS", "GET", "g6"]).err(), "ERR no such key");
    assert_eq!(
        c.cmd(&["BLESS", "SET", "g6", "NO-EVICT"]).err(),
        "ERR no such key"
    );

    // FLUSHALL takes every mark with the keys.
    assert!(c.info_i("stats", "blessed_keys") > 0);
    assert!(c.cmd(&["FLUSHALL"]).ok());
    assert_eq!(c.info_i("stats", "blessed_keys"), 0);
    let (keys, _) = c.bless_scan_all("10");
    assert!(keys.is_empty());
}

/// `bless` and `unbless`, of the generic class, for a change only.
#[test]
fn keyspace_events_are_bless_and_unbless() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "Eg"])
            .ok()
    );
    let mut sub = server.conn();
    sub.cmd(&[
        "SUBSCRIBE",
        "__keyevent@0__:bless",
        "__keyevent@0__:unbless",
    ]);
    // `cmd` read the first channel's confirmation; this is the second's.
    sub.read();
    c.cmd(&["SET", "e", "v"]);
    assert_eq!(c.cmd(&["BLESS", "SET", "e", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "SET", "e", "NO-EVICT"]).i(), 0);
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "e", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "e", "NO-EVICT"]).i(), 0);
    assert_eq!(c.cmd(&["BLESS", "SET", "e", "NO-EVICT"]).i(), 1);
    let events: Vec<String> = (0..3)
        .map(|_| sub.read().strings()[1..].join(" "))
        .collect();
    assert_eq!(
        events,
        [
            "__keyevent@0__:bless e",
            "__keyevent@0__:unbless e",
            "__keyevent@0__:bless e"
        ]
    );
    // Not a key-space or key-event class of its own: `g` alone sends them.
    assert!(
        c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "E$"])
            .ok()
    );
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "e", "NO-EVICT"]).i(), 1);
    assert!(
        c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "Eg"])
            .ok()
    );
    assert_eq!(c.cmd(&["BLESS", "SET", "e", "NO-EVICT"]).i(), 1);
    assert_eq!(
        sub.read().strings()[1..].join(" "),
        "__keyevent@0__:bless e"
    );
}

/// The ACL categories and key permissions of Redis 8.12: `SET` and `CLEAR`
/// are `@write @fast @dangerous`, `GET` `@keyspace @fast`, `SCAN`
/// `@keyspace @slow`; the key may be named under any key permission.
#[test]
fn acl_categories_and_key_permissions_are_redis_8_12s() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["SET", "k", "v"]);
    let user = |c: &mut Conn, name: &str, rules: &[&str]| {
        let mut args = vec!["ACL", "SETUSER", name, "reset", "on", "nopass"];
        args.extend_from_slice(rules);
        assert!(c.cmd(&args).ok(), "{name}");
        let mut u = Conn::connect(server.port);
        assert!(u.cmd(&["AUTH", name, "x"]).ok());
        u
    };
    let denied = |reply: V| reply.err().starts_with("NOPERM");

    let mut u = user(&mut c, "nodanger", &["~*", "+@all", "-@dangerous"]);
    assert!(denied(u.cmd(&["BLESS", "SET", "k", "NO-EVICT"])));
    assert!(denied(u.cmd(&["BLESS", "CLEAR", "k", "NO-EVICT"])));
    assert!(u.cmd(&["BLESS", "GET", "k"]).arr().is_empty());
    assert_eq!(u.cmd(&["BLESS", "SCAN", "0", "NO-EVICT"]).arr().len(), 2);

    let mut u = user(&mut c, "noslow", &["~*", "+@all", "-@slow"]);
    assert_eq!(u.cmd(&["BLESS", "SET", "k", "NO-EVICT"]).i(), 1);
    assert_eq!(u.flags("k"), ["NO-EVICT"]);
    assert!(denied(u.cmd(&["BLESS", "SCAN", "0", "NO-EVICT"])));
    assert_eq!(u.cmd(&["BLESS", "CLEAR", "k", "NO-EVICT"]).i(), 1);

    let mut u = user(&mut c, "readers", &["~*", "+@read"]);
    assert!(denied(u.cmd(&["BLESS", "GET", "k"])));
    let mut u2 = user(&mut c, "writers", &["~*", "+@write"]);
    assert_eq!(u2.cmd(&["BLESS", "SET", "k", "NO-EVICT"]).i(), 1);
    assert!(denied(u2.cmd(&["BLESS", "GET", "k"])));
    let mut u3 = user(&mut c, "keyspace", &["~*", "+@keyspace"]);
    assert_eq!(u3.flags("k"), ["NO-EVICT"]);
    assert!(denied(u3.cmd(&["BLESS", "SET", "k", "NO-EVICT"])));
    drop(u);

    let mut u = user(&mut c, "getonly", &["~*", "+bless|get"]);
    assert_eq!(u.flags("k"), ["NO-EVICT"]);
    assert!(denied(u.cmd(&["BLESS", "SCAN", "0", "NO-EVICT"])));
    assert!(denied(u.cmd(&["BLESS", "CLEAR", "k", "NO-EVICT"])));

    // A read-only key permission lets BLESS SET name the key, a write-only
    // one BLESS GET: neither reads or writes the value.
    let mut u = user(&mut c, "readonly", &["%R~*", "+@all"]);
    assert_eq!(u.cmd(&["BLESS", "CLEAR", "k", "NO-EVICT"]).i(), 1);
    assert!(denied(u.cmd(&["SET", "k", "v"])));
    let mut u = user(&mut c, "writeonly", &["%W~*", "+@all"]);
    assert!(u.cmd(&["BLESS", "GET", "k"]).arr().is_empty());
    let mut u = user(&mut c, "otherkeys", &["~other*", "+@all"]);
    assert!(denied(u.cmd(&["BLESS", "SET", "k", "NO-EVICT"])));
    assert!(denied(u.cmd(&["BLESS", "GET", "k"])));
}

/// In a transaction, as anywhere else.
#[test]
fn bless_runs_in_a_transaction() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["SET", "t", "v"]).s(), "QUEUED");
    assert_eq!(c.cmd(&["BLESS", "SET", "t", "NO-EVICT"]).s(), "QUEUED");
    assert_eq!(c.cmd(&["BLESS", "GET", "t"]).s(), "QUEUED");
    let replies = c.cmd(&["EXEC"]);
    assert!(replies.arr()[0].ok());
    assert_eq!(replies.arr()[1].i(), 1);
    assert_eq!(replies.arr()[2].strings(), ["NO-EVICT"]);
}

/// From a script: `BLESS GET` from a read-only one, `BLESS SET` only from
/// one that may write.
#[cfg(feature = "lua")]
#[test]
fn bless_runs_from_scripts() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["SET", "sk", "v"]);
    let set = "return redis.call('BLESS', 'SET', KEYS[1], 'NO-EVICT')";
    let get = "return redis.call('BLESS', 'GET', KEYS[1])";
    assert_eq!(c.cmd(&["EVAL", set, "1", "sk"]).i(), 1);
    assert_eq!(c.cmd(&["EVAL_RO", get, "1", "sk"]).strings(), ["NO-EVICT"]);
    let refused = c.cmd(&["EVAL_RO", set, "1", "sk"]);
    assert!(refused.err().contains("not allowed"), "{refused:?}");
    let absent = c.cmd(&["EVAL", set, "1", "nosuchkey"]);
    assert!(absent.err().contains("no such key"), "{absent:?}");
}

// ── Eviction ──────────────────────────────────────────────────────────────────

/// Under `policy`, with 500 keys kept out of eviction and many more written
/// than fit: every kept key is there at the end, and other keys were evicted
/// to make room. `ttl` gives every key a time to live, for the volatile
/// policies.
fn blessed_keys_survive(policy: &str, ttl: bool) {
    blessed_keys_survive_on(policy, ttl, "tokio");
}

fn blessed_keys_survive_on(policy: &str, ttl: bool, io_model: &str) {
    let server = Server::start(&[
        "--maxmemory-policy",
        policy,
        "--repl-backlog-size",
        "1048576",
        "--io-model",
        io_model,
    ]);
    let mut c = server.conn();
    let value = value();
    let set = |c: &mut Conn, key: &str| {
        let reply = if ttl {
            c.cmd(&["SET", key, &value, "EX", "100000"])
        } else {
            c.cmd(&["SET", key, &value])
        };
        assert!(reply.ok(), "{key}: {reply:?}");
    };
    for i in 0..500 {
        let key = format!("blessed{i}");
        set(&mut c, &key);
        assert_eq!(c.cmd(&["BLESS", "SET", &key, "NO-EVICT"]).i(), 1);
    }
    let limit = c.counted() + 3 * MB;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    for i in 0..8000 {
        set(&mut c, &format!("plain{i}"));
    }
    assert!(c.cmd(&["CONFIG", "SET", "maxmemory", "0"]).ok());
    let evicted = c.info_i("stats", "evicted_keys");
    assert!(evicted > 2000, "{policy}: only {evicted} keys were evicted");
    for i in 0..500 {
        assert_eq!(
            c.cmd(&["EXISTS", &format!("blessed{i}")]).i(),
            1,
            "{policy}: blessed{i} was evicted"
        );
    }
    assert_eq!(c.info_i("stats", "blessed_keys"), 500);
}

#[test]
fn lru_policies_never_evict_blessed_keys() {
    blessed_keys_survive("allkeys-lru", false);
    blessed_keys_survive("volatile-lru", true);
}

#[test]
fn lfu_policies_never_evict_blessed_keys() {
    blessed_keys_survive("allkeys-lfu", false);
    blessed_keys_survive("volatile-lfu", true);
}

#[test]
fn random_policies_never_evict_blessed_keys() {
    blessed_keys_survive("allkeys-random", false);
    blessed_keys_survive("volatile-random", true);
}

#[test]
fn volatile_ttl_never_evicts_blessed_keys() {
    blessed_keys_survive("volatile-ttl", true);
}

#[cfg(target_os = "linux")]
#[test]
fn blessed_keys_are_not_evicted_under_io_uring() {
    blessed_keys_survive_on("allkeys-lru", false, "uring");
}

/// A server with the failpoint that holds eviction eight seconds between
/// choosing a key and taking it (`eviction-chosen-slowly`), one key `victim`
/// (with a time to live if `ttl`), and `maxmemory` a little under what is in
/// use, then `policy`; and a write sent on its own connection, which evicts,
/// and whose only key to choose is `victim` (the other key, `spare`, is
/// marked): every sample finds it.
///
/// Any command sent while memory is over the limit makes room first, and
/// would choose `victim` too. So a marked key, `spare`, larger than what
/// memory is over by, expires a second after it is written: once it has
/// gone memory is under the limit, and the test's own command changes
/// `victim` while the write's eviction still waits. Returns the server and
/// the write's thread, once `spare` has expired.
fn victim_chosen(policy: &str, ttl: bool) -> (Server, std::thread::JoinHandle<V>) {
    let server = Server::start_env(
        tempfile::tempdir().unwrap().keep(),
        &[
            "--maxmemory-policy",
            "noeviction",
            "--repl-backlog-size",
            "1048576",
        ],
        &[("KIVIDB_TEST_FAILPOINTS", "eviction-chosen-slowly")],
    );
    let mut c = server.conn();
    let big = "x".repeat(200_000);
    let set = if ttl {
        c.cmd(&["SET", "victim", &big, "EX", "100000"])
    } else {
        c.cmd(&["SET", "victim", &big])
    };
    assert!(set.ok());
    let spare = "s".repeat(400_000);
    let written = std::time::Instant::now();
    assert!(c.cmd(&["SET", "spare", &spare, "PX", "1000"]).ok());
    assert_eq!(c.cmd(&["BLESS", "SET", "spare", "NO-EVICT"]).i(), 1);
    let limit = c.counted() - 50_000;
    // Under `noeviction` setting the limit evicts nothing.
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    assert!(c.cmd(&["CONFIG", "SET", "maxmemory-policy", policy]).ok());
    let port = server.port;
    let writer = std::thread::spawn(move || Conn::connect(port).cmd(&["SET", "new", "v"]));
    // `spare` gone (actively expired), the write's eviction still waiting.
    std::thread::sleep(Duration::from_millis(3000).saturating_sub(written.elapsed()));
    (server, writer)
}

/// `args` sent at once on eight connections of their own, and how many of
/// them answered `1`. The write whose eviction waits holds its worker
/// thread, and a command on a connection of that thread runs after it; of
/// eight connections, some are on the other threads and run now.
fn sent_on_eight(port: u16, args: &'static [&'static str]) -> usize {
    let senders: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(move || Conn::connect(port).cmd(args)))
        .collect();
    senders
        .into_iter()
        .map(|sender| sender.join().unwrap())
        .filter(|reply| *reply == V::Int(1))
        .count()
}

/// Eviction removes a key only if it is still the entry it chose, unmarked:
/// a key marked between being chosen and being taken stays.
#[test]
fn a_key_marked_after_eviction_chose_it_stays() {
    let (server, writer) = victim_chosen("allkeys-lru", false);
    // One of them marks it; to the others it is marked already.
    let marked = sent_on_eight(server.port, &["BLESS", "SET", "victim", "NO-EVICT"]);
    assert_eq!(marked, 1);
    let mut c = server.conn();
    let reply = writer.join().unwrap();
    assert!(reply.ok(), "{reply:?}");
    assert_eq!(c.cmd(&["EXISTS", "victim"]).i(), 1);
    assert!(c.blessed("victim"));
    assert_eq!(c.info_i("stats", "evicted_keys"), 0);
}

/// Under a volatile policy eviction removes a key only if it still has a
/// time to live: one made persistent between being chosen and being taken
/// stays.
#[test]
fn a_key_persisted_after_a_volatile_policy_chose_it_stays() {
    let (server, writer) = victim_chosen("volatile-lru", true);
    // One of them takes its time to live off; the others find none.
    let persisted = sent_on_eight(server.port, &["PERSIST", "victim"]);
    assert_eq!(persisted, 1);
    let mut c = server.conn();
    let reply = writer.join().unwrap();
    assert!(reply.ok(), "{reply:?}");
    assert_eq!(c.cmd(&["EXISTS", "victim"]).i(), 1);
    assert_eq!(c.cmd(&["TTL", "victim"]).i(), -1);
    assert_eq!(c.info_i("stats", "evicted_keys"), 0);
}

/// With only keys kept out of eviction left, writes go on until memory use
/// is a quarter over the limit, then are refused, and nothing is evicted.
/// `BLESS CLEAR` runs over it, `BLESS SET` is refused; `DEL` runs and makes
/// room again. The marked keys take at least three times what the server
/// uses without them, whatever that is (it grows with the number of cores), so
/// that deleting half of them brings memory use under the limit.
#[test]
fn blessed_keys_alone_let_memory_go_a_quarter_over_the_limit() {
    let server = Server::start(&[
        "--maxmemory-policy",
        "allkeys-lru",
        "--repl-backlog-size",
        "1048576",
    ]);
    let mut c = server.conn();
    let value = value();
    let empty = c.counted();
    let mut keys = 0;
    while c.counted() < 4 * empty + 8 * MB {
        for i in keys..keys + 500 {
            let key = format!("b{i}");
            assert!(c.cmd(&["SET", &key, &value]).ok());
            assert_eq!(c.cmd(&["BLESS", "SET", &key, "NO-EVICT"]).i(), 1);
        }
        keys += 500;
        assert!(keys <= 1_000_000, "memory use does not grow");
    }
    let used = c.counted();
    // A tenth over: writes are let through, and nothing is evicted.
    let limit = used * 10 / 11;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    let reply = c.cmd(&["SET", "plain", "v"]);
    assert!(reply.ok(), "{reply:?}");
    assert_eq!(c.info_i("stats", "evicted_keys"), 0);
    // A half over: refused.
    let limit = used * 2 / 3;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    let refused = c.cmd(&["SET", "plain2", &value]);
    assert!(
        refused.err().starts_with("OOM command not allowed"),
        "{refused:?}"
    );
    // At most the plain key went; the blessed ones did not.
    assert!(c.info_i("stats", "evicted_keys") <= 1);
    for i in 0..keys {
        assert_eq!(c.cmd(&["EXISTS", &format!("b{i}")]).i(), 1, "b{i}");
    }
    // `BLESS SET` is refused before it looks at the key; `BLESS CLEAR`
    // runs, as in Redis, and `GET` and `SCAN` with it.
    for key in ["b0", "nosuchkey"] {
        let refused = c.cmd(&["BLESS", "SET", key, "NO-EVICT"]);
        assert!(refused.err().starts_with("OOM"), "{refused:?}");
    }
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "b0", "NO-EVICT"]).i(), 1);
    assert!(c.cmd(&["BLESS", "GET", "b1"]).arr().len() == 1);
    assert_eq!(
        c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT", "COUNT", "5"])
            .arr()
            .len(),
        2
    );
    // Deleting is let through, and makes room.
    for i in 1..keys / 2 {
        assert_eq!(c.cmd(&["DEL", &format!("b{i}")]).i(), 1);
    }
    assert!(c.cmd(&["SET", "plain2", &value]).ok());
}

/// `noeviction` refuses writes at the limit, `BLESS SET` among them (it is
/// `denyoom` in Redis), and evicts nothing. `BLESS CLEAR` runs, as in
/// Redis, on its own and in a transaction; a transaction with a `BLESS SET`
/// is refused.
#[test]
fn noeviction_refuses_bless_set_at_the_limit() {
    let server = Server::start(&["--repl-backlog-size", "1048576"]);
    let mut c = server.conn();
    let value = value();
    c.cmd(&["SET", "k", "v"]);
    for key in ["m1", "m2"] {
        c.cmd(&["SET", key, "v"]);
        assert_eq!(c.cmd(&["BLESS", "SET", key, "NO-EVICT"]).i(), 1);
    }
    let limit = c.counted() + 2 * MB;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    let mut written = 0;
    loop {
        let reply = c.cmd(&["SET", &format!("p{written}"), &value]);
        if matches!(reply, V::Err(_)) {
            assert!(reply.err().starts_with("OOM"), "{reply:?}");
            break;
        }
        written += 1;
        assert!(written < 20_000);
    }
    let refused = c.cmd(&["BLESS", "SET", "k", "NO-EVICT"]);
    assert!(refused.err().starts_with("OOM"), "{refused:?}");
    assert!(c.cmd(&["BLESS", "GET", "k"]).arr().is_empty());
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "m1", "NO-EVICT"]).i(), 1);
    assert!(c.cmd(&["BLESS", "GET", "m1"]).arr().is_empty());

    // In a transaction: `BLESS CLEAR` runs, `BLESS SET` is refused as it
    // is queued and the transaction with it.
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "m2", "NO-EVICT"]).s(), "QUEUED");
    let replies = c.cmd(&["EXEC"]);
    assert_eq!(replies.arr()[0].i(), 1, "{replies:?}");
    assert!(c.cmd(&["MULTI"]).ok());
    let queued = c.cmd(&["BLESS", "SET", "k", "NO-EVICT"]);
    assert!(queued.err().starts_with("OOM"), "{queued:?}");
    let refused = c.cmd(&["EXEC"]);
    assert!(refused.err().starts_with("EXECABORT"), "{refused:?}");
    assert!(c.cmd(&["BLESS", "GET", "k"]).arr().is_empty());
    assert_eq!(c.info_i("stats", "evicted_keys"), 0);
}

/// Over the limit under an evicting policy with only marked keys left, a
/// transaction of `BLESS CLEAR` runs; one with a `BLESS SET` is refused at
/// `EXEC`.
#[test]
fn bless_clear_runs_in_a_transaction_over_the_limit() {
    let server = Server::start(&[
        "--maxmemory-policy",
        "allkeys-lru",
        "--repl-backlog-size",
        "1048576",
    ]);
    let mut c = server.conn();
    let value = value();
    for i in 0..2000 {
        let key = format!("b{i}");
        assert!(c.cmd(&["SET", &key, &value]).ok());
        assert_eq!(c.cmd(&["BLESS", "SET", &key, "NO-EVICT"]).i(), 1);
    }
    c.cmd(&["SET", "plain", "v"]);
    // Half over: past the quarter marked keys may take.
    let limit = c.counted() * 2 / 3;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "b0", "NO-EVICT"]).s(), "QUEUED");
    assert_eq!(c.cmd(&["BLESS", "GET", "b0"]).s(), "QUEUED");
    let replies = c.cmd(&["EXEC"]);
    assert_eq!(replies.arr()[0].i(), 1, "{replies:?}");
    assert!(replies.arr()[1].arr().is_empty());
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["BLESS", "SET", "b1", "NO-EVICT"]).s(), "QUEUED");
    let refused = c.cmd(&["EXEC"]);
    assert!(refused.err().starts_with("EXECABORT"), "{refused:?}");
}

// ── Replication and persistence ───────────────────────────────────────────────

/// A replica gets `BLESS SET` and `BLESS CLEAR` when they changed something,
/// refuses them from its own clients, answers `BLESS GET` and `BLESS SCAN`,
/// and a full sync carries the marks.
#[test]
fn replicas_get_the_marks() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    for key in ["before", "plain", "after", "cleared"] {
        assert!(m.cmd(&["SET", key, "v"]).ok());
    }
    assert_eq!(m.cmd(&["BLESS", "SET", "before", "NO-EVICT"]).i(), 1);

    // A full sync.
    let replica = master.replica(&[]);
    let mut r = replica.conn();
    assert!(r.blessed("before"));
    assert!(!r.blessed("plain"));

    // The stream.
    assert_eq!(m.cmd(&["BLESS", "SET", "after", "NO-EVICT"]).i(), 1);
    assert_eq!(m.cmd(&["BLESS", "SET", "cleared", "NO-EVICT"]).i(), 1);
    assert_eq!(m.cmd(&["BLESS", "CLEAR", "cleared", "NO-EVICT"]).i(), 1);
    assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1);
    assert!(r.blessed("after"));
    assert!(!r.blessed("cleared"));
    assert_eq!(r.info_i("stats", "blessed_keys"), 2);
    let (keys, _) = r.bless_scan_all("10");
    assert_eq!(keys, ["after", "before"]);

    // What changes nothing is not sent.
    let offset = m.info_i("replication", "master_repl_offset");
    assert_eq!(m.cmd(&["BLESS", "SET", "after", "NO-EVICT"]).i(), 0);
    assert_eq!(m.cmd(&["BLESS", "CLEAR", "plain", "NO-EVICT"]).i(), 0);
    assert_eq!(m.info_i("replication", "master_repl_offset"), offset);

    // A replica's own clients may read the marks, not change them.
    let refused = r.cmd(&["BLESS", "SET", "plain", "NO-EVICT"]);
    assert!(refused.err().starts_with("READONLY"), "{refused:?}");
    let refused = r.cmd(&["BLESS", "CLEAR", "after", "NO-EVICT"]);
    assert!(refused.err().starts_with("READONLY"), "{refused:?}");
}

/// The AOF has `BLESS SET` as sent, and a rewrite's snapshot has the marks:
/// a restart finds them both ways.
#[test]
fn the_aof_keeps_the_marks() {
    let server = Server::start(&["--appendonly", "yes"]);
    let mut c = server.conn();
    for key in ["a", "b", "c"] {
        c.cmd(&["SET", key, "v"]);
    }
    c.cmd(&["RPUSH", "l", "x"]);
    assert_eq!(c.cmd(&["BLESS", "SET", "a", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "SET", "l", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "SET", "c", "NO-EVICT"]).i(), 1);
    assert_eq!(c.cmd(&["BLESS", "CLEAR", "c", "NO-EVICT"]).i(), 1);
    let dir = server.kill_keeping_its_files();

    let server = Server::start_in(dir, &["--appendonly", "yes"]);
    let mut c = server.conn();
    assert!(c.blessed("a") && c.blessed("l"));
    assert!(!c.blessed("b") && !c.blessed("c"));

    // Rewritten: the marks are in the rewrite's snapshot.
    assert!(c.cmd(&["BGREWRITEAOF"]).s().contains("rewriting"));
    c.wait_for("persistence", "aof_rewrite_in_progress", "0");
    assert_eq!(c.cmd(&["BLESS", "SET", "b", "NO-EVICT"]).i(), 1);
    let dir = server.kill_keeping_its_files();
    let server = Server::start_in(dir, &["--appendonly", "yes"]);
    let mut c = server.conn();
    assert!(c.blessed("a") && c.blessed("l") && c.blessed("b"));
    assert!(!c.blessed("c"));
    assert_eq!(c.info_i("stats", "blessed_keys"), 3);
}

/// Every byte of the AOF files in `dir`, in the order of their names.
fn aof_bytes(dir: &std::path::Path) -> Vec<u8> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
        let path = entry.path();
        if !entry.file_name().to_string_lossy().contains("appendonly") {
            continue;
        }
        if path.is_dir() {
            for inner in std::fs::read_dir(&path).unwrap().filter_map(Result::ok) {
                files.push(inner.path());
            }
        } else {
            files.push(path);
        }
    }
    files.sort();
    files
        .iter()
        .flat_map(|f| std::fs::read(f).unwrap_or_default())
        .collect()
}

/// `args` as RESP, as the AOF and a replica's stream hold a command.
fn resp(args: &[&str]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        out.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
    }
    out
}

/// Where each of `commands` is in `aof`, in order: each after the one
/// before it.
fn in_order(aof: &[u8], commands: &[&[&str]]) {
    let mut from = 0;
    for args in commands {
        let wanted = resp(args);
        let at = aof[from..]
            .windows(wanted.len())
            .position(|w| w.eq_ignore_ascii_case(&wanted))
            .unwrap_or_else(|| panic!("{args:?} is not in the AOF after byte {from}"));
        from += at + wanted.len();
    }
}

/// A `BLESS` inside `MULTI` reaches the AOF (what a replica is sent) in
/// its place among the transaction's writes, inside the transaction; one
/// that changes nothing does not.
#[test]
fn bless_in_a_transaction_is_written_in_its_place() {
    let server = Server::start(&["--appendonly", "yes", "--appendfsync", "always"]);
    let mut c = server.conn();
    c.cmd(&["SET", "other", "v"]);
    assert_eq!(c.cmd(&["BLESS", "SET", "other", "NO-EVICT"]).i(), 1);
    assert!(c.cmd(&["MULTI"]).ok());
    c.cmd(&["SET", "t", "v"]);
    c.cmd(&["BLESS", "SET", "t", "NO-EVICT"]);
    c.cmd(&["BLESS", "SET", "t", "NO-EVICT"]);
    c.cmd(&["APPEND", "t", "w"]);
    c.cmd(&["BLESS", "CLEAR", "other", "NO-EVICT"]);
    c.cmd(&["BLESS", "CLEAR", "t2", "NO-EVICT"]);
    let replies = c.cmd(&["EXEC"]);
    assert_eq!(replies.arr()[2].i(), 0);
    assert!(c.cmd(&["PING"]).s() == "PONG");
    let aof = aof_bytes(&server.dir);
    in_order(
        &aof,
        &[
            &["MULTI"],
            &["SET", "t", "v"],
            &["BLESS", "SET", "t", "NO-EVICT"],
            &["APPEND", "t", "w"],
            &["BLESS", "CLEAR", "other", "NO-EVICT"],
            &["EXEC"],
        ],
    );
    let set_t = resp(&["BLESS", "SET", "t", "NO-EVICT"]);
    let times = aof
        .windows(set_t.len())
        .filter(|w| w.eq_ignore_ascii_case(&set_t))
        .count();
    assert_eq!(times, 1, "a BLESS SET that changed nothing is not written");
}

/// A `BLESS` a script calls reaches the AOF after the script's writes
/// before it, and before those after it.
#[cfg(feature = "lua")]
#[test]
fn bless_from_a_script_is_written_in_its_place() {
    let server = Server::start(&["--appendonly", "yes", "--appendfsync", "always"]);
    let mut c = server.conn();
    let script = "redis.call('SET', KEYS[1], 'v') \
                  redis.call('BLESS', 'SET', KEYS[1], 'NO-EVICT') \
                  redis.call('BLESS', 'SET', KEYS[1], 'NO-EVICT') \
                  redis.call('APPEND', KEYS[1], 'w') \
                  return redis.call('BLESS', 'CLEAR', KEYS[1], 'NO-EVICT')";
    assert_eq!(c.cmd(&["EVAL", script, "1", "s"]).i(), 1);
    assert!(!c.blessed("s"));
    let aof = aof_bytes(&server.dir);
    in_order(
        &aof,
        &[
            &["SET", "s", "v"],
            &["BLESS", "SET", "s", "NO-EVICT"],
            &["APPEND", "s", "w"],
            &["BLESS", "CLEAR", "s", "NO-EVICT"],
        ],
    );
    let set_s = resp(&["BLESS", "SET", "s", "NO-EVICT"]);
    let times = aof
        .windows(set_s.len())
        .filter(|w| w.eq_ignore_ascii_case(&set_s))
        .count();
    assert_eq!(times, 1, "a BLESS SET that changed nothing is not written");
}

/// A snapshot keeps the marks, of every type and in every database, and a
/// time to live beside them.
#[test]
fn a_snapshot_keeps_the_marks() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["SET", "s", "v"]);
    c.cmd(&["SET", "ttl", "v", "EX", "100000"]);
    c.cmd(&["SET", "plain", "v"]);
    c.cmd(&["HSET", "h", "f", "v"]);
    c.cmd(&["ZADD", "z", "1", "m"]);
    c.cmd(&["BF.ADD", "bf", "a"]);
    for key in ["s", "ttl", "h", "z", "bf"] {
        assert_eq!(c.cmd(&["BLESS", "SET", key, "NO-EVICT"]).i(), 1);
    }
    assert!(c.cmd(&["SELECT", "5"]).ok());
    c.cmd(&["SET", "s5", "v"]);
    assert_eq!(c.cmd(&["BLESS", "SET", "s5", "NO-EVICT"]).i(), 1);
    assert!(c.cmd(&["SAVE"]).ok());
    let dir = server.kill_keeping_its_files();

    let server = Server::start_in(dir, &[]);
    let mut c = server.conn();
    for key in ["s", "ttl", "h", "z", "bf"] {
        assert!(c.blessed(key), "{key}");
    }
    assert!(!c.blessed("plain"));
    assert!(c.cmd(&["TTL", "ttl"]).i() > 0);
    assert!(c.cmd(&["SELECT", "5"]).ok());
    assert!(c.blessed("s5"));
    assert_eq!(c.info_i("stats", "blessed_keys"), 6);
}

// ── Redis RDB files ───────────────────────────────────────────────────────────

fn rdb_str(s: &[u8]) -> Vec<u8> {
    assert!(s.len() < 64);
    let mut out = vec![s.len() as u8];
    out.extend_from_slice(s);
    out
}

/// A Redis 8.12 RDB file of `body`, database 0, no checksum.
fn rdb_file(header: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = header.to_vec();
    out.extend_from_slice(&[0xFE, 0]);
    out.extend_from_slice(body);
    out.push(0xFF);
    out.extend_from_slice(&[0; 8]);
    out
}

/// Redis 8.12 writes `RDB_OPCODE_KEY_NOEVICT` (0xF1) before a blessed key:
/// such a key loads blessed, the others plain.
#[test]
fn a_redis_8_12_rdb_file_gives_its_marks() {
    let mut body = Vec::new();
    body.push(0xF1);
    body.push(0);
    body.extend(rdb_str(b"blessed"));
    body.extend(rdb_str(b"v"));
    body.push(0);
    body.extend(rdb_str(b"plain"));
    body.extend(rdb_str(b"v"));
    // An expiry, then the mark, as Redis orders them.
    body.push(0xFC);
    body.extend_from_slice(&(u64::MAX / 2).to_le_bytes());
    body.push(0xF1);
    body.push(0);
    body.extend(rdb_str(b"timed"));
    body.extend(rdb_str(b"v"));
    let file = rdb_file(b"REDIS0017", &body);
    let ((dbs, expiries, _), blessed) = kividb::snapshot::load_redis_rdb_marked(&file[..]).unwrap();
    assert_eq!(dbs[0].len(), 3);
    assert_eq!(expiries[0].len(), 1);
    let mut marked: Vec<String> = blessed[0]
        .iter()
        .map(|k| String::from_utf8_lossy(k.as_ref()).into_owned())
        .collect();
    marked.sort();
    assert_eq!(marked, ["blessed", "timed"]);
    assert!(blessed.iter().skip(1).all(|db| db.is_empty()));
    // The reader without the marks loads the same keys.
    let (dbs, _, _) = kividb::snapshot::load_redis_rdb_from(&file[..]).unwrap();
    assert_eq!(dbs[0].len(), 3);
    // Valkey has no such opcode.
    let valkey = rdb_file(b"VALKEY080", &body);
    let refused = kividb::snapshot::load_redis_rdb_from(&valkey[..])
        .err()
        .expect("refused");
    assert!(refused.to_string().contains("0xf1"), "{refused}");
}
