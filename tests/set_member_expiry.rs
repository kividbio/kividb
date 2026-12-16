// tests/set_member_expiry.rs
//
// Set member TTLs (Redis 8.12: SEXPIRE, SPEXPIRE, SEXPIREAT, SPEXPIREAT,
// STTL, SPTTL, SEXPIRETIME, SPEXPIRETIME, SPERSIST, SADDEX), on real
// `kividb` processes: replies and errors as Redis 8.12 gives them, expiry
// on read and by the sweep, a replica, the AOF, a snapshot, and the
// commands that carry a set to another key or server.
//
// The I/O model is the platform's own unless `KIVIDB_TEST_IO_MODEL` says.
#![allow(dead_code)]
// Plain threads: a test is no pinned worker.
#![allow(clippy::disallowed_methods)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{restart_verified, start_verified};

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

    /// One command. A server that answers `LOADING` (its dataset or indexes
    /// are still being loaded after a start or restart) did not run it, so it
    /// is asked again, for at most 10 seconds.
    fn cmd(&mut self, args: &[&str]) -> V {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let reply = self.cmd_once(args);
            match &reply {
                V::Err(e) if e.starts_with("LOADING") && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return reply,
            }
        }
    }

    fn cmd_once(&mut self, args: &[&str]) -> V {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
        self.read()
    }

    /// Several commands in one write, and their replies in order. Sent again
    /// when every reply is `LOADING`: none of them ran. A mix means the load
    /// ended inside the pipeline and the replies stand.
    fn pipeline(&mut self, commands: &[Vec<String>]) -> Vec<V> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let replies = self.pipeline_once(commands);
            let loading = replies
                .iter()
                .all(|r| matches!(r, V::Err(e) if e.starts_with("LOADING")));
            if !loading || Instant::now() >= deadline {
                return replies;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn pipeline_once(&mut self, commands: &[Vec<String>]) -> Vec<V> {
        let mut buf = Vec::new();
        for args in commands {
            buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
            for a in args {
                buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
                buf.extend_from_slice(a.as_bytes());
                buf.extend_from_slice(b"\r\n");
            }
        }
        self.writer.write_all(&buf).unwrap();
        commands.iter().map(|_| self.read()).collect()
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
            "*" => {
                let n: i64 = rest.parse().unwrap();
                if n < 0 {
                    return V::Nil;
                }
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
}

// ── Server fixture ────────────────────────────────────────────────────────────

fn kividb(dir: &Path, port: u16, extra: &[String], env: &[(String, String)]) -> Child {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("server.log"))
        .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kividb"));
    command.current_dir(dir).args([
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
    ]);
    if let Ok(model) = std::env::var("KIVIDB_TEST_IO_MODEL") {
        command.args(["--io-model", &model]);
    }
    command
        .args(extra)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
    args: Vec<String>,
    /// The environment it is started with, besides the test's.
    env: Vec<(String, String)>,
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        // Verified to be the process started: see tests/common/mod.rs.
        let (child, port) = start_verified(|port| kividb(&dir, port, &args, &[]));
        let server = Server {
            port,
            dir,
            child,
            args,
            env: Vec::new(),
        };
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    fn aof(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("appendonly.aof")).unwrap_or_default()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("server.log")).unwrap_or_default()
    }

    /// `SHUTDOWN`: the final save, and then the process is gone.
    fn shutdown(&mut self) {
        let mut c = self.conn();
        let _ = c.writer.write_all(b"*1\r\n$8\r\nSHUTDOWN\r\n");
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "the server did not shut down");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Killed, with no chance to save or to expire anything more.
    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Started again on the same port and directory. Under io_uring a
    /// connection made the moment it comes up can be reset (master does the
    /// same): it is tried again.
    fn restart(&mut self) {
        // On the same port if it is still free, and on another if a test of
        // another process has taken it in the gap (the data directory is what
        // matters): `self.port` is the one it is on. Whoever was pointed at
        // the old port has to be pointed at `self.port` again.
        let (child, port, _) = restart_verified(
            |port| kividb(&self.dir, port, &self.args, &self.env),
            self.port,
        );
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

    /// Stopped where it stands (SIGSTOP), or let go on (SIGCONT): a replica
    /// that lags, with its link still open.
    #[cfg(unix)]
    fn signal(&self, signal: libc::c_int) {
        // SAFETY: a signal to our own child, which has not been reaped.
        assert_eq!(
            unsafe { libc::kill(self.child.id() as libc::pid_t, signal) },
            0
        );
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.signal(libc::SIGCONT);
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn wait_until(what: &str, secs: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_link_up(replica: &mut Conn) {
    wait_until("the replica's link to come up", 30, || {
        replica.info("replication", "master_link_status") == "up"
    });
}

/// The replica has applied everything its master has sent.
fn wait_caught_up(master: &mut Conn, replica: &mut Conn) {
    wait_until("the replica to catch up", 60, || {
        let offset = master.info("replication", "master_repl_offset");
        replica.info("replication", "slave_repl_offset") == offset
            && master.info("replication", "master_repl_offset") == offset
    });
}

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

// ── Field helpers ─────────────────────────────────────────────────────────────

/// Milliseconds since the Unix epoch, now.
fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// A server started with `conf` as its configuration file.
fn start_with_conf(extra: &[&str], conf: &str) -> Server {
    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::write(dir.join("kividb.conf"), conf).unwrap();
    let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
    let (child, port) = start_verified(|port| kividb(&dir, port, &args, &[]));
    let server = Server {
        port,
        dir,
        child,
        args,
        env: Vec::new(),
    };
    assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
    server
}

/// Sleep until `extra` ms past `at` (unix ms), not at all if that has gone
/// by: a plain `at - now` underflows when the setup took longer than planned.
fn sleep_past(at: u64, extra: u64) {
    let wait = (at + extra).saturating_sub(unix_ms_now());
    std::thread::sleep(Duration::from_millis(wait));
}

// ── Set helpers ───────────────────────────────────────────────────────────────

fn ints(v: &V) -> Vec<i64> {
    v.arr().iter().map(V::i).collect()
}

fn arr(items: &[i64]) -> V {
    V::Arr(items.iter().map(|n| V::Int(*n)).collect())
}

fn strs(items: &[&str]) -> V {
    V::Arr(items.iter().map(|s| V::Str(s.to_string())).collect())
}

fn sorted_members(c: &mut Conn, key: &str) -> Vec<String> {
    let mut members: Vec<String> = c
        .cmd(&["SMEMBERS", key])
        .arr()
        .iter()
        .map(|m| m.s().to_string())
        .collect();
    members.sort();
    members
}

/// What `key` holds, as clients see it: a set's members, sorted, each with
/// its deadline (`SPEXPIRETIME`, unix ms, -1 for none), or the type.
fn state(c: &mut Conn, key: &str) -> String {
    match c.cmd(&["TYPE", key]).s() {
        "set" => {
            let mut out = Vec::new();
            for member in sorted_members(c, key) {
                let at = c.cmd(&["SPEXPIRETIME", key, "MEMBERS", "1", &member]);
                out.push(format!("{member}@{}", ints(&at)[0]));
            }
            format!("set {out:?}")
        }
        other => other.to_string(),
    }
}

fn states(c: &mut Conn, keys: &[String]) -> Vec<String> {
    keys.iter().map(|key| state(c, key)).collect()
}

/// The keys hold the same on both.
fn assert_same(master: &mut Conn, replica: &mut Conn, keys: &[String]) {
    wait_caught_up(master, replica);
    let (m, r) = (states(master, keys), states(replica, keys));
    let differ: Vec<String> = keys
        .iter()
        .zip(m.iter().zip(&r))
        .filter(|(_, (a, b))| a != b)
        .map(|(key, (a, b))| format!("{key}: master {a}, replica {b}"))
        .collect();
    assert!(
        differ.is_empty(),
        "{} keys differ: {differ:?}",
        differ.len()
    );
    assert_eq!(master.cmd(&["DBSIZE"]), replica.cmd(&["DBSIZE"]));
    for key in keys {
        assert_eq!(
            master.cmd(&["DEBUG", "DIGEST-VALUE", key]),
            replica.cmd(&["DEBUG", "DIGEST-VALUE", key]),
            "{key}"
        );
    }
}

/// With the sweep off, a set for each store command with a member past its
/// time and still held, then `ZUNIONSTORE`, `ZINTERSTORE`, `ZDIFFSTORE` and
/// `SORT ... STORE` over it: each stores the two members left. The names of
/// the sets and of what was stored; the sweep is on again after.
fn store_over_due(c: &mut Conn, prefix: &str) -> Vec<String> {
    assert_eq!(c.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).s(), "OK");
    let names = ["zunion", "zinter", "zdiff", "sort"];
    for name in names {
        let src = format!("{prefix}due:{name}");
        assert_eq!(c.cmd(&["SADD", &src, "a", "b", "c"]).i(), 3);
        assert_eq!(
            c.cmd(&["SPEXPIRE", &src, "1", "MEMBERS", "1", "a"]),
            arr(&[1])
        );
    }
    std::thread::sleep(Duration::from_millis(20));
    let mut keys = Vec::new();
    for name in names {
        let src = format!("{prefix}due:{name}");
        let dst = format!("{prefix}stored:{name}");
        let stored = match name {
            "zunion" => c.cmd(&["ZUNIONSTORE", &dst, "1", &src]),
            "zinter" => c.cmd(&["ZINTERSTORE", &dst, "1", &src]),
            "zdiff" => c.cmd(&["ZDIFFSTORE", &dst, "1", &src]),
            _ => c.cmd(&["SORT", &src, "ALPHA", "STORE", &dst]),
        };
        assert_eq!(stored.i(), 2, "{name}");
        keys.push(src);
        keys.push(dst);
    }
    assert_eq!(c.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "1"]).s(), "OK");
    keys
}

