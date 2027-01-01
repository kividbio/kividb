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

    /// How long a reply may take from now on.
    fn answers_within(&mut self, time: Duration) {
        self.0.get_mut().set_read_timeout(Some(time)).unwrap();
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
    for io in io_models() {
        let held_at = [("KIVIDB_TEST_FAILPOINTS", "snapshot-writing,capture-waits")];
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
        let waits = server.dir.path().join("failpoint.capture-waits.1");
        wait_until("the full sync to wait", || waits.exists());
        // Past this it waits for the turn.
        std::fs::remove_file(waits).unwrap();
        // It has not held writes back to wait: it has not begun.
        conn.answers_within(Duration::from_secs(5));
        assert_eq!(conn.cmd("SET since v"), "OK", "{io}");
        conn.answers_within(Duration::from_secs(30));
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

// ── A tier that outlasts the process ─────────────────────────────────────────
// The store, which is the one that `KIVIDB_TEST_TIER` says, keeps what it publishes
// in the directory `tier`: the dump of a checkpoint names the records, and a start
// finds them.

const KEPT: (&str, &str) = ("KIVIDB_TEST_TIER_AT", "tier");

type Dir = std::sync::Arc<tempfile::TempDir>;

fn new_dir() -> Dir {
    std::sync::Arc::new(tempfile::tempdir().unwrap())
}

fn kept(dir: &Dir, io: &str, extra: &[&str]) -> Server {
    Server::start_with(dir.clone(), io, extra, &[KEPT])
}

fn kill(mut server: Server) {
    server.child.kill().unwrap();
    server.child.wait().unwrap();
}

fn on_files() -> bool {
    std::env::var("KIVIDB_TEST_TIER").is_ok_and(|tier| tier == "disk")
}

/// The numbers of the snapshots the tier has. Those of the stand-in are 1 and up.
fn snapshots(dir: &Dir) -> Vec<u64> {
    let prefix = if on_files() { "snap-" } else { "snapshot-" };
    let files = std::fs::read_dir(dir.path().join("tier")).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut numbers: Vec<u64> = names
        .filter_map(|name| name.strip_prefix(prefix)?.parse().ok())
        .collect();
    numbers.sort_unstable();
    numbers
}

/// Has the tier publish nothing, or again.
#[cfg(unix)]
fn block_tier(dir: &Dir, blocked: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if blocked { 0o500 } else { 0o700 };
    let mode = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(dir.path().join("tier"), mode).unwrap();
}

fn dump_of(dir: &Dir) -> Vec<u8> {
    std::fs::read(dir.path().join("dump.kdb")).unwrap()
}

/// What there is, with all of it on disk again after it was read.
fn dataset_on_disk(conn: &mut Conn) -> Vec<String> {
    let all = dataset(conn);
    for db in [1, 0] {
        conn.cmd(&format!("SELECT {db}"));
        let keys = conn.cmd("KEYS *");
        let keys = keys[1..keys.len() - 1].trim();
        if !keys.is_empty() {
            conn.cmd(&format!("DEBUG TIER DEMOTE {keys}"));
        }
    }
    all
}

fn checkpoint(dir: &Dir, conn: &mut Conn, aof: &str) {
    if aof == "yes" {
        let number = || std::fs::read(dir.path().join("dump.kdb.gen")).ok();
        let before = number();
        conn.cmd("BGREWRITEAOF");
        wait_until("the rewrite", || {
            number() != before && info(conn, "aof_rewrite_in_progress:") == 0
        });
    } else {
        assert_eq!(conn.cmd("SAVE"), "OK");
    }
}

/// A start puts the keys back without their values: none is read but the series, for
/// their labels. Again after a second save, with the databases swapped between.
#[test]
fn a_start_takes_what_is_on_disk_by_where_it_is() {
    for io in io_models() {
        for (aof, compressed) in [("no", "no"), ("no", "yes"), ("yes", "no")] {
            let case = format!("{io}, AOF {aof}, compressed {compressed}");
            let extra = ["--appendonly", aof, "--rdbcompression", compressed];
            let dir = new_dir();
            let server = kept(&dir, io, &extra);
            let mut conn = server.conn();
            fill(&mut conn);
            conn.cmd("SET in-memory v");
            assert_eq!(conn.cmd("SWAPDB 0 1"), "OK");
            let mut all = dataset_on_disk(&mut conn);
            conn.cmd("SELECT 1");
            conn.cmd("SET in-memory v");
            // Its record is one written for another key.
            assert_eq!(conn.cmd("RENAME timed timer"), "OK");
            let renamed = all.iter_mut().find(|key| key.starts_with("1 timed "));
            let renamed = renamed.unwrap();
            *renamed = renamed.replace(" timed ", " timer ");
            let records = number(&mut conn, "DEBUG TIER RECORDS");
            assert_eq!(records, all.len() as i64 - 1, "{case}");
            let read = number(&mut conn, "DEBUG TIER READS");
            checkpoint(&dir, &mut conn, aof);
            assert_eq!(number(&mut conn, "DEBUG TIER READS"), read, "{case}");
            assert!(dump_of(&dir).starts_with(b"KIVIDBT1"), "{case}");
            let dump = dump_of(&dir);
            assert!(!dump.windows(50).any(|some| some == [b'v'; 50]), "{case}");
            kill(server);

            // Nor for a fingerprint, as with more values than are read for one.
            let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", "digest-too-many")];
            let server = Server::start_with(dir.clone(), io, &extra, &env);
            let mut conn = server.conn();
            assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), records, "{case}");
            assert_eq!(number(&mut conn, "DEBUG TIER READS"), 1, "{case}");
            conn.cmd("SELECT 1");
            assert_eq!(conn.cmd("TS.QUERYINDEX k=v"), "[series]", "{case}");
            // New records take no id, nor place, of those.
            for i in 0..50 {
                conn.cmd(&format!("SET new{i} {}", value(i)));
                assert_eq!(number(&mut conn, &format!("DEBUG TIER DEMOTE new{i}")), 1);
            }
            for i in 0..50 {
                assert_eq!(conn.cmd(&format!("GET new{i}")), value(i), "{case}");
                conn.cmd(&format!("DEL new{i}"));
            }
            assert_eq!(dataset_on_disk(&mut conn), all, "{case}");
            // A full sync has the values.
            let copy = Server::start(io, &[]);
            let mut replica = copy.conn();
            replica.cmd(&format!("REPLICAOF 127.0.0.1 {}", server.port));
            in_step(&mut replica);
            assert_eq!(dataset(&mut replica), all, "{case}");
            drop(copy);
            conn.cmd("SWAPDB 0 1");
            checkpoint(&dir, &mut conn, aof);
            conn.cmd("SWAPDB 0 1");
            conn.cmd("SELECT 1");
            conn.cmd("RPUSH list since");
            conn.cmd("RENAME hash moved");
            let all = match aof {
                "yes" => dataset(&mut conn),
                _ => all,
            };
            kill(server);

            let server = kept(&dir, io, &extra);
            let mut conn = server.conn();
            if aof == "no" {
                // As it was when saved.
                conn.cmd("SWAPDB 0 1");
            }
            assert_eq!(dataset(&mut conn), all, "{case}");
            assert_eq!(snapshots(&dir).len(), 1, "{case}");
        }
    }
}

