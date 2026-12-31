// tests/on_disk_saving.rs
//
// What is saved and sent of a dataset whose values are on disk: a snapshot, a
// full sync and the base of an AOF have every key with its value, as if all of
// them were in memory, whatever is written meanwhile.
#![cfg(debug_assertions)]
#![allow(clippy::disallowed_methods)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    port: u16,
    dir: std::sync::Arc<tempfile::TempDir>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Conn(BufReader<TcpStream>);

impl Conn {
    fn send(&mut self, line: &str) {
        let args: Vec<&str> = line.split_whitespace().collect();
        let mut out = format!("*{}\r\n", args.len());
        for arg in args {
            out += &format!("${}\r\n{arg}\r\n", arg.len());
        }
        self.0.get_mut().write_all(out.as_bytes()).unwrap();
    }

    /// The next reply, on one line: a list as `[a b]`.
    fn read(&mut self) -> String {
        let mut line = String::new();
        assert!(self.0.read_line(&mut line).unwrap() > 0, "closed");
        let (kind, rest) = line.trim_end().split_at(1);
        match kind {
            "$" if rest == "-1" => "(nil)".into(),
            "$" => {
                let mut bytes = vec![0; rest.parse::<usize>().unwrap() + 2];
                self.0.read_exact(&mut bytes).unwrap();
                bytes.truncate(bytes.len() - 2);
                String::from_utf8(bytes).unwrap()
            }
            "*" if rest == "-1" => "(nil)".into(),
            "*" => {
                let n = rest.parse::<usize>().unwrap();
                let items: Vec<String> = (0..n).map(|_| self.read()).collect();
                format!("[{}]", items.join(" "))
            }
            _ => line.trim_end().trim_start_matches(['+', ':']).into(),
        }
    }

    fn cmd(&mut self, line: &str) -> String {
        self.send(line);
        self.read()
    }
}

impl Server {
    fn start(io: &str, extra: &[&str]) -> Server {
        Self::start_in(std::sync::Arc::new(tempfile::tempdir().unwrap()), io, extra)
    }

    fn start_in(dir: std::sync::Arc<tempfile::TempDir>, io: &str, extra: &[&str]) -> Server {
        Self::start_with(dir, io, extra, &[])
    }

    fn start_with(
        dir: std::sync::Arc<tempfile::TempDir>,
        io: &str,
        extra: &[&str],
        env: &[(&str, &str)],
    ) -> Server {
        let (child, port) = common::start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--enable-debug-command", "yes", "--threads", "3"])
                .args(["--io-model", io])
                .args(extra)
                .envs(env.iter().copied())
                .current_dir(dir.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        });
        Server { child, port, dir }
    }

    fn conn(&self) -> Conn {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        Conn(BufReader::new(stream))
    }
}

fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["uring", "tokio"]
    } else {
        &["tokio"]
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < until, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn number(conn: &mut Conn, line: &str) -> i64 {
    let reply = conn.cmd(line);
    reply.parse().unwrap_or_else(|_| panic!("{line}: {reply}"))
}

fn info(conn: &mut Conn, name: &str) -> i64 {
    let all = conn.cmd("INFO all");
    let line = all.lines().find_map(|line| line.strip_prefix(name));
    line.unwrap_or_else(|| panic!("no {name}")).parse().unwrap()
}

fn value(i: usize) -> String {
    format!("{i}:{}", "v".repeat(1000 + i % 100))
}

/// Every kind of value that goes to disk, some with a time to live, some kept out
/// of eviction, some renamed since.
fn fill(conn: &mut Conn) -> Vec<String> {
    let long = value(3);
    assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
    for line in [
        format!("SET text {long}"),
        format!("SET timed {long} PXAT 9999999999999"),
        format!("RPUSH list a {long} b"),
        format!("SADD set x y {long}"),
        format!("ZADD zset 1.5 a -inf {long} inf c"),
        format!("HSET hash f 1 g {long}"),
        format!("HSET fields f 1 g {long}"),
        "HPEXPIREAT fields 9999999999999 FIELDS 1 f".into(),
        format!("SADD members x y {long}"),
        "SPEXPIREAT members 9999999999999 MEMBERS 1 x".into(),
        format!("XADD stream 1-1 f {long}"),
        "XGROUP CREATE stream g 0".into(),
        "XREADGROUP GROUP g c STREAMS stream >".into(),
        format!("JSON.SET json $ {{\"a\":[1,2.5,null,\"{long}\"]}}"),
        format!("ARSET array 7 {long}"),
        "BF.RESERVE bloom 0.01 100".into(),
        "BF.ADD bloom x".into(),
        "CF.ADD cuckoo x".into(),
        "CMS.INITBYDIM sketch 100 5".into(),
        "CMS.INCRBY sketch x 7".into(),
        "TS.CREATE series RETENTION 1000 LABELS k v".into(),
        "TS.MADD series 1 1 series 2 2 series 900 3".into(),
        format!("HSET before f {long}"),
        format!("SET other {long}"),
        "PEXPIREAT hash 9999999999999".into(),
        "PEXPIREAT series 9999999999999".into(),
        "BLESS SET list NO-EVICT".into(),
    ] {
        let reply = conn.cmd(&line);
        assert!(!reply.starts_with('-'), "{line}: {reply}");
    }
    let big: Vec<String> = (0..2000).map(|i| format!("m{i}")).collect();
    conn.cmd(&format!("SADD table {}", big.join(" ")));
    conn.cmd(&format!("SET large {}", "L".repeat(3 << 20)));
    conn.cmd("RENAME before after");
    let keys = conn.cmd("KEYS *");
    let keys: Vec<String> = keys[1..keys.len() - 1]
        .split(' ')
        .map(String::from)
        .collect();
    let went = number(conn, &format!("DEBUG TIER DEMOTE {}", keys.join(" ")));
    assert_eq!(went, keys.len() as i64);
    // Another key's record from here on, and one in another database.
    assert_eq!(conn.cmd("RENAME other renamed"), "OK");
    assert_eq!(conn.cmd("MOVE text 1"), "1");
    assert_eq!(number(conn, "DEBUG TIER RECORDS"), went);
    keys
}

/// What there is: each key's type, time to live, mark and value.
fn dataset(conn: &mut Conn) -> Vec<String> {
    let mut all = Vec::new();
    for db in [1, 0] {
        assert_eq!(conn.cmd(&format!("SELECT {db}")), "OK");
        let keys = conn.cmd("KEYS *");
        let mut keys: Vec<&str> = keys[1..keys.len() - 1].split(' ').collect();
        keys.sort_unstable();
        for key in keys.into_iter().filter(|key| !key.is_empty()) {
            let of = ["TYPE", "PEXPIRETIME", "DEBUG DIGEST-VALUE", "BLESS GET"];
            let of = of.map(|ask| conn.cmd(&format!("{ask} {key}")));
            all.push(format!("{db} {key} {}", of.join(" ")));
        }
    }
    all
}

fn in_step(conn: &mut Conn) {
    wait_until("the replica to be in step", || {
        conn.cmd("INFO replication")
            .contains("master_link_status:up")
    });
}

/// A snapshot, plain and compressed, a full sync and an AOF's base have what is on
/// disk, and nothing is read back into memory for them.
#[test]
fn what_is_on_disk_is_saved_and_sent() {
    for io in io_models() {
        for compressed in ["no", "yes"] {
            let extra = ["--rdbcompression", compressed];
            let server = Server::start(io, &extra);
            let mut conn = server.conn();
            fill(&mut conn);
            let records = number(&mut conn, "DEBUG TIER RECORDS");
            assert_eq!(conn.cmd("SAVE"), "OK", "{io} {compressed}");
            let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
            let dump = |dir: &tempfile::TempDir| dir.path().join("dump.kdb");
            std::fs::copy(dump(&server.dir), dump(&dir)).unwrap();
            let copy = Server::start(io, &extra);
            let mut replica = copy.conn();
            replica.cmd(&format!("REPLICAOF 127.0.0.1 {}", server.port));
            in_step(&mut replica);
            assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), records, "{io}");
            assert_eq!(number(&mut conn, "DEBUG TIER PROMOTED"), 0, "{io}");
            let loaded = Server::start_in(dir, io, &extra);
            // Read last: it reads all of it back.
            let (synced, loaded) = (dataset(&mut replica), dataset(&mut loaded.conn()));
            let all = dataset(&mut conn);
            assert_eq!(all.len(), 19, "{all:?}");
            assert!(all.iter().any(|key| key.contains("NO-EVICT")), "{all:?}");
            assert_eq!(loaded, all, "{io} {compressed}");
            assert_eq!(synced, all, "{io} {compressed}");
        }
    }
}