/// Sets of each encoding with member deadlines at `far` and after, made
/// every way there is; their names.
fn fixture(c: &mut Conn, prefix: &str, far: u64) -> Vec<String> {
    let at = |n: u64| (far + n).to_string();
    let key = |name: &str| format!("{prefix}{name}");
    let small = key("small");
    assert_eq!(c.cmd(&["SADD", &small, "a", "b", "c"]).i(), 3);
    assert_eq!(
        c.cmd(&["SPEXPIREAT", &small, &at(0), "MEMBERS", "2", "a", "b"]),
        arr(&[1, 1])
    );
    let ints_key = key("ints");
    assert_eq!(c.cmd(&["SADD", &ints_key, "1", "2", "3"]).i(), 3);
    assert_eq!(
        c.cmd(&["SPEXPIREAT", &ints_key, &at(1), "MEMBERS", "1", "2"]),
        arr(&[1])
    );
    let big = key("big");
    let many: Vec<String> = (0..300).map(|i| format!("m{i}")).collect();
    let mut sadd = vec!["SADD", big.as_str()];
    sadd.extend(many.iter().map(String::as_str));
    assert_eq!(c.cmd(&sadd).i(), 300);
    assert_eq!(
        c.cmd(&[
            "SEXPIREAT",
            &big,
            &((far + 2_000) / 1000).to_string(),
            "MEMBERS",
            "3",
            "m1",
            "m2",
            "m3"
        ]),
        arr(&[1, 1, 1])
    );
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", &big]).s(), "hashtable");
    let added = key("added");
    assert_eq!(
        c.cmd(&["SADDEX", &added, "PXAT", &at(3), "MEMBERS", "2", "x", "y"])
            .i(),
        1
    );
    assert_eq!(c.cmd(&["SADDEX", &added, "MEMBERS", "1", "z"]).i(), 1);
    let persisted = key("persisted");
    assert_eq!(c.cmd(&["SADD", &persisted, "p", "q"]).i(), 2);
    assert_eq!(
        c.cmd(&["SPEXPIREAT", &persisted, &at(4), "MEMBERS", "1", "p"]),
        arr(&[1])
    );
    assert_eq!(
        c.cmd(&["SPERSIST", &persisted, "MEMBERS", "1", "p"]),
        arr(&[1])
    );
    vec![small, ints_key, big, added, persisted]
}