/// Killed at any step of a checkpoint, the next start has the dataset: all of it with a
/// log, and without one what the last dump in its place has.
#[test]
fn a_checkpoint_killed_at_any_step_leaves_one_to_start_from() {
    let steps = [
        ("snapshot-resolved", false, 1),
        ("snapshot-published", false, 2),
        ("dump-installing", false, 2),
        ("dump-installed", true, 2),
    ];
    for io in io_models() {
        for aof in ["no", "yes"] {
            for (step, installed, left) in steps {
                let case = format!("{io}, AOF {aof}, {step}");
                let extra = ["--appendonly", aof];
                let dir = new_dir();
                let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", step)];
                let server = Server::start_with(dir.clone(), io, &extra, &env);
                let mut conn = server.conn();
                fill(&mut conn);
                let first = dataset_on_disk(&mut conn);
                let at = |n: u32| dir.path().join(format!("failpoint.{step}.{n}"));
                let ask = if aof == "yes" {
                    "BGREWRITEAOF"
                } else {
                    "BGSAVE"
                };
                conn.cmd(ask);
                wait_until(&case, || at(1).exists());
                std::fs::remove_file(at(1)).unwrap();
                wait_until(&case, || {
                    info(&mut conn, "aof_rewrite_in_progress:") == 0
                        && info(&mut conn, "rdb_bgsave_in_progress:") == 0
                });
                assert_eq!(snapshots(&dir).len(), 1, "{case}");
                // Written over, gone, changed, new: and their ids other keys'.
                conn.cmd(&format!("SET timed {}", value(9)));
                conn.cmd("DEL set zset");
                conn.cmd("HSET hash f 2");
                conn.cmd(&format!("SET later {}", value(8)));
                let second = dataset_on_disk(&mut conn);
                conn.cmd(ask);
                wait_until(&case, || at(2).exists());
                kill(server);
                std::fs::remove_file(at(2)).unwrap();
                assert_eq!(snapshots(&dir).len(), left, "{case}");

                let server = kept(&dir, io, &extra);
                let mut conn = server.conn();
                let now = dataset_on_disk(&mut conn);
                let wanted = if aof == "yes" || installed {
                    second
                } else {
                    first
                };
                assert_eq!(now, wanted, "{case}");
                if aof == "yes" && left > 1 {
                    // It takes the checkpoint that settles it by itself.
                    wait_until(&case, || snapshots(&dir).len() == 1);
                } else {
                    assert_eq!(snapshots(&dir).len(), left, "{case}");
                    checkpoint(&dir, &mut conn, aof);
                    assert_eq!(snapshots(&dir).len(), 1, "{case}");
                }
                kill(server);
                let server = kept(&dir, io, &extra);
                assert_eq!(dataset(&mut server.conn()), now, "{case}");
            }
        }
    }
}

/// The dump names the records the keys had at the cut, whatever they have since.
#[test]
fn a_dump_names_the_records_of_its_cut() {
    for io in io_models() {
        for aof in ["no", "yes"] {
            let case = format!("{io}, AOF {aof}");
            let extra = ["--appendonly", aof];
            let dir = new_dir();
            let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", "snapshot-writing")];
            let server = Server::start_with(dir.clone(), io, &extra, &env);
            let mut conn = server.conn();
            fill(&mut conn);
            let at_cut = dataset_on_disk(&mut conn);
            conn.cmd(if aof == "yes" {
                "BGREWRITEAOF"
            } else {
                "BGSAVE"
            });
            let held = dir.path().join("failpoint.snapshot-writing.1");
            wait_until(&case, || held.exists());
            conn.cmd(&format!("SET timed {}", value(5)));
            conn.cmd("DEL list set zset hash");
            conn.cmd("SWAPDB 0 1");
            conn.cmd(&format!("SET list {}", value(6)));
            let since = dataset_on_disk(&mut conn);
            std::fs::remove_file(held).unwrap();
            wait_until(&case, || {
                info(&mut conn, "aof_rewrite_in_progress:") == 0
                    && info(&mut conn, "rdb_bgsave_in_progress:") == 0
            });
            kill(server);
            let server = kept(&dir, io, &extra);
            let wanted = if aof == "yes" { since } else { at_cut };
            assert_eq!(dataset(&mut server.conn()), wanted, "{case}");
        }
    }
}

/// A checkpoint that fails removes nothing, whether the tier or the dump could not be
/// written; the next that does not takes its place. Without a value on disk, the dump
/// is as any other.
#[cfg(unix)]
#[test]
fn a_checkpoint_that_fails_leaves_the_one_before() {
    for io in io_models() {
        let dir = new_dir();
        let server = kept(&dir, io, &[]);
        let mut conn = server.conn();
        fill(&mut conn);
        let all = dataset_on_disk(&mut conn);
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        let dump = dump_of(&dir);
        conn.cmd("DEL timed");
        let first = snapshots(&dir);
        assert_eq!(first.len(), 1, "{io}");
        block_tier(&dir, true);
        assert!(conn.cmd("SAVE").starts_with('-'), "{io}");
        block_tier(&dir, false);
        assert_eq!(snapshots(&dir), first, "{io}");
        // The save that failed wrote no dump: this is the second's name.
        let tmp = format!("dump.kdb.{}.2.tmp", server.child.id());
        let tmp = dir.path().join(tmp);
        std::fs::create_dir(&tmp).unwrap();
        assert!(conn.cmd("SAVE").starts_with('-'), "{io}");
        std::fs::remove_dir(&tmp).unwrap();
        let both = snapshots(&dir);
        assert!(both.len() == 2 && both[0] == first[0], "{io}");
        assert!(dump_of(&dir) == dump, "{io}");
        kill(server);

        let server = kept(&dir, io, &[]);
        let mut conn = server.conn();
        assert_eq!(dataset(&mut conn), all, "{io}");
        conn.cmd("FLUSHALL");
        conn.cmd("SET a b");
        // It says that those the tier has are older; the next has no need to.
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        assert!(dump_of(&dir).starts_with(b"KIVIDBT1"), "{io}");
        let last = snapshots(&dir);
        assert!(last.len() == 1 && last[0] > both[1], "{io}");
        assert_eq!(conn.cmd("SAVE"), "OK", "{io}");
        assert_eq!(snapshots(&dir).len(), 1, "{io}");
        assert!(dump_of(&dir).starts_with(b"KIVIDB01"), "{io}");
        kill(server);
        let plain = Server::start_in(dir, io, &[]);
        assert_eq!(plain.conn().cmd("GET a"), "b", "{io}");
    }
}

/// What a server that does not start says.
fn refusal(dir: &Dir, extra: &[&str], env: &[(&str, &str)]) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .args(["--port", &common::free_port().to_string()])
        .args(["--bind", "127.0.0.1"])
        .args(extra)
        .envs(env.iter().copied())
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > until {
            child.kill().unwrap();
            panic!("it started");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned()
}