/// A rewritten AOF, and the server started from it.
#[test]
fn what_is_on_disk_is_in_a_rewritten_log() {
    for io in io_models() {
        let mut server = Server::start(io, &["--appendonly", "yes"]);
        let mut conn = server.conn();
        fill(&mut conn);
        conn.cmd("BGREWRITEAOF");
        wait_until("the rewrite", || {
            info(&mut conn, "aof_last_rewrite_time_ms:") >= 0
        });
        assert_eq!(number(&mut conn, "DEBUG TIER PROMOTED"), 0, "{io}");
        conn.cmd("SET since v");
        let all = dataset(&mut conn);
        server.child.kill().unwrap();
        server.child.wait().unwrap();
        let again = Server::start_in(server.dir.clone(), io, &["--appendonly", "yes"]);
        assert_eq!(dataset(&mut again.conn()), all, "{io}");
    }
}

/// A snapshot has the dataset as it was when it began, whatever becomes of the keys
/// while it reads their records: their records are other keys' by then, or gone.
#[test]
fn a_snapshot_keeps_what_it_began_with() {
    const KEYS: usize = 400;
    // Before it has asked where the records are, and after.
    let points = ["snapshot-writing", "snapshot-resolved"];
    for (io, point) in io_models().iter().flat_map(|io| points.map(|at| (io, at))) {
        let held_at = [("KIVIDB_TEST_FAILPOINTS", point)];
        let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
        let server = Server::start_with(dir, io, &[], &held_at);
        let (mut conn, mut other) = (server.conn(), server.conn());
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        for i in 0..KEYS {
            conn.cmd(&format!("SET k{i} {}", value(i)));
            conn.cmd(&format!("HSET h{i} n {i} t {}", value(i)));
            conn.cmd(&format!("DEBUG TIER DEMOTE k{i} h{i}"));
        }
        assert_eq!(conn.cmd("DEBUG TIER SLOW 30"), "OK");
        assert!(conn.cmd("BGSAVE").starts_with("Background"), "{io}");
        // Captured, and none of the records read.
        let held = server.dir.path().join(format!("failpoint.{point}.1"));
        wait_until("the capture", || held.exists());
        // Four ways for a record to be let go of or to change hands.
        for i in 0..KEYS {
            let line = match i % 4 {
                0 => format!("DEL k{i} h{i}"),
                1 => format!("SET k{i} other"),
                2 => format!("RENAME k{i} gone{i}"),
                _ => format!("MOVE h{i} 1"),
            };
            other.cmd(&line);
        }
        // New records, in the places of those that went.
        for i in 0..KEYS {
            other.cmd(&format!("SET new{i} {}", value(i + 7)));
            other.cmd(&format!("DEBUG TIER DEMOTE new{i}"));
        }
        std::fs::remove_file(&held).unwrap();
        wait_until("the save", || {
            info(&mut conn, "rdb_bgsave_in_progress:") == 0
        });
        let how = conn.cmd("INFO persistence");
        assert!(how.contains("rdb_last_bgsave_status:ok"), "{io}: {how}");
        assert_eq!(conn.cmd("DEBUG TIER SLOW 0"), "OK");
        let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
        let from = server.dir.path().join("dump.kdb");
        std::fs::copy(from, dir.path().join("dump.kdb")).unwrap();
        let loaded = Server::start_in(dir, io, &[]);
        let mut loaded = loaded.conn();
        assert_eq!(number(&mut loaded, "DBSIZE"), 2 * KEYS as i64, "{io}");
        for i in 0..KEYS {
            assert_eq!(loaded.cmd(&format!("GET k{i}")), value(i), "{io}");
            let all = format!("[{i} {}]", value(i));
            assert_eq!(loaded.cmd(&format!("HMGET h{i} n t")), all, "{io}");
        }
        assert_eq!(other.cmd("FLUSHALL"), "OK");
        assert_eq!(number(&mut other, "DEBUG TIER RECORDS"), 0, "{io}");
    }
}