/// The next keyspace event `sub` receives: `(event, key)`.
fn next_event(sub: &mut Conn) -> (String, String) {
    let message = sub.read();
    let parts = message.arr();
    let channel = parts[2].s();
    let event = channel.rsplit(':').next().unwrap().to_string();
    (event, parts[3].s().to_string())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// Each command answers and refuses as Redis 8.12 does (recorded against
/// `redis:8.12.2`).
#[test]
fn replies_and_errors_follow_redis_8_12() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert_eq!(c.cmd(&["SADD", "s", "a", "b", "c"]).i(), 3);
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", "s"]).s(), "listpack");
    assert_eq!(
        c.cmd(&["SPEXPIRE", "s", "100000", "MEMBERS", "3", "a", "b", "zz"]),
        arr(&[1, 1, -2])
    );
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", "s"]).s(), "listpackex");
    assert_eq!(
        c.cmd(&["SPEXPIRE", "s", "100000", "NX", "MEMBERS", "2", "a", "c"]),
        arr(&[0, 1])
    );
    assert_eq!(
        c.cmd(&["SPEXPIRE", "s", "50000", "GT", "MEMBERS", "1", "a"]),
        arr(&[0])
    );
    assert_eq!(
        c.cmd(&["SPEXPIRE", "s", "50000", "LT", "MEMBERS", "1", "a"]),
        arr(&[1])
    );
    assert_eq!(
        c.cmd(&["SPEXPIRE", "s", "50000", "MEMBERS", "1", "b", "XX"]),
        arr(&[1])
    );
    let ttl = ints(&c.cmd(&["STTL", "s", "MEMBERS", "3", "a", "c", "zz"]));
    assert!((49..=50).contains(&ttl[0]), "{ttl:?}");
    assert!((99..=100).contains(&ttl[1]), "{ttl:?}");
    assert_eq!(ttl[2], -2);
    let pttl = ints(&c.cmd(&["SPTTL", "s", "MEMBERS", "1", "a"]))[0];
    assert!((40_000..=50_000).contains(&pttl), "{pttl}");
    let at = ints(&c.cmd(&["SPEXPIRETIME", "s", "MEMBERS", "1", "a"]))[0];
    let now = unix_ms_now() as i64;
    assert!((now + 40_000..=now + 50_000).contains(&at), "{at}");
    let secs = ints(&c.cmd(&["SEXPIRETIME", "s", "MEMBERS", "1", "a"]))[0];
    assert!((secs * 1000 - at).abs() < 1000, "{secs} {at}");
    assert_eq!(
        c.cmd(&["SPERSIST", "s", "MEMBERS", "2", "a", "zz"]),
        arr(&[1, -2])
    );
    assert_eq!(c.cmd(&["SPERSIST", "s", "MEMBERS", "1", "a"]), arr(&[-1]));
    assert_eq!(c.cmd(&["STTL", "s", "members", "1", "a"]), arr(&[-1]));
    assert_eq!(
        c.cmd(&["SEXPIRE", "s", "0", "MEMBERS", "2", "b", "zz"]),
        arr(&[2, -2])
    );
    assert_eq!(
        c.cmd(&["SEXPIREAT", "s", "1", "MEMBERS", "1", "c"]),
        arr(&[2])
    );
    assert_eq!(c.cmd(&["SMEMBERS", "s"]), strs(&["a"]));
    assert_eq!(
        c.cmd(&["SEXPIRE", "s", "10", "MEMBERS", "2", "a", "a"]),
        arr(&[1, 1])
    );
    assert_eq!(
        c.cmd(&["SPERSIST", "s", "MEMBERS", "2", "a", "a"]),
        arr(&[1, -1])
    );
    assert_eq!(
        c.cmd(&["SEXPIRE", "nokey", "10", "MEMBERS", "1", "a"]),
        arr(&[-2])
    );
    assert_eq!(c.cmd(&["STTL", "nokey", "MEMBERS", "1", "a"]), arr(&[-2]));

    // SADDEX
    assert_eq!(c.cmd(&["SADDEX", "x", "MEMBERS", "1", "a"]).i(), 1);
    assert_eq!(c.cmd(&["SADDEX", "x", "MEMBERS", "1", "a"]).i(), 0);
    assert_eq!(
        c.cmd(&["SADDEX", "x", "KEEPTTL", "MEMBERS", "1", "a"]).i(),
        0
    );
    assert_eq!(
        c.cmd(&["SADDEX", "x", "EX", "100", "MEMBERS", "1", "a"])
            .i(),
        1
    );
    assert_eq!(
        c.cmd(&["SADDEX", "x", "EX", "100", "MEMBERS", "1", "a"])
            .i(),
        1
    );
    assert_eq!(
        c.cmd(&["SADDEX", "x", "KEEPTTL", "MEMBERS", "1", "a"]).i(),
        0
    );
    assert_eq!(c.cmd(&["SADDEX", "x", "MNX", "MEMBERS", "1", "b"]).i(), 1);
    assert_eq!(
        c.cmd(&["SADDEX", "x", "MXX", "MEMBERS", "2", "a", "b"]).i(),
        1
    );
    assert_eq!(
        c.cmd(&["SADDEX", "x", "MXX", "EX", "5", "MEMBERS", "2", "a", "b"])
            .i(),
        1
    );
    assert_eq!(
        c.cmd(&["SADDEX", "x", "PXAT", "1", "MEMBERS", "2", "a", "zz"])
            .i(),
        1
    );
    assert_eq!(c.cmd(&["SMEMBERS", "x"]), strs(&["b"]));
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", "x"]).s(), "listpackex");
    assert_eq!(
        c.cmd(&["SADDEX", "x", "EXAT", "0", "MEMBERS", "1", "newm"])
            .i(),
        0
    );
    assert_eq!(
        c.cmd(&["SADDEX", "x", "ex", "5", "mnx", "members", "1", "q"])
            .i(),
        1
    );
    assert_eq!(
        c.cmd(&["SADDEX", "nokey", "MXX", "EX", "10", "MEMBERS", "1", "a"])
            .i(),
        0
    );
    assert_eq!(c.cmd(&["EXISTS", "nokey"]).i(), 0);
    assert_eq!(c.cmd(&["SADDEX", "y", "MEMBERS", "2", "1", "2"]).i(), 1);
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", "y"]).s(), "intset");
    assert_eq!(
        c.cmd(&["SADDEX", "y", "EX", "100", "MEMBERS", "1", "3"])
            .i(),
        1
    );
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", "y"]).s(), "listpackex");

    assert_eq!(c.cmd(&["SET", "str", "v"]).s(), "OK");
    let wrongtype = "WRONGTYPE Operation against a key holding the wrong kind of value";
    let refused: &[(&[&str], &str)] = &[
        (
            &["SEXPIRE", "s", "10", "NX", "NX", "NX"],
            "ERR missing MEMBERS argument",
        ),
        (
            &["SEXPIRE", "s", "10", "NX", "MEMBERS", "1"],
            "ERR MEMBERS requires at least nummembers and one member argument",
        ),
        (
            &["SEXPIRE", "s", "abc", "MEMBERS", "1", "a"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["SEXPIRE", "s", "10.5", "MEMBERS", "1", "a"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["SEXPIRE", "s", "-5", "MEMBERS", "1", "a"],
            "ERR invalid expire time, must be >= 0",
        ),
        (
            &["SPEXPIREAT", "s", "-1", "MEMBERS", "1", "a"],
            "ERR invalid expire time, must be >= 0",
        ),
        (
            &["SEXPIRE", "s", "10", "MEMBERS", "1", "a", "NX", "XX"],
            "ERR Multiple condition flags specified",
        ),
        (
            &[
                "SEXPIRE", "s", "10", "MEMBERS", "1", "a", "MEMBERS", "1", "b",
            ],
            "ERR MEMBERS keyword specified multiple times",
        ),
        (
            &["SEXPIRE", "s", "10", "NX", "XX", "YY"],
            "ERR unknown argument: YY",
        ),
        (
            &["SEXPIRE", "s", "10", "MEMBERS", "01", "a"],
            "ERR Parameter `numMembers` should be greater than 0",
        ),
        (&["SEXPIRE", "str", "10", "MEMBERS", "1", "a"], wrongtype),
        (
            &["STTL", "s", "MEMBERS", "0", "a"],
            "ERR Number of members must be a positive integer",
        ),
        (
            &["SPERSIST", "s", "MEMBERS", "x", "a"],
            "ERR Number of members must be a positive integer",
        ),
        (
            &["STTL", "s", "MEMBERS", "1", "a", "b"],
            "ERR The `nummembers` parameter must match the number of arguments",
        ),
        (
            &["SPERSIST", "s", "NX", "MEMBERS", "1", "a"],
            "ERR Mandatory argument MEMBERS is missing or not at the right position",
        ),
        (
            &["STTL", "s", "MEMBERS", "1"],
            "ERR wrong number of arguments for 'sttl' command",
        ),
        (&["STTL", "str", "MEMBERS", "1", "a"], wrongtype),
        (&["SPERSIST", "str", "MEMBERS", "1", "a"], wrongtype),
        (
            &["SADDEX", "x", "EX", "5", "KEEPTTL", "MEMBERS", "1", "a"],
            "ERR Only one of EX, PX, EXAT, PXAT or KEEPTTL arguments can be specified",
        ),
        (
            &["SADDEX", "x", "MNX", "MXX", "MEMBERS", "1", "a"],
            "ERR Only one of MXX or MNX arguments can be specified",
        ),
        (
            &["SADDEX", "x", "EX", "5", "NX"],
            "ERR unknown argument: NX",
        ),
        (
            &["SADDEX", "x", "MEMBERS", "1", "a", "b"],
            "ERR unknown argument: b",
        ),
        (
            &["SADDEX", "x", "MEMBERS", "0", "a"],
            "ERR invalid number of members",
        ),
        (
            &["SADDEX", "x", "EX", "5", "MEMBERS"],
            "ERR wrong number of arguments for 'saddex' command",
        ),
        (
            &["SADDEX", "x", "EX", "99999999999999", "MEMBERS", "1", "a"],
            "ERR invalid expire time in 'saddex' command",
        ),
        (
            &["SADDEX", "x", "EX", "-1", "MEMBERS", "1", "a"],
            "ERR invalid expire time, must be >= 0",
        ),
        (&["SADDEX", "str", "MEMBERS", "1", "a"], wrongtype),
    ];
    for (args, want) in refused {
        assert_eq!(c.cmd(args), V::Err(want.to_string()), "{args:?}");
    }
    // Nothing refused made or changed a key.
    assert_eq!(c.cmd(&["SMEMBERS", "s"]), strs(&["a"]));
    assert_eq!(c.cmd(&["STTL", "s", "MEMBERS", "1", "a"]), arr(&[-1]));
}

/// A member past its time is gone for every read, and goes from the set:
/// found by a read (the sweep held off), or by the master's sweep. The set
/// it empties goes with it. Each removal is a `sexpired` event, and an
/// emptied set's a `del` after it, as in Redis.
#[test]
fn a_member_past_its_time_goes_and_takes_an_emptied_set_with_it() {
    let server = start_with_conf(&[], "notify-keyspace-events KEA\n");
    let mut c = server.conn();
    let mut sub = server.conn();
    assert_eq!(
        sub.cmd(&["PSUBSCRIBE", "__keyevent@0__:*"]),
        V::Arr(vec![
            V::Str("psubscribe".into()),
            V::Str("__keyevent@0__:*".into()),
            V::Int(1)
        ])
    );
    assert_eq!(c.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).s(), "OK");
    assert_eq!(c.cmd(&["SADD", "lazy", "a", "b"]).i(), 2);
    assert_eq!(
        c.cmd(&["SPEXPIRE", "lazy", "100", "MEMBERS", "1", "a"]),
        arr(&[1])
    );
    assert_eq!(c.cmd(&["SADD", "only", "x"]).i(), 1);
    assert_eq!(
        c.cmd(&["SPEXPIRE", "only", "100", "MEMBERS", "1", "x"]),
        arr(&[1])
    );
    for want in [
        ("sadd", "lazy"),
        ("sexpire", "lazy"),
        ("sadd", "only"),
        ("sexpire", "only"),
    ] {
        assert_eq!(next_event(&mut sub), (want.0.into(), want.1.into()));
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(c.cmd(&["SISMEMBER", "lazy", "a"]).i(), 0);
    assert_eq!(c.cmd(&["SCARD", "lazy"]).i(), 1);
    assert_eq!(c.cmd(&["SMEMBERS", "lazy"]), strs(&["b"]));
    assert_eq!(
        c.cmd(&["SPTTL", "lazy", "MEMBERS", "2", "a", "b"]),
        arr(&[-2, -1])
    );
    assert_eq!(c.cmd(&["SCARD", "only"]).i(), 0);
    assert_eq!(c.cmd(&["EXISTS", "only"]).i(), 0);
    assert_eq!(next_event(&mut sub), ("sexpired".into(), "lazy".into()));
    assert_eq!(next_event(&mut sub), ("sexpired".into(), "only".into()));
    assert_eq!(next_event(&mut sub), ("del".into(), "only".into()));
    // `SADDEX` says `sadd` for any change, a TTL removed included, and
    // `sexpire` after it when it set TTLs, as Redis 8.12 does.
    assert_eq!(
        c.cmd(&["SADDEX", "lazy", "EX", "100", "MEMBERS", "1", "b"])
            .i(),
        1
    );
    assert_eq!(next_event(&mut sub), ("sadd".into(), "lazy".into()));
    assert_eq!(next_event(&mut sub), ("sexpire".into(), "lazy".into()));
    assert_eq!(c.cmd(&["SADDEX", "lazy", "MEMBERS", "1", "b"]).i(), 1);
    assert_eq!(next_event(&mut sub), ("sadd".into(), "lazy".into()));

    // The sweep.
    assert_eq!(c.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "1"]).s(), "OK");
    assert_eq!(
        c.cmd(&["SADDEX", "swept", "PX", "100", "MEMBERS", "2", "a", "b"])
            .i(),
        1
    );
    assert_eq!(next_event(&mut sub), ("sadd".into(), "swept".into()));
    assert_eq!(next_event(&mut sub), ("sexpire".into(), "swept".into()));
    wait_until("the sweep to take the set", 20, || {
        c.cmd(&["DBSIZE"]).i() == 1
    });
    assert_eq!(next_event(&mut sub), ("sexpired".into(), "swept".into()));
    assert_eq!(next_event(&mut sub), ("del".into(), "swept".into()));
}