/// A dump whose places are damaged, or whose records are not all there, is not loaded:
/// nor is one without its tier. Each says what is not there.
#[test]
fn a_start_refuses_places_it_cannot_go_by() {
    let dir = new_dir();
    let server = kept(&dir, io_models()[0], &[]);
    let mut conn = server.conn();
    fill(&mut conn);
    // More than one part of them.
    let long = "k".repeat(1000);
    for from in (0..1500).step_by(100) {
        let keys: Vec<String> = (from..from + 100).map(|i| format!("{i}{long}")).collect();
        let pairs: Vec<String> = keys.iter().map(|key| format!("{key} v")).collect();
        conn.cmd(&format!("MSET {}", pairs.join(" ")));
        conn.cmd(&format!("DEBUG TIER DEMOTE {}", keys.join(" ")));
    }
    let all = dataset_on_disk(&mut conn);
    assert_eq!(conn.cmd("SAVE"), "OK");
    kill(server);
    let dump = dump_of(&dir);
    let path = dir.path().join("dump.kdb");

    // Where each part begins, its header included, and the image after the last.
    let mut parts = vec![8];
    loop {
        let at = *parts.last().unwrap();
        let len = u32::from_le_bytes(dump[at..at + 4].try_into().unwrap()) as usize;
        parts.push(at + 12 + len);
        if len == 0 {
            break;
        }
    }
    assert!(parts.len() >= 4, "{parts:?}");
    let image = *parts.last().unwrap();
    assert!(dump[image..].starts_with(b"KIVIDB01"));
    let (one, two, three) = (parts[0], parts[1], parts[2]);
    for (what, at) in [
        ("the tier's id", one + 12),
        ("a count", one + 12 + 30),
        ("a hash", one + 4),
        ("the first part", two - 1),
        ("the second part", two + 500),
        ("the end", image - 1),
    ] {
        let mut bad = dump.clone();
        bad[at] ^= 1;
        std::fs::write(&path, bad).unwrap();
        let said = refusal(&dir, &[], &[KEPT]);
        assert!(said.contains("are damaged"), "{what}: {said}");
    }
    for cut in [9, two - 1, two, two + 5, image - 1] {
        std::fs::write(&path, &dump[..cut]).unwrap();
        let said = refusal(&dir, &[], &[KEPT]);
        assert!(said.contains("cut short"), "{cut}: {said}");
    }
    std::fs::write(&path, &dump[..image]).unwrap();
    assert!(refusal(&dir, &[], &[KEPT]).contains("dump.kdb cannot be loaded"));
    // One part left out.
    std::fs::write(&path, [&dump[..two], &dump[three..]].concat()).unwrap();
    assert!(refusal(&dir, &[], &[KEPT]).contains("are damaged"));
    std::fs::write(&path, &dump).unwrap();

    assert!(refusal(&dir, &[], &[]).contains("this server has none"));
    let few = ["--databases", "1"];
    assert!(refusal(&dir, &few, &[KEPT]).contains("values on disk in database 1"));
    let preload = ["--preload-file", "rdb:dump.kdb"];
    assert!(refusal(&dir, &preload, &[]).contains("storage tier of the server that wrote it"));
    // The snapshot: damaged, not there, and another tier's.
    let number = snapshots(&dir)[0];
    let snapshot = match on_files() {
        true => format!("tier/snap-{number}/manifest"),
        false => format!("tier/snapshot-{number}"),
    };
    let snapshot = dir.path().join(snapshot);
    let not_opened = format!("does not open from snapshot {number}");
    let records = std::fs::read(&snapshot).unwrap();
    std::fs::write(&snapshot, &records[..records.len() - 1]).unwrap();
    assert!(refusal(&dir, &[], &[KEPT]).contains(&not_opened));
    std::fs::remove_file(&snapshot).unwrap();
    assert!(refusal(&dir, &[], &[KEPT]).contains(&not_opened));
    std::fs::write(&snapshot, &records).unwrap();
    let other = [("KIVIDB_TEST_TIER_AT", "another")];
    assert!(refusal(&dir, &[], &other).contains(&not_opened));

    // None of that changed anything.
    let server = kept(&dir, io_models()[0], &[]);
    assert_eq!(dataset(&mut server.conn()), all);
}

/// A server whose log is in `server.log`.
fn logged(dir: &Dir, io: &str, extra: &[&str], env: &[(&str, &str)]) -> Server {
    let log = std::fs::File::create(dir.path().join("server.log")).unwrap();
    let (child, port) = common::start_verified(|port| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
            .args(["--enable-debug-command", "yes", "--threads", "3"])
            .args(["--io-model", io])
            .args(extra)
            .envs(env.iter().copied())
            .current_dir(dir.path())
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log.try_clone().unwrap()))
            .spawn()
            .unwrap()
    });
    Server {
        child,
        port,
        dir: dir.clone(),
    }
}

fn log_says(dir: &Dir, what: &str) -> bool {
    let log = std::fs::read_to_string(dir.path().join("server.log")).unwrap();
    log.contains(what)
}

/// The fingerprint a replica is continued by has the values on disk: with the same of
/// them it is continued, in memory there or not, and with another it is sent all. So it
/// is when one cannot be read, or they are too many to be.
#[test]
fn a_replica_is_continued_only_with_the_same_values_on_disk() {
    for io in io_models() {
        for (case, keys, env, full) in [
            ("the same", 0, ("NONE", ""), 0),
            ("another", 0, ("NONE", ""), 1),
            ("unread", 0, ("KIVIDB_TEST_TIER_FAIL", "4"), 1),
            ("read in the end", 0, ("KIVIDB_TEST_TIER_FAIL", "3"), 0),
            (
                "too many",
                1,
                ("KIVIDB_TEST_FAILPOINTS", "digest-too-many"),
                1,
            ),
        ] {
            let case = format!("{io}, {case}");
            let (m, r) = (new_dir(), new_dir());
            let extra = ["--appendonly", "yes"];
            let master = kept(&m, io, &extra);
            let mut conn = master.conn();
            if case.ends_with("unread") || case.ends_with("read in the end") || keys > 0 {
                // No series: those are read first.
                conn.cmd("DEBUG TIER KEEP -1");
                conn.cmd(&format!("SET timed {}", value(1)));
            } else {
                fill(&mut conn);
            }
            let replica = kept(&r, io, &extra);
            let mut copy = replica.conn();
            copy.cmd(&format!("REPLICAOF 127.0.0.1 {}", master.port));
            in_step(&mut copy);
            let all = dataset_on_disk(&mut conn);
            assert_eq!(dataset(&mut copy), all, "{case}");
            checkpoint(&r, &mut copy, "yes");
            kill(replica);
            if case.ends_with("another") {
                conn.cmd(&format!("SET timed {}", value(2)));
            }
            let all = dataset_on_disk(&mut conn);
            checkpoint(&m, &mut conn, "yes");
            kill(master);

            let master = logged(&m, io, &extra, &[KEPT, env]);
            let to = master.port.to_string();
            let more = ["--appendonly", "yes", "--replicaof", "127.0.0.1", &to];
            let replica = kept(&r, io, &more);
            let mut copy = replica.conn();
            in_step(&mut copy);
            let mut conn = master.conn();
            assert_eq!(info(&mut conn, "sync_full:"), full, "{case}");
            assert_eq!(dataset(&mut copy), all, "{case}");
            let none = case.ends_with("unread") || keys > 0;
            assert_eq!(log_says(&m, "has no fingerprint"), none, "{case}");
        }
    }
}