/// While one capture finds out where its records are, another waits, and writes go
/// on. Each has the dataset as it began.
#[test]
fn captures_take_turns() {
    if std::env::var_os("KIVIDB_TEST_TIER").is_some_and(|tier| tier == "disk") {
        // The store on disk has no captures yet: it holds each record instead.
        return;
    }
    for io in io_models() {
        let held_at = [("KIVIDB_TEST_FAILPOINTS", "snapshot-writing")];
        let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
        let server = Server::start_with(dir, io, &[], &held_at);
        let mut conn = server.conn();
        fill(&mut conn);
        let copy = Server::start(io, &[]);
        let mut replica = copy.conn();
        assert!(conn.cmd("BGSAVE").starts_with("Background"), "{io}");
        let held = |n: u32| {
            let name = format!("failpoint.snapshot-writing.{n}");
            server.dir.path().join(name)
        };
        wait_until("the capture", || held(1).exists());
        replica.cmd(&format!("REPLICAOF 127.0.0.1 {}", server.port));
        std::thread::sleep(Duration::from_millis(500));
        // It has not held writes back to wait: it has not begun.
        assert_eq!(conn.cmd("SET since v"), "OK", "{io}");
        assert_eq!(info(&mut conn, "sync_full:"), 0, "{io}");
        std::fs::remove_file(held(1)).unwrap();
        wait_until("the full sync", || held(2).exists());
        assert_eq!(conn.cmd("SET later v"), "OK", "{io}");
        wait_until("the save", || {
            info(&mut conn, "rdb_bgsave_in_progress:") == 0
        });
        std::fs::remove_file(held(2)).unwrap();
        in_step(&mut replica);
        wait_until("the writes since", || replica.cmd("EXISTS later") == "1");
        let saved = std::sync::Arc::new(tempfile::tempdir().unwrap());
        let from = server.dir.path().join("dump.kdb");
        std::fs::copy(from, saved.path().join("dump.kdb")).unwrap();
        let loaded = Server::start_in(saved, io, &[]);
        let (loaded, synced) = (dataset(&mut loaded.conn()), dataset(&mut replica));
        let mut all = dataset(&mut conn);
        assert_eq!(synced, all, "{io}");
        all.retain(|key| !key.starts_with("0 since ") && !key.starts_with("0 later "));
        assert_eq!(loaded, all, "{io}");
    }
}

/// More keys than are kept in memory with their places: those go by a file.
#[test]
fn many_keys_on_disk_are_saved() {
    const KEYS: usize = 12_000;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        let key = |i: usize| format!("{i}:{}", "k".repeat(200));
        for from in (0..KEYS).step_by(500) {
            let keys = from..from + 500;
            let pairs: Vec<String> = keys.clone().map(|i| format!("{} {i}", key(i))).collect();
            assert_eq!(conn.cmd(&format!("MSET {}", pairs.join(" "))), "OK");
            let names: Vec<String> = keys.map(key).collect();
            conn.cmd(&format!("DEBUG TIER DEMOTE {}", names.join(" ")));
        }
        conn.cmd(&format!("PEXPIREAT {} 9999999999999", key(KEYS - 1)));
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), KEYS as i64, "{io}");
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
        let from = server.dir.path().join("dump.kdb");
        std::fs::copy(from, dir.path().join("dump.kdb")).unwrap();
        let loaded = Server::start_in(dir, io, &[]);
        let mut loaded = loaded.conn();
        assert_eq!(number(&mut loaded, "DBSIZE"), KEYS as i64, "{io}");
        for from in (0..KEYS).step_by(500) {
            let names: Vec<String> = (from..from + 500).map(key).collect();
            let values: Vec<String> = (from..from + 500).map(|i| i.to_string()).collect();
            let got = loaded.cmd(&format!("MGET {}", names.join(" ")));
            assert_eq!(got, format!("[{}]", values.join(" ")), "{io}");
        }
        let at = loaded.cmd(&format!("PEXPIRETIME {}", key(KEYS - 1)));
        assert_eq!(at, "9999999999999", "{io}");
    }
}

/// A value that cannot be read fails the snapshot, and the one before it stays.
#[test]
fn a_snapshot_that_cannot_read_a_value_fails() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        fill(&mut conn);
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        let dump = server.dir.path().join("dump.kdb");
        let before = std::fs::read(&dump).unwrap();
        conn.cmd("SET one more");
        assert_eq!(conn.cmd("DEBUG TIER FAIL 1"), "OK");
        let failed = conn.cmd("SAVE");
        assert!(failed.starts_with('-'), "{io}: {failed}");
        assert!(std::fs::read(&dump).unwrap() == before, "{io}");
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        assert!(std::fs::read(&dump).unwrap() != before, "{io}");
    }
}