/// A replica holds what its master holds, member by member and deadline by
/// deadline: sets it took by full sync, the writes after it, the store
/// commands and `SMOVE`, the members its master removed for their time,
/// and the writes it took by partial resync.
#[test]
fn a_replica_holds_the_same_members_and_deadlines() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    let far = unix_ms_now() + 3_600_000;
    let mut keys = fixture(&mut m, "full:", far);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same(&mut m, &mut r, &keys);

    keys.extend(fixture(&mut m, "live:", far + 100));
    let short = unix_ms_now() + 3_000;
    for i in 0..20 {
        let key = format!("short:{i}");
        assert_eq!(m.cmd(&["SADD", &key, "a", "b", "c"]).i(), 3);
        assert_eq!(
            m.cmd(&[
                "SPEXPIREAT",
                &key,
                &short.to_string(),
                "MEMBERS",
                "2",
                "a",
                "b"
            ]),
            arr(&[1, 1])
        );
        keys.push(key);
    }
    let gone = "short:gone".to_string();
    assert_eq!(
        m.cmd(&[
            "SADDEX",
            &gone,
            "PXAT",
            &short.to_string(),
            "MEMBERS",
            "1",
            "a"
        ])
        .i(),
        1
    );
    keys.push(gone.clone());
    // Writes with deadlines of their own, merged as Redis merges them.
    for (cmd, dst) in [
        ("SUNIONSTORE", "store:union"),
        ("SINTERSTORE", "store:inter"),
        ("SDIFFSTORE", "store:diff"),
    ] {
        assert!(m.cmd(&[cmd, dst, "full:small", "live:small"]).i() >= 0);
        keys.push(dst.to_string());
    }
    assert_eq!(m.cmd(&["SMOVE", "full:big", "moved", "m1"]).i(), 1);
    assert_eq!(m.cmd(&["SMOVE", "full:big", "moved", "m10"]).i(), 1);
    keys.push("moved".to_string());
    assert_eq!(
        state(&mut m, "store:union"),
        format!("set [\"a@{}\", \"b@{}\", \"c@-1\"]", far + 100, far + 100)
    );
    assert_eq!(
        state(&mut m, "store:inter"),
        format!("set [\"a@{far}\", \"b@{far}\", \"c@-1\"]")
    );
    assert_eq!(state(&mut m, "store:diff"), "none");
    assert_eq!(
        state(&mut m, "moved"),
        format!("set [\"m1@{}\", \"m10@-1\"]", (far + 2_000) / 1000 * 1000)
    );
    sleep_past(short, 200);
    wait_until(
        "the master to remove the members past their time",
        30,
        || m.cmd(&["SCARD", "short:0"]).i() == 1 && m.cmd(&["EXISTS", "short:gone"]).i() == 0,
    );
    assert_same(&mut m, &mut r, &keys);
    assert_eq!(state(&mut r, "short:7"), "set [\"c@-1\"]");

    // Store commands over a set with a member past its time that the
    // master still holds (no sweep): the master removes it first, and the
    // replica stores the same.
    keys.extend(store_over_due(&mut m, ""));
    assert_same(&mut m, &mut r, &keys);

    // A replica scans and samples the set as it holds it, and leaves out
    // the members past their time that its master has not removed yet.
    assert_eq!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).s(), "OK");
    let many: Vec<String> = (0..300).map(|i| format!("m{i}")).collect();
    let mut sadd = vec!["SADD", "scan:big"];
    sadd.extend(many.iter().map(String::as_str));
    assert_eq!(m.cmd(&sadd).i(), 300);
    assert_eq!(
        m.cmd(&[
            "SPEXPIRE", "scan:big", "1", "MEMBERS", "3", "m0", "m1", "m2"
        ]),
        arr(&[1, 1, 1])
    );
    keys.push("scan:big".to_string());
    wait_caught_up(&mut m, &mut r);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(r.cmd(&["OBJECT", "ENCODING", "scan:big"]).s(), "hashtable");
    assert_eq!(r.cmd(&["SCARD", "scan:big"]).i(), 297);
    let (mut cursor, mut seen, mut pages) = ("0".to_string(), Vec::new(), 0);
    loop {
        let page = r.cmd(&["SSCAN", "scan:big", &cursor, "COUNT", "10"]);
        let page = page.arr();
        cursor = page[0].s().to_string();
        seen.extend(page[1].arr().iter().map(|m| m.s().to_string()));
        pages += 1;
        if cursor == "0" {
            break;
        }
    }
    assert!(pages > 1, "one page");
    seen.sort();
    seen.dedup();
    let mut live: Vec<String> = many[3..].to_vec();
    live.sort();
    assert_eq!(seen, live);
    let hidden = |m: &V| ["m0", "m1", "m2"].contains(&m.s());
    for _ in 0..50 {
        assert!(!hidden(&r.cmd(&["SRANDMEMBER", "scan:big"])));
    }
    let picks = r.cmd(&["SRANDMEMBER", "scan:big", "-1000"]);
    assert_eq!(picks.arr().len(), 1000);
    assert!(!picks.arr().iter().any(hidden));
    let distinct = r.cmd(&["SRANDMEMBER", "scan:big", "290"]);
    assert_eq!(distinct.arr().len(), 290);
    assert!(!distinct.arr().iter().any(hidden));
    assert_eq!(r.cmd(&["SRANDMEMBER", "scan:big", "1000"]).arr().len(), 297);
    assert_eq!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "1"]).s(), "OK");
    wait_until("the sweep to take the members", 30, || {
        m.cmd(&["SCARD", "scan:big"]).i() == 297
    });
    assert_same(&mut m, &mut r, &keys);

    // A partial resync: the replica shut down cleanly (it saves its
    // dataset and where it was), writes made meanwhile, and started again.
    let partial = m.info("stats", "sync_partial_ok");
    drop(r);
    replica.shutdown();
    assert_eq!(
        m.cmd(&[
            "SPEXPIREAT",
            "live:big",
            &(far + 7).to_string(),
            "MEMBERS",
            "2",
            "m100",
            "m101"
        ]),
        arr(&[1, 1])
    );
    assert_eq!(
        m.cmd(&["SPERSIST", "live:small", "MEMBERS", "1", "a"]),
        arr(&[1])
    );
    assert_eq!(
        m.cmd(&[
            "SADDEX",
            "live:added",
            "KEEPTTL",
            "MEMBERS",
            "2",
            "x",
            "new"
        ])
        .i(),
        1
    );
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same(&mut m, &mut r, &keys);
    assert_ne!(
        m.info("stats", "sync_partial_ok"),
        partial,
        "no partial resync"
    );
}