/// A start whose log holds a write to a value on disk.
fn with_a_write_in_the_log(io: &str, writes: &[&str]) -> (Dir, Vec<String>) {
    let dir = new_dir();
    let extra = ["--appendonly", "yes", "--appendfsync", "always"];
    let server = kept(&dir, io, &extra);
    let mut conn = server.conn();
    conn.cmd("DEBUG TIER KEEP -1");
    conn.cmd(&format!("SET a {}", value(1)));
    conn.cmd(&format!("SET b {}", value(2)));
    assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE a b"), 2);
    checkpoint(&dir, &mut conn, "yes");
    for write in writes {
        let reply = conn.cmd(write);
        assert!(!reply.starts_with('-'), "{write}: {reply}");
    }
    let all = dataset(&mut conn);
    kill(server);
    (dir, all)
}

/// A write in the log whose value cannot be read stops the start: without it, the
/// dataset would be another. What is on disk is left as it is. A busy disk is asked
/// again.
#[test]
fn a_log_is_replayed_whole_or_not_at_all() {
    for io in io_models() {
        for writes in [
            &["APPEND a more"][..],
            &["MULTI", "SET c v", "APPEND a more", "APPEND b more", "EXEC"],
            &["RENAME a c", "COPY c a"],
        ] {
            let case = format!("{io}, {writes:?}");
            let (dir, all) = with_a_write_in_the_log(io, writes);
            let files = ["dump.kdb", "appendonly.aof"].map(|name| dir.path().join(name));
            let there = snapshots(&dir);
            let before = files.clone().map(|file| std::fs::read(file).unwrap());
            let extra = ["--appendonly", "yes"];
            let said = refusal(&dir, &extra, &[KEPT, ("KIVIDB_TEST_TIER_FAIL", "1")]);
            assert!(said.contains("could not be applied"), "{case}: {said}");
            assert!(said.contains("FATAL"), "{case}: {said}");
            assert!(
                files.map(|file| std::fs::read(file).unwrap()) == before,
                "{case}"
            );
            assert_eq!(snapshots(&dir), there, "{case}");
            let busy = [KEPT, ("KIVIDB_TEST_TIER_REFUSE", "3")];
            let server = logged(&dir, io, &extra, &busy);
            assert_eq!(dataset(&mut server.conn()), all, "{case}");
        }
    }
}

/// So a script in the log, whatever it makes of the error itself.
#[cfg(feature = "lua")]
#[test]
fn a_script_in_the_log_is_replayed_whole_or_not_at_all() {
    for call in ["call", "pcall"] {
        let io = io_models()[0];
        let (dir, _) = with_a_write_in_the_log(io, &[]);
        let script = format!("redis.{call}('APPEND', 'a', 'more') return 1");
        let record = format!(
            "*3\r\n$4\r\nEVAL\r\n${}\r\n{script}\r\n$1\r\n0\r\n",
            script.len()
        );
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .open(dir.path().join("appendonly.aof"))
            .unwrap();
        log.write_all(record.as_bytes()).unwrap();
        drop(log);
        let extra = ["--appendonly", "yes"];
        let said = refusal(&dir, &extra, &[KEPT, ("KIVIDB_TEST_TIER_FAIL", "1")]);
        assert!(said.contains("could not be applied"), "{call}: {said}");
        let busy = [KEPT, ("KIVIDB_TEST_TIER_REFUSE", "3")];
        let server = logged(&dir, io, &extra, &busy);
        let wanted = format!("{}more", value(1));
        assert_eq!(server.conn().cmd("GET a"), wanted, "{call}");
    }
}

/// The labels of a series on disk are read again when they cannot be, and then the
/// start fails: it would be found by none of them.
#[test]
fn a_start_has_the_labels_of_every_series_or_fails() {
    let io = io_models()[0];
    let dir = new_dir();
    let server = kept(&dir, io, &[]);
    let mut conn = server.conn();
    conn.cmd("DEBUG TIER KEEP -1");
    conn.cmd("TS.CREATE one LABELS k v");
    conn.cmd("TS.CREATE two LABELS k v");
    assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE one two"), 2);
    assert_eq!(conn.cmd("SAVE"), "OK");
    kill(server);
    let said = refusal(&dir, &[], &[KEPT, ("KIVIDB_TEST_TIER_FAIL", "1000")]);
    assert!(said.contains("could not be read from disk"), "{said}");
    for (name, n) in [
        ("KIVIDB_TEST_TIER_FAIL", "2"),
        ("KIVIDB_TEST_TIER_REFUSE", "5"),
    ] {
        let server = logged(&dir, io, &[], &[KEPT, (name, n)]);
        let found = server.conn().cmd("TS.QUERYINDEX k=v");
        assert!(
            found == "[one two]" || found == "[two one]",
            "{name} {found}"
        );
    }
}

/// A snapshot that no dump names goes too, by a checkpoint of the start's own, which is
/// taken again if it fails. That of a dump with every value in it has no records, and
/// starts none.
#[test]
fn a_snapshot_that_nothing_names_goes() {
    let io = io_models()[0];
    let dir = new_dir();
    let extra = ["--appendonly", "yes", "--appendfsync", "always"];
    let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", "snapshot-published")];
    let server = Server::start_with(dir.clone(), io, &extra, &env);
    let mut conn = server.conn();
    conn.cmd("DEBUG TIER KEEP -1");
    conn.cmd(&format!("SET a {}", value(1)));
    assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE a"), 1);
    conn.cmd("BGREWRITEAOF");
    let held = dir.path().join("failpoint.snapshot-published.1");
    wait_until("the snapshot", || held.exists());
    kill(server);
    std::fs::remove_file(held).unwrap();
    let first = snapshots(&dir);
    assert_eq!(first.len(), 1);

    let fails = dir.path().join("inject.checkpoint-fails");
    std::fs::write(&fails, "").unwrap();
    let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", "checkpoint-fails")];
    let server = logged(&dir, io, &extra, &env);
    wait_until("it to fail", || log_says(&dir, "is taken again"));
    assert_eq!(snapshots(&dir), first);
    std::fs::remove_file(fails).unwrap();
    wait_until("it to go", || {
        let now = snapshots(&dir);
        now.len() == 1 && now != first
    });
    let mut conn = server.conn();
    assert_eq!(conn.cmd("GET a"), value(1));
    conn.cmd("FLUSHALL");
    checkpoint(&dir, &mut conn, "yes");
    let last = snapshots(&dir);
    assert_eq!(last.len(), 1);
    kill(server);
    let _server = logged(&dir, io, &extra, &[KEPT]);
    std::thread::sleep(Duration::from_secs(12));
    assert_eq!(snapshots(&dir), last);
    assert!(!log_says(&dir, "the values of saves that did not end"));
}