/// A read that the disk has no time for is asked for again: the snapshot, and the
/// copy a replica gets, are whole.
#[test]
fn a_busy_disk_makes_a_snapshot_slow() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        fill(&mut conn);
        assert_eq!(conn.cmd("DEBUG TIER REFUSE 25"), "OK");
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        assert_eq!(conn.cmd("DEBUG TIER REFUSE 25"), "OK");
        let replica = Server::start(io, &[]);
        let mut copy = replica.conn();
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        in_step(&mut copy);
        // None is left to refuse.
        assert_eq!(server.conn().cmd("GET large").len(), 3 << 20, "{io}");
        assert_eq!(dataset(&mut copy), dataset(&mut conn), "{io}");
    }
}

/// A replica that comes back while its copy is being made gets another one, and the
/// first is given up: not both in memory, for as long as the disk is busy.
#[test]
fn a_copy_for_a_replica_that_left_is_given_up() {
    for io in io_models() {
        let server = Server::start(io, &["--logfile", "log"]);
        let mut conn = server.conn();
        fill(&mut conn);
        let given_up = || {
            let log = std::fs::read_to_string(server.dir.path().join("log")).unwrap_or_default();
            log.matches("its full sync is given up").count()
        };
        assert_eq!(conn.cmd("DEBUG TIER REFUSE 1000000000"), "OK");
        let replica = Server::start(io, &[]);
        let mut copy = replica.conn();
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        wait_until("the first full sync", || info(&mut conn, "sync_full:") == 1);
        assert_eq!(copy.cmd("REPLICAOF NO ONE"), "OK");
        assert_eq!(copy.cmd(&line), "OK");
        wait_until("the first to be given up", || given_up() == 1);
        assert_eq!(info(&mut conn, "sync_full:"), 2, "{io}");
        assert_eq!(conn.cmd("DEBUG TIER REFUSE 0"), "OK");
        in_step(&mut copy);
        assert_eq!(given_up(), 1, "{io}");
        assert_eq!(dataset(&mut copy), dataset(&mut conn), "{io}");
    }
}

/// So is one whose record the disk has not read yet: it does not wait for it.
#[test]
fn a_copy_that_waits_for_the_disk_is_given_up() {
    for io in io_models() {
        let server = Server::start(io, &["--logfile", "log"]);
        let mut conn = server.conn();
        fill(&mut conn);
        assert_eq!(conn.cmd("DEBUG TIER SLOW 20000"), "OK");
        let replica = Server::start(io, &[]);
        let mut copy = replica.conn();
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        wait_until("the full sync", || info(&mut conn, "sync_full:") == 1);
        // Its reads are begun.
        wait_until("the reads", || number(&mut conn, "DEBUG TIER READS") > 0);
        let left = Instant::now();
        assert_eq!(copy.cmd("REPLICAOF NO ONE"), "OK");
        wait_until("it to be given up", || {
            std::fs::read_to_string(server.dir.path().join("log"))
                .is_ok_and(|log| log.contains("its full sync is given up"))
        });
        let took = left.elapsed();
        assert!(took < Duration::from_secs(10), "{io}: {took:?}");
    }
}

/// A replica whose copy takes longer to make than its `repl-timeout` hears of its
/// master meanwhile, and waits for it.
#[test]
fn a_replica_waits_for_a_copy_that_takes_long() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        fill(&mut conn);
        assert_eq!(conn.cmd("DEBUG TIER SLOW 7000"), "OK");
        let replica = Server::start(io, &["--repl-timeout", "3"]);
        let mut copy = replica.conn();
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        in_step(&mut copy);
        assert_eq!(info(&mut conn, "sync_full:"), 1, "{io}: it asked again");
        assert_eq!(conn.cmd("DEBUG TIER SLOW 0"), "OK");
        assert_eq!(dataset(&mut copy), dataset(&mut conn), "{io}");
    }
}

/// Only one that says so is sent empty lines: an earlier release takes the first
/// for the reply it waits for.
#[test]
fn empty_lines_are_for_those_that_take_them() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        fill(&mut conn);
        assert_eq!(conn.cmd("DEBUG TIER SLOW 4000"), "OK");
        for (capa, first) in [("kdb-blocks", b'+'), ("empty-lines", b'\n')] {
            let mut link = server.conn();
            assert_eq!(link.cmd(&format!("REPLCONF capa {capa}")), "OK");
            link.send("PSYNC ? -1");
            let mut byte = [0];
            link.0.read_exact(&mut byte).unwrap();
            assert_eq!(byte[0], first, "{io}, {capa}");
        }
    }
}