/// Deadlines come back after a kill, from the AOF replayed, from the AOF
/// after a rewrite, and from a snapshot: the same members, each with the
/// same absolute deadline.
#[test]
fn deadlines_come_back_from_the_aof_a_rewrite_and_a_snapshot() {
    let mut server = start_with_conf(&["--aof"], "appendfsync always\n");
    let mut c = server.conn();
    let far = unix_ms_now() + 3_600_000;
    let mut keys = fixture(&mut c, "", far);
    // A member past its time before the kill: its removal is logged.
    assert_eq!(c.cmd(&["SADD", "soon", "a", "b"]).i(), 2);
    assert_eq!(
        c.cmd(&["SPEXPIRE", "soon", "50", "MEMBERS", "1", "a"]),
        arr(&[1])
    );
    keys.push("soon".to_string());
    wait_until("the sweep to take the member", 20, || {
        c.cmd(&["SCARD", "soon"]).i() == 1
    });
    let before = states(&mut c, &keys);
    assert_eq!(c.cmd(&["SET", "last", "1"]).s(), "OK");
    wait_until("the writes to reach the AOF", 10, || {
        count(&server.aof(), b"$4\r\nlast\r\n") == 1
    });
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_eq!(states(&mut c, &keys), before, "after the AOF replay");

    assert!(c.cmd(&["BGREWRITEAOF"]).s().contains("rewriting"));
    wait_until("the rewrite", 60, || {
        c.info("persistence", "aof_rewrite_in_progress") == "0"
            && c.info("persistence", "aof_rewrite_scheduled") == "0"
    });
    assert_eq!(
        c.cmd(&[
            "SPEXPIREAT",
            "small",
            &(far + 9).to_string(),
            "MEMBERS",
            "1",
            "c"
        ]),
        arr(&[1])
    );
    let before = states(&mut c, &keys);
    assert_eq!(c.cmd(&["SET", "last", "2"]).s(), "OK");
    std::thread::sleep(Duration::from_millis(1_500));
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_eq!(states(&mut c, &keys), before, "after the rewrite");

    // Store commands over a set with a member past its time and still
    // held (no sweep): the AOF holds the removal ahead of each, so the
    // replay stores the same.
    let stored = store_over_due(&mut c, "aof:");
    let digests = |c: &mut Conn| -> Vec<V> {
        stored
            .iter()
            .map(|key| c.cmd(&["DEBUG", "DIGEST-VALUE", key]))
            .collect()
    };
    let before = (states(&mut c, &stored), digests(&mut c));
    assert_eq!(c.cmd(&["SET", "last", "3"]).s(), "OK");
    std::thread::sleep(Duration::from_millis(1_500));
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_eq!(
        (states(&mut c, &stored), digests(&mut c)),
        before,
        "after the AOF replay of the stores"
    );

    let mut plain = Server::start(&[]);
    let mut c = plain.conn();
    let keys = fixture(&mut c, "", far);
    let before = states(&mut c, &keys);
    assert_eq!(c.cmd(&["SAVE"]).s(), "OK");
    plain.shutdown();
    plain.restart();
    let mut c = plain.conn();
    assert_eq!(states(&mut c, &keys), before, "after the snapshot");
    assert_eq!(c.cmd(&["OBJECT", "ENCODING", "small"]).s(), "listpackex");
}