/// The databases keep the identities their records carry through starts with fewer
/// databases and with more, and `SWAPDB`s between: each such start's dump is taken by
/// the next, and every value is its key's.
#[test]
fn databases_come_and_go_between_saves() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        let dir = new_dir();
        let start = |databases: &str| {
            let extra = ["--appendonly", aof, "--databases", databases];
            kept(&dir, io, &extra)
        };
        let server = start("2");
        let mut conn = server.conn();
        conn.cmd("DEBUG TIER KEEP -1");
        conn.cmd("SELECT 1");
        conn.cmd(&format!("SET k0 {}", value(0)));
        assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE k0"), 1);
        conn.cmd("SWAPDB 0 1");
        checkpoint(&dir, &mut conn, aof);
        kill(server);
        // The one that is swapped away is empty.
        for (n, databases) in ["1", "1", "2", "4", "1", "3"].into_iter().enumerate() {
            let case = format!("AOF {aof}, start {n}, {databases} databases");
            let server = start(databases);
            let mut conn = server.conn();
            conn.cmd("DEBUG TIER KEEP -1");
            let most: usize = databases.parse().unwrap();
            if most > 2 {
                // Through one that is new.
                assert_eq!(conn.cmd("SWAPDB 0 2"), "OK", "{case}");
                assert_eq!(conn.cmd("SWAPDB 2 1"), "OK", "{case}");
                assert_eq!(conn.cmd("SWAPDB 1 0"), "OK", "{case}");
            }
            let key = n + 1;
            conn.cmd(&format!("SET k{key} {}", value(key)));
            assert_eq!(number(&mut conn, &format!("DEBUG TIER DEMOTE k{key}")), 1);
            checkpoint(&dir, &mut conn, aof);
            assert_eq!(number(&mut conn, "DBSIZE"), key as i64 + 1, "{case}");
            for i in 0..=key {
                assert_eq!(conn.cmd(&format!("GET k{i}")), value(i), "{case}");
            }
            kill(server);
        }
    }
}

/// The files of a tier, and what is in them: names alone for a segment's.
fn files_of(dir: &std::path::Path) -> Vec<(String, u64)> {
    let mut all = Vec::new();
    for file in std::fs::read_dir(dir).unwrap() {
        let file = file.unwrap();
        let name = file.file_name().into_string().unwrap();
        if file.file_type().unwrap().is_dir() {
            let inner = files_of(&file.path()).into_iter();
            all.extend(inner.map(|(inner, len)| (format!("{name}/{inner}"), len)));
        } else {
            all.push((name, file.metadata().unwrap().len()));
        }
    }
    all.sort();
    all
}

/// A start goes ahead only with a dump that goes with the values the tier holds: any
/// other would have the next checkpoint remove them. Nothing is changed when it is
/// refused, and with the dump back it has all of them.
#[test]
fn a_start_knows_whose_values_the_tier_holds() {
    let io = io_models()[0];
    let plain = Server::start(io, &[]);
    plain.conn().cmd("SET b c");
    assert_eq!(plain.conn().cmd("SAVE"), "OK");
    let plain = plain.dir.path().join("dump.kdb");
    for aof in ["no", "yes"] {
        let (dir, tier) = (new_dir(), new_dir());
        let tier = tier.path().join("tier");
        let env = [(KEPT.0, tier.to_str().unwrap())];
        let extra = ["--appendonly", aof, "--appendfsync", "always"];
        let server = Server::start_with(dir.clone(), io, &extra, &env);
        let mut conn = server.conn();
        fill(&mut conn);
        checkpoint(&dir, &mut conn, aof);
        let before = dump_of(&dir);
        conn.cmd("SET later v");
        let all = dataset_on_disk(&mut conn);
        checkpoint(&dir, &mut conn, aof);
        assert!(!dir.path().join("dump.kdb.saving").exists(), "AOF {aof}");
        kill(server);
        let there = files_of(&tier);
        let now = dump_of(&dir);
        // Another tier's.
        let other = new_dir();
        let server = kept(&other, io, &[]);
        fill(&mut server.conn());
        assert_eq!(server.conn().cmd("SAVE"), "OK");
        kill(server);
        let others = dump_of(&other);

        // The data directory is another, as with a volume that is not mounted; has a
        // dump that names no values; one from before; one of another tier.
        let plain_dump = std::fs::read(&plain).unwrap();
        for (what, dump, says) in [
            ("no dump", None, "there is no dump.kdb"),
            ("a plain one", Some(&plain_dump), "names no snapshot"),
            (
                "one from before",
                Some(&before),
                "does not open from snapshot",
            ),
            ("another's", Some(&others), "does not open from snapshot"),
        ] {
            for aof in ["no", "yes"] {
                let case = format!("AOF {aof}, {what}");
                let wrong = new_dir();
                if let Some(dump) = dump {
                    std::fs::write(wrong.path().join("dump.kdb"), dump).unwrap();
                }
                let said = refusal(&wrong, &["--appendonly", aof], &env);
                assert!(said.contains(says), "{case}: {said}");
                assert!(said.contains(env[0].1), "{case}: {said}");
                assert_eq!(files_of(&tier), there, "{case}");
                assert!(!wrong.path().join("dump.kdb.saving").exists(), "{case}");
                // And in the directory itself.
                match dump {
                    Some(dump) => std::fs::write(dir.path().join("dump.kdb"), dump).unwrap(),
                    None => drop(std::fs::remove_file(dir.path().join("dump.kdb"))),
                }
                let said = refusal(&dir, &["--appendonly", aof], &env);
                assert!(said.contains(says), "{case}: {said}");
                assert_eq!(files_of(&tier), there, "{case}");
            }
        }
        std::fs::write(dir.path().join("dump.kdb"), &now).unwrap();
        // A file to be loaded in place of the dataset, beside the dump or not.
        let preload = format!("rdb:{}", plain.display());
        let preload = ["--appendonly", aof, "--preload-file", &preload];
        for dir in [&dir, &new_dir()] {
            let said = refusal(dir, &preload, &env);
            assert!(said.contains("empty directory for its tier"), "{said}");
            assert_eq!(files_of(&tier), there, "AOF {aof}");
        }

        let server = Server::start_with(dir.clone(), io, &extra, &env);
        assert_eq!(dataset(&mut server.conn()), all, "AOF {aof}");
    }
    // One whose snapshot has no value has nothing to keep.
    let dir = new_dir();
    let server = kept(&dir, io, &[]);
    let mut conn = server.conn();
    conn.cmd("SET a b");
    assert_eq!(conn.cmd("SAVE"), "OK");
    kill(server);
    std::fs::remove_file(dir.path().join("dump.kdb")).unwrap();
    assert_eq!(number(&mut kept(&dir, io, &[]).conn(), "DBSIZE"), 0);
}

/// Start a save and kill the server at `step` of it.
fn killed_at(dir: &Dir, server: Server, aof: &str, step: &str, n: u32) {
    let mut conn = server.conn();
    conn.cmd(if aof == "yes" {
        "BGREWRITEAOF"
    } else {
        "BGSAVE"
    });
    let held = dir.path().join(format!("failpoint.{step}.{n}"));
    wait_until(step, || held.exists());
    kill(server);
    std::fs::remove_file(held).unwrap();
}

/// What a save that did not end left in the tier is no one's: the start goes ahead, also
/// after several of them, with no dump or one that names no values. It goes with the next
/// save, which comes by itself with a log.
#[test]
fn saves_that_did_not_end_are_told_from_others() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        for step in ["snapshot-published", "dump-installing"] {
            for first in ["no dump", "a plain one", "one with values"] {
                let case = format!("AOF {aof}, {step}, {first}");
                let dir = new_dir();
                let extra = ["--appendonly", aof, "--appendfsync", "always"];
                if first != "no dump" {
                    let server = kept(&dir, io, &extra);
                    let mut conn = server.conn();
                    conn.cmd("DEBUG TIER KEEP -1");
                    conn.cmd(&format!("SET first {}", value(1)));
                    if first == "one with values" {
                        assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE first"), 1);
                    }
                    checkpoint(&dir, &mut conn, aof);
                    let named = dump_of(&dir).starts_with(b"KIVIDBT1");
                    assert_eq!(named, first == "one with values", "{case}");
                    kill(server);
                }
                let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", step)];
                let mut there = match first {
                    "no dump" => 0,
                    _ => snapshots(&dir).len(),
                };
                for n in 0..3 {
                    let server = Server::start_with(dir.clone(), io, &extra, &env);
                    let mut conn = server.conn();
                    conn.cmd("DEBUG TIER KEEP -1");
                    conn.cmd(&format!("SET k{n} {}", value(n)));
                    assert_eq!(number(&mut conn, &format!("DEBUG TIER DEMOTE k{n}")), 1);
                    killed_at(&dir, server, aof, step, 1);
                    there += 1;
                    assert_eq!(snapshots(&dir).len(), there, "{case} {n}");
                    assert!(dir.path().join("dump.kdb.saving").exists(), "{case}");
                }
                let server = kept(&dir, io, &extra);
                let mut conn = server.conn();
                let mut wanted = if aof == "yes" { 3 } else { 0 };
                wanted += i64::from(first != "no dump");
                assert_eq!(number(&mut conn, "DBSIZE"), wanted, "{case}");
                if aof == "yes" {
                    wait_until(&case, || snapshots(&dir).len() == 1);
                    wait_until(&case, || !dir.path().join("dump.kdb.saving").exists());
                    assert_eq!(conn.cmd("GET k2"), value(2), "{case}");
                } else {
                    checkpoint(&dir, &mut conn, aof);
                }
                assert_eq!(snapshots(&dir).len(), 1, "{case}");
                assert!(!dir.path().join("dump.kdb.saving").exists(), "{case}");
                if first != "no dump" {
                    assert_eq!(conn.cmd("GET first"), value(1), "{case}");
                }
                let values = |conn: &mut Conn| {
                    assert_eq!(number(conn, "DBSIZE"), wanted, "{case}");
                    for n in 0..3 {
                        let there = if aof == "yes" {
                            value(n)
                        } else {
                            "(nil)".into()
                        };
                        assert_eq!(conn.cmd(&format!("GET k{n}")), there, "{case}");
                    }
                    if first != "no dump" {
                        assert_eq!(conn.cmd("GET first"), value(1), "{case}");
                    }
                };
                values(&mut conn);
                kill(server);
                let server = kept(&dir, io, &extra);
                values(&mut server.conn());
            }
        }
    }
}

/// The mark of a save that did not end is for that save alone: not for the snapshot of a
/// dump that is moved away while the server runs.
#[test]
fn a_dump_that_is_moved_away_is_missed() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        // Killed before too, or not: a save that did not end, and one whose dump was in
        // place already, which a start has seen since.
        // And moved away while it saves again, or between two starts.
        for (before, saves) in [
            ("", true),
            ("snapshot-published", true),
            ("dump-installed", true),
            ("dump-installed", false),
        ] {
            let case = format!("AOF {aof}, before: {before}, saves {saves}");
            let dir = new_dir();
            let extra = ["--appendonly", aof, "--appendfsync", "always"];
            let step = "snapshot-published";
            let server = kept(&dir, io, &extra);
            let mut conn = server.conn();
            fill(&mut conn);
            checkpoint(&dir, &mut conn, aof);
            let all = dataset_on_disk(&mut conn);
            kill(server);
            let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", step)];
            if !before.is_empty() {
                let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", before)];
                let server = Server::start_with(dir.clone(), io, &extra, &env);
                killed_at(&dir, server, aof, before, 1);
            }
            let server = Server::start_with(dir.clone(), io, &extra, &env);
            let (dump, moved) = (dir.path().join("dump.kdb"), dir.path().join("moved"));
            if saves {
                std::fs::rename(&dump, &moved).unwrap();
                killed_at(&dir, server, aof, step, 1);
            } else {
                kill(server);
                std::fs::rename(&dump, &moved).unwrap();
            }
            let there = files_of(&dir.path().join("tier"));
            let said = refusal(&dir, &extra, &[KEPT]);
            assert!(said.contains("there is no dump.kdb"), "{case}: {said}");
            assert_eq!(files_of(&dir.path().join("tier")), there, "{case}");
            std::fs::rename(&moved, &dump).unwrap();
            let server = kept(&dir, io, &extra);
            assert_eq!(dataset(&mut server.conn()), all, "{case}");
        }
    }
}

/// Nor for the snapshot of the first dump there was, once a start has loaded it.
#[test]
fn a_mark_does_not_outlive_the_dump_it_was_for() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        let dir = new_dir();
        let extra = ["--appendonly", aof, "--appendfsync", "always"];
        let step = "dump-installed";
        let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", step)];
        let server = Server::start_with(dir.clone(), io, &extra, &env);
        fill(&mut server.conn());
        killed_at(&dir, server, aof, step, 1);
        let mark = dir.path().join("dump.kdb.saving");
        assert!(mark.exists(), "AOF {aof}");
        kill(kept(&dir, io, &extra));
        assert!(!mark.exists(), "AOF {aof}");
        std::fs::remove_file(dir.path().join("dump.kdb")).unwrap();
        let said = refusal(&dir, &extra, &[KEPT]);
        assert!(said.contains("there is no dump.kdb"), "AOF {aof}: {said}");
    }
}