/// A set given its first member TTL while a reader that took it before
/// still reads it: the reader reads every member.
#[test]
fn a_reader_reads_every_member_of_a_set_given_its_first_ttl_meanwhile() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let mut reader = server.conn();
    let many: Vec<String> = (0..5_000).map(|i| format!("m{i}")).collect();
    for key in ["plain", "s", "t"] {
        let mut sadd = vec!["SADD", key];
        sadd.extend(many.iter().map(String::as_str));
        assert_eq!(c.cmd(&sadd).i(), 5_000);
    }
    let stop = std::sync::atomic::AtomicBool::new(false);
    let (reads, turns) = std::thread::scope(|scope| {
        let reads = scope.spawn(|| {
            let mut reads = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let got = reader.cmd(&["SINTER", "s", "t"]).arr().len();
                assert_eq!(got, 5_000, "SINTER after {reads} reads");
                reads += 1;
            }
            reads
        });
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut turns = 0u64;
        while Instant::now() < deadline && !reads.is_finished() {
            // Plain again, then its first member TTL.
            assert_eq!(c.cmd(&["COPY", "plain", "s", "REPLACE"]).i(), 1);
            assert_eq!(
                c.cmd(&["SPEXPIRE", "s", "100000", "MEMBERS", "1", "m0"]),
                arr(&[1])
            );
            turns += 1;
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        (reads.join().expect("the reader"), turns)
    });
    assert!(reads > 10 && turns > 10, "{reads} reads, {turns} turns");
}