/// Once a dump is in its place its snapshot is not taken for one of a save that did not
/// end, whatever became of the mark: the dump alone may go before the next start.
#[test]
fn a_dump_that_was_in_place_is_missed_whenever_it_goes() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        for stays in [false, true] {
            let case = format!("AOF {aof}, the mark stays: {stays}");
            let dir = new_dir();
            let extra = ["--appendonly", aof, "--appendfsync", "always"];
            let step = if stays {
                "mark-stays"
            } else {
                "dump-installed"
            };
            let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", step)];
            let server = Server::start_with(dir.clone(), io, &extra, &env);
            let mut conn = server.conn();
            fill(&mut conn);
            if stays {
                checkpoint(&dir, &mut conn, aof);
                kill(server);
            } else {
                killed_at(&dir, server, aof, step, 1);
            }
            assert!(dir.path().join("dump.kdb.saving").exists(), "{case}");
            let (dump, moved) = (dir.path().join("dump.kdb"), dir.path().join("moved"));
            std::fs::rename(&dump, &moved).unwrap();
            for _ in 0..2 {
                let said = refusal(&dir, &extra, &[KEPT]);
                assert!(said.contains("there is no dump.kdb"), "{case}: {said}");
            }
            std::fs::rename(&moved, &dump).unwrap();
            let server = Server::start_with(dir.clone(), io, &extra, &env[..1]);
            assert_eq!(dataset(&mut server.conn()).len(), 19, "{case}");
        }
    }
}

/// A save that fails as its dump is to take its place did not end either.
#[test]
fn a_dump_that_could_not_be_put_in_place_was_not() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        for first in [true, false] {
            let case = format!("AOF {aof}, first {first}");
            let dir = new_dir();
            let extra = ["--appendonly", aof, "--appendfsync", "always"];
            let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", "dump-not-installed")];
            let server = Server::start_with(dir.clone(), io, &extra, &env);
            let mut conn = server.conn();
            fill(&mut conn);
            if !first {
                checkpoint(&dir, &mut conn, aof);
            }
            let fails = dir.path().join("inject.dump-not-installed");
            std::fs::write(&fails, "").unwrap();
            let all = dataset_on_disk(&mut conn);
            if aof == "yes" {
                conn.cmd("BGREWRITEAOF");
                wait_until(&case, || {
                    conn.cmd("INFO persistence")
                        .contains("aof_last_bgrewrite_status:err")
                });
            } else {
                assert!(conn.cmd("SAVE").starts_with('-'), "{case}");
            }
            kill(server);
            std::fs::remove_file(fails).unwrap();
            let server = kept(&dir, io, &extra);
            let mut conn = server.conn();
            let wanted = if first && aof == "no" { vec![] } else { all };
            assert_eq!(dataset(&mut conn), wanted, "{case}");
            checkpoint(&dir, &mut conn, aof);
            assert_eq!(snapshots(&dir).len(), 1, "{case}");
        }
    }
}

/// Snapshots that could not be removed are older than the dump, which says so: also one
/// with every value in it.
#[test]
fn a_start_knows_of_snapshots_that_could_not_be_removed() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        let dir = new_dir();
        let extra = ["--appendonly", aof, "--appendfsync", "always"];
        // Of the stand-in: `tier::disk` has a test of its own.
        let steps = "tier-keeps-snapshots,tier-does-not-sync";
        let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", steps)];
        let server = Server::start_with(dir.clone(), io, &extra, &env);
        let mut conn = server.conn();
        fill(&mut conn);
        if aof == "no" {
            // One that is there though it was not said to be, before the first dump.
            let fails = dir.path().join("inject.tier-does-not-sync");
            std::fs::write(&fails, "").unwrap();
            let failed = conn.cmd("SAVE").starts_with('-');
            assert!(failed || on_files(), "AOF {aof}");
            std::fs::remove_file(fails).unwrap();
        } else {
            checkpoint(&dir, &mut conn, aof);
        }
        let keeps = dir.path().join("inject.tier-keeps-snapshots");
        std::fs::write(&keeps, "").unwrap();
        conn.cmd("FLUSHALL");
        conn.cmd("SET a b");
        for _ in 0..3 {
            checkpoint(&dir, &mut conn, aof);
        }
        kill(server);
        std::fs::remove_file(keeps).unwrap();
        let server = kept(&dir, io, &extra);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("GET a"), "b", "AOF {aof}");
        checkpoint(&dir, &mut conn, aof);
        checkpoint(&dir, &mut conn, aof);
        assert_eq!(snapshots(&dir).len(), 1, "AOF {aof}");
        assert!(dump_of(&dir).starts_with(b"KIVIDB01"), "AOF {aof}");
    }
}

/// A dump with every value in it that took the place of one that names some says that
/// those the tier still has are older.
#[test]
fn a_dump_without_values_on_disk_takes_the_place_of_one_with() {
    let io = io_models()[0];
    for aof in ["no", "yes"] {
        for step in ["snapshot-published", "dump-installing", "dump-installed"] {
            let case = format!("AOF {aof}, {step}");
            let dir = new_dir();
            let extra = ["--appendonly", aof, "--appendfsync", "always"];
            let server = kept(&dir, io, &extra);
            let mut conn = server.conn();
            fill(&mut conn);
            checkpoint(&dir, &mut conn, aof);
            kill(server);
            let env = [KEPT, ("KIVIDB_TEST_FAILPOINTS", step)];
            let server = Server::start_with(dir.clone(), io, &extra, &env);
            let mut conn = server.conn();
            conn.cmd("FLUSHALL");
            conn.cmd("SET a b");
            killed_at(&dir, server, aof, step, 1);
            let server = kept(&dir, io, &extra);
            let mut conn = server.conn();
            let now = aof == "yes" || step == "dump-installed";
            let wanted = if now { "b" } else { "(nil)" };
            assert_eq!(conn.cmd("GET a"), wanted, "{case}");
            checkpoint(&dir, &mut conn, aof);
            checkpoint(&dir, &mut conn, aof);
            assert_eq!(snapshots(&dir).len(), 1, "{case}");
            assert_eq!(dump_of(&dir).starts_with(b"KIVIDB01"), now, "{case}");
        }
    }
}

/// A snapshot that cannot be read may hold values.
#[test]
fn a_damaged_snapshot_is_taken_for_one_with_values() {
    let io = io_models()[0];
    let dir = new_dir();
    let server = kept(&dir, io, &[]);
    fill(&mut server.conn());
    assert_eq!(server.conn().cmd("SAVE"), "OK");
    kill(server);
    let tier = dir.path().join("tier");
    for (name, _) in files_of(&tier) {
        if name.contains("snap") && (name.contains("manifest") || !name.contains('/')) {
            std::fs::write(tier.join(name), "no snapshot").unwrap();
        }
    }
    std::fs::remove_file(dir.path().join("dump.kdb")).unwrap();
    let said = refusal(&dir, &[], &[KEPT]);
    assert!(said.contains("there is no dump.kdb"), "{said}");
}

/// A disk that takes no read does not hold up a start, nor a replica that compares.
#[test]
fn a_fingerprint_ends_in_time_with_a_disk_that_takes_no_read() {
    let io = io_models()[0];
    let (m, r) = (new_dir(), new_dir());
    let extra = ["--appendonly", "yes", "--appendfsync", "always"];
    let master = kept(&m, io, &extra);
    let mut conn = master.conn();
    conn.cmd("DEBUG TIER KEEP -1");
    conn.cmd(&format!("SET k {}", value(1)));
    let replica = kept(&r, io, &extra);
    let mut copy = replica.conn();
    copy.cmd("DEBUG TIER KEEP -1");
    copy.cmd(&format!("REPLICAOF 127.0.0.1 {}", master.port));
    in_step(&mut copy);
    assert_eq!(number(&mut copy, "DEBUG TIER DEMOTE k"), 1);
    assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE k"), 1);
    checkpoint(&r, &mut copy, "yes");
    checkpoint(&m, &mut conn, "yes");
    kill(replica);
    kill(master);

    let busy = [KEPT, ("KIVIDB_TEST_TIER_REFUSE", "1000000000")];
    let began = Instant::now();
    let master = logged(&m, io, &extra, &busy);
    assert!(began.elapsed() < Duration::from_secs(10));
    assert!(log_says(&m, "take too long to read"));
    kill(master);
    let master = kept(&m, io, &extra);
    let to = master.port.to_string();
    let more = [&extra[..], &["--replicaof", "127.0.0.1", &to]].concat();
    let began = Instant::now();
    let replica = logged(&r, io, &more, &busy);
    in_step(&mut replica.conn());
    assert!(began.elapsed() < Duration::from_secs(28));
    assert!(log_says(&r, "take too long to read"));
    assert_eq!(info(&mut master.conn(), "sync_full:"), 1);
}

/// A write of the stream whose value is on disk is applied once. A busy disk is asked
/// again, and the link goes on; after a read that fails, the replica is sent all.
#[test]
fn a_replica_applies_writes_to_values_on_disk_once() {
    for io in io_models() {
        for (fault, full, writes) in [
            ("FAIL 1", 1, &["APPEND k more"][..]),
            (
                "FAIL 1",
                1,
                &["MULTI", "INCR c", "APPEND k more", "INCR c", "EXEC"],
            ),
            ("REFUSE 4", 0, &["APPEND k more"]),
            ("REFUSE 4", 0, &["SET x y", "INCR c", "APPEND k more"]),
            (
                "REFUSE 4",
                0,
                &["MULTI", "INCR c", "APPEND k more", "INCR c", "EXEC"],
            ),
            ("REFUSE 2", 0, &["LMOVE l1 l2 LEFT RIGHT"]),
        ] {
            let case = format!("{io}, {fault}, {writes:?}");
            let (m, r) = (new_dir(), new_dir());
            let master = kept(&m, io, &[]);
            let mut conn = master.conn();
            conn.cmd("DEBUG TIER KEEP -1");
            conn.cmd(&format!("SET k {}", value(1)));
            conn.cmd("SET c 0");
            conn.cmd(&format!("RPUSH l1 a {}", value(3)));
            conn.cmd(&format!("RPUSH l2 b {}", value(4)));
            let extra = ["--appendonly", "yes", "--appendfsync", "always"];
            let replica = kept(&r, io, &extra);
            let mut copy = replica.conn();
            copy.cmd("DEBUG TIER KEEP -1");
            copy.cmd(&format!("REPLICAOF 127.0.0.1 {}", master.port));
            in_step(&mut copy);
            assert_eq!(number(&mut copy, "DEBUG TIER DEMOTE k l1 l2"), 3, "{case}");
            assert_eq!(copy.cmd(&format!("DEBUG TIER {fault}")), "OK");
            // At once, so that they are in one turn.
            for write in writes {
                conn.send(write);
            }
            for write in writes {
                let reply = conn.read();
                assert!(!reply.starts_with('-'), "{case} {write}: {reply}");
            }
            conn.cmd("SET end v");
            wait_until(&case, || copy.cmd("EXISTS end") == "1");
            assert_eq!(info(&mut conn, "sync_full:"), 1 + full, "{case}");
            let all = dataset(&mut conn);
            assert_eq!(dataset(&mut copy), all, "{case}");
            if full > 0 {
                // Its log is of the dataset before until a checkpoint has ended.
                checkpoint(&r, &mut copy, "yes");
            } else {
                std::thread::sleep(Duration::from_millis(200));
            }
            kill(replica);
            let replica = kept(&r, io, &extra);
            assert_eq!(dataset(&mut replica.conn()), all, "{case}");
        }
    }
}

/// While the stream waits for a value, a replica's readers do not: also one that takes the
/// command gate alone.
#[test]
fn a_replica_serves_while_its_stream_waits_for_the_disk() {
    for io in io_models() {
        for writes in [
            &["SET x y", "APPEND k more"][..],
            &["MULTI", "SET x y", "APPEND k more", "EXEC"],
        ] {
            let case = format!("{io}, {writes:?}");
            let (m, r) = (new_dir(), new_dir());
            let master = kept(&m, io, &[]);
            let mut conn = master.conn();
            conn.cmd(&format!("SET k {}", value(1)));
            let replica = kept(&r, io, &[]);
            let mut copy = replica.conn();
            copy.cmd("DEBUG TIER KEEP -1");
            copy.cmd(&format!("REPLICAOF 127.0.0.1 {}", master.port));
            in_step(&mut copy);
            assert_eq!(number(&mut copy, "DEBUG TIER DEMOTE k"), 1, "{case}");
            copy.cmd("DEBUG TIER SLOW 4000");
            let reads = number(&mut copy, "DEBUG TIER READS");
            for write in writes {
                conn.cmd(write);
            }
            wait_until("the read", || number(&mut copy, "DEBUG TIER READS") > reads);
            copy.answers_within(Duration::from_secs(2));
            for ask in ["GET x", "MULTI", "EXISTS k", "GET x", "EXEC"] {
                let reply = copy.cmd(ask);
                assert!(!reply.starts_with('-'), "{case} {ask}: {reply}");
            }
            copy.cmd("DEBUG TIER SLOW 0");
            copy.answers_within(Duration::from_secs(30));
            let wanted = format!("{}more", value(1));
            wait_until(&case, || copy.cmd("GET k") == wanted);
            assert_eq!(info(&mut conn, "sync_full:"), 1, "{case}");
        }
    }
}

/// A full sync whose replica leaves while it waits for another capture takes no cut.
#[test]
fn a_replica_that_leaves_before_its_turn_holds_no_writes() {
    for io in io_models() {
        let dir = new_dir();
        let steps = "snapshot-writing,capture-waits";
        let server = logged(&dir, io, &[], &[KEPT, ("KIVIDB_TEST_FAILPOINTS", steps)]);
        let mut conn = server.conn();
        fill(&mut conn);
        let at = |step: &str| dir.path().join(format!("failpoint.{step}.1"));
        assert!(conn.cmd("BGSAVE").starts_with("Background"), "{io}");
        wait_until("the capture", || at("snapshot-writing").exists());
        let copy = Server::start(io, &[]);
        copy.conn()
            .cmd(&format!("REPLICAOF 127.0.0.1 {}", server.port));
        wait_until("the full sync to wait", || at("capture-waits").exists());
        kill(copy);
        // For the server to see its side closed.
        std::thread::sleep(Duration::from_secs(1));
        std::fs::remove_file(at("capture-waits")).unwrap();
        std::fs::remove_file(at("snapshot-writing")).unwrap();
        wait_until("it to be given up", || log_says(&dir, "is given up"));
        assert_eq!(info(&mut conn, "sync_full:"), 0, "{io}");
    }
}