/// `COPY`, `RENAME` and `MIGRATE` carry each member's deadline.
#[test]
fn deadlines_travel_with_copy_rename_and_migrate() {
    let source = Server::start(&[]);
    let target = Server::start(&[]);
    let (mut a, mut b) = (source.conn(), target.conn());
    let far = unix_ms_now() + 3_600_000;
    let keys = fixture(&mut a, "", far);
    let before = states(&mut a, &keys);
    assert_eq!(a.cmd(&["COPY", "small", "small:copy"]).i(), 1);
    assert_eq!(state(&mut a, "small:copy"), before[0]);
    // The copy is its own: a deadline changed on it leaves the original.
    assert_eq!(
        a.cmd(&["SPERSIST", "small:copy", "MEMBERS", "1", "a"]),
        arr(&[1])
    );
    assert_eq!(state(&mut a, "small"), before[0]);
    assert_eq!(a.cmd(&["RENAME", "big", "big:renamed"]).s(), "OK");
    assert_eq!(state(&mut a, "big:renamed"), before[2]);
    assert_eq!(a.cmd(&["RENAME", "big:renamed", "big"]).s(), "OK");
    let port = target.port.to_string();
    assert_eq!(
        a.cmd(&["MIGRATE", "127.0.0.1", &port, "small", "0", "5000"])
            .s(),
        "OK"
    );
    let mut rest = vec![
        "MIGRATE",
        "127.0.0.1",
        port.as_str(),
        "",
        "0",
        "5000",
        "KEYS",
    ];
    rest.extend(keys[1..].iter().map(String::as_str));
    assert_eq!(a.cmd(&rest).s(), "OK");
    assert_eq!(states(&mut b, &keys), before);
    assert_eq!(a.cmd(&["EXISTS", "small", "ints", "big"]).i(), 0);
}
