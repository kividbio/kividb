#![allow(clippy::disallowed_methods)]
// tests/backup.rs
//
// The BACKUP command family (Redis 8.10) and `preload-file`, end to end:
// real `kividb` processes, each in its own working directory, because the
// point of a backup is that a *different* process can be started from it.
//
// Two more things that need a process to themselves live here too: replaying
// an AOF after a restart, and HOTKEYS, whose tracking session is per process.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;
use common::{free_port, restart_verified};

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
    fn is_err(&self) -> bool {
        matches!(self, V::Err(_))
    }
    fn strings(&self) -> Vec<String> {
        self.arr().iter().map(|v| v.s().to_string()).collect()
    }
    fn field(&self, name: &str) -> &V {
        self.arr()
            .chunks(2)
            .find(|pair| matches!(&pair[0], V::Str(n) if n == name))
            .map(|pair| &pair[1])
            .unwrap_or_else(|| panic!("no field {name} in {self:?}"))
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

    /// An `INCR`'s reply, or `None` once the server is gone.
    fn try_cmd(&mut self, args: &[&str]) -> Option<V> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).ok()?;
        let mut line = String::new();
        if self.reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        line.trim_end().strip_prefix(':')?.parse().ok().map(V::Int)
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
}

// ── Server fixture ────────────────────────────────────────────────────────────

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
}

fn kividb(dir: &Path, port: u16, extra: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kividb"));
    cmd.current_dir(dir)
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--io-model",
            "tokio",
            "--threads",
            "4",
            "--configfile",
            "kividb.conf",
        ])
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    cmd
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let port = free_port();
        let child = kividb(&dir, port, extra)
            .stderr(Stdio::null())
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, dir, child };
        // Connecting waits for the listener.
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// Started again on the same directory, with `extra` as its arguments.
    /// On the same port if it is still free, and on another if a test of
    /// another process has taken it in the gap (the data directory is what
    /// matters): `self.port` is the one it is on, and a client has to be given
    /// that one. Verified to be the process started: see tests/common/mod.rs.
    fn restart_with(&mut self, extra: &[&str]) {
        let (child, port, _) = restart_verified(
            |port| {
                kividb(&self.dir, port, extra)
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("could not restart kividb")
            },
            self.port,
        );
        self.child = child;
        self.port = port;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn status(c: &mut Conn) -> (String, String) {
    let reply = c.cmd(&["BACKUP", "STATUS"]);
    (
        reply.field("state").s().to_string(),
        reply.field("error").s().to_string(),
    )
}

/// Wait for a server started from a dataset with search indexes to have
/// built them: until then, in the background, most commands answer
/// `LOADING` (`spawn_snapshot_index_backfill_thread` in src/main.rs).
fn wait_until_loaded(c: &mut Conn) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match c.cmd(&["DBSIZE"]) {
            V::Err(e) if e.starts_with("LOADING") => {
                assert!(Instant::now() < deadline, "still loading: {e}");
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => return,
        }
    }
}

fn wait_for_state(c: &mut Conn, wanted: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (state, error) = status(c);
        if state == wanted {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "backup did not reach {wanted}: {state} ({error})"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Take a sealed backup and copy its files to `to`, as a control plane would.
fn copy_backup(c: &mut Conn, to: &Path) -> PathBuf {
    std::fs::create_dir_all(to).unwrap();
    let files = c.cmd(&["BACKUP", "LIST"]).strings();
    for file in &files {
        let file = Path::new(file);
        std::fs::copy(file, to.join(file.file_name().unwrap())).unwrap();
    }
    to.join("appendonly.aof.manifest")
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// Two keys on different shards, as the server will lay them out.
fn keys_on_two_shards() -> (String, String) {
    let shards = kividb::store::num_shards();
    let first = "pair:0".to_string();
    let other = (1..10_000)
        .map(|i| format!("pair:{i}"))
        .find(|k| {
            kividb::store::shard_index(shards, k) != kividb::store::shard_index(shards, &first)
        })
        .expect("a key on another shard");
    (first, other)
}

fn counter(snapshot: &kividb::snapshot::LoadedSnapshot, key: &str) -> i64 {
    match snapshot.dbs[0].get(key.as_bytes()) {
        Some(kividb::types::KiviDBValue::String(b)) => {
            std::str::from_utf8(b.as_ref()).unwrap().parse().unwrap()
        }
        None => 0,
        Some(_) => panic!("{key} is not a string"),
    }
}

/// An AOF turned on with `CONFIG SET appendonly yes` is rewritten on its
/// own once it has grown, as one turned on at startup is. It grew until the
/// next restart (#146).
#[test]
fn an_aof_turned_on_at_runtime_is_rewritten_on_its_own() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["CONFIG", "SET", "appendonly", "yes"]).ok());
    assert!(
        c.cmd(&["CONFIG", "SET", "auto-aof-rewrite-min-size", "1024"])
            .ok()
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "auto-aof-rewrite-percentage", "10"])
            .ok()
    );
    for i in 0..2000 {
        assert!(c.cmd(&["SET", &format!("key:{i}"), &"x".repeat(50)]).ok());
    }
    let aof = server.dir.join("appendonly.aof");
    let grown = std::fs::metadata(&aof).unwrap().len();
    assert!(grown > 100_000, "the log should have grown: {grown} bytes");
    // The check runs every 10 seconds. While the log is turned over it is
    // renamed to `appendonly.aof.prev` before the new one takes its name:
    // not there for a moment is the rewrite under way.
    let deadline = Instant::now() + Duration::from_secs(30);
    while std::fs::metadata(&aof).map_or(0, |m| m.len()) >= grown {
        assert!(
            Instant::now() < deadline,
            "appendonly.aof was never rewritten"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 2000);
}

/// A snapshot is the dataset at one moment, with the AOF off as with it on:
/// a transaction that changes two keys on two shards is in it whole or not
/// at all. With the AOF off it was copied a shard at a time, and a SAVE
/// could keep half of one (#148).
#[test]
fn a_snapshot_never_holds_half_a_transaction() {
    for aof in [false, true] {
        let server = Server::start(if aof { &["--aof"] } else { &[] });
        let (a, b) = keys_on_two_shards();
        // Enough keys that copying the dataset takes a while, for a
        // transaction to land in the middle of it.
        let mut fill = server.conn();
        for batch in 0..100 {
            let mut args = vec!["MSET".to_string()];
            for i in 0..2000 {
                args.push(format!("fill:{batch}:{i}"));
                args.push("x".repeat(32));
            }
            let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            assert!(fill.cmd(&refs).ok());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let (stop, a, b) = (Arc::clone(&stop), a.clone(), b.clone());
            let mut c = server.conn();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    assert!(c.cmd(&["MULTI"]).ok());
                    c.cmd(&["INCR", &a]);
                    c.cmd(&["INCR", &b]);
                    assert_eq!(c.cmd(&["EXEC"]).arr().len(), 2);
                }
            })
        };
        let mut c = server.conn();
        // BGSAVE: it copies the dataset on a thread of its own, beside the
        // commands (SAVE is a command, and a transaction waits for it).
        for _ in 0..15 {
            assert!(!c.cmd(&["BGSAVE"]).is_err());
            let deadline = Instant::now() + Duration::from_secs(30);
            while !c
                .cmd(&["INFO", "persistence"])
                .s()
                .contains("rdb_bgsave_in_progress:0")
            {
                assert!(Instant::now() < deadline, "BGSAVE did not finish");
                std::thread::sleep(Duration::from_millis(20));
            }
            let path = server.dir.join("dump.kdb");
            let snapshot = kividb::snapshot::load_snapshot(path.to_str().unwrap()).unwrap();
            let (x, y) = (counter(&snapshot, &a), counter(&snapshot, &b));
            assert_eq!(x, y, "aof {aof}: the snapshot holds half a transaction");
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
    }
}

/// A backup taken while writes are running restores to the dataset as it was
/// at SEAL: everything before START, everything between START and SEAL, and
/// nothing after — with no write counted twice and none half-applied.
#[test]
fn a_backup_taken_under_load_restores_to_the_seal_boundary() {
    // And with the BASE written compressed (`rdbcompression yes`, #879).
    for (aof, compression) in [(false, "no"), (true, "no"), (false, "yes"), (true, "yes")] {
        let mut args = vec!["--rdbcompression", compression];
        if aof {
            args.push("--aof");
        }
        let source = Server::start(&args);
        let mut c = source.conn();

        for i in 0..500 {
            c.cmd(&["SET", &format!("k:{i}"), &format!("v{i}")]);
        }
        c.cmd(&["SET", "ttl", "v", "EX", "10000"]);
        c.cmd(&["RPUSH", "list", "a", "b", "c"]);
        c.cmd(&["XADD", "stream", "IDMP", "p", "m1", "*", "f", "v"]);
        c.cmd(&["TS.CREATE", "ts:src"]);
        c.cmd(&["TS.CREATE", "ts:dst"]);
        c.cmd(&[
            "TS.CREATERULE",
            "ts:src",
            "ts:dst",
            "AGGREGATION",
            "avg",
            "1000",
        ]);
        c.cmd(&["TS.ADD", "ts:src", "1000", "10"]);
        c.cmd(&[
            "FT.CREATE",
            "idx",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "doc:",
            "SCHEMA",
            "t",
            "TEXT",
        ]);
        c.cmd(&["FT.ALIASADD", "idxalias", "idx"]);
        c.cmd(&["HSET", "doc:1", "t", "hello world"]);
        c.cmd(&["SELECT", "3"]);
        c.cmd(&["SET", "in-db-3", "yes"]);
        c.cmd(&["SELECT", "0"]);
        c.cmd(&["SET", "counter", "0"]);

        // A writer running across START and SEAL: one INCR, one RPUSH, repeat.
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let stop = Arc::clone(&stop);
            let mut w = source.conn();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    w.cmd(&["INCR", "counter"]);
                    w.cmd(&["RPUSH", "log", "x"]);
                }
            })
        };
        std::thread::sleep(Duration::from_millis(100));

        assert!(c.cmd(&["BACKUP", "START"]).ok());
        assert!(c.cmd(&["BACKUP", "START"]).is_err(), "one backup at a time");
        wait_for_state(&mut c, "incrementing");
        assert!(
            c.cmd(&["INFO", "persistence"])
                .s()
                .contains("backup_in_progress:1")
        );

        // Before SEAL only the BASE snapshot is listed, by absolute path, and
        // it does not change while writes continue.
        let listed = c.cmd(&["BACKUP", "LIST"]).strings();
        assert_eq!(listed.len(), 1, "{listed:?}");
        let base = Path::new(&listed[0]);
        assert!(
            base.is_absolute() && listed[0].ends_with(".base.kdb"),
            "{listed:?}"
        );
        let base_len = base.metadata().unwrap().len();
        let magic: &[u8] = if compression == "yes" {
            b"KIVIDBZ1"
        } else {
            b"KIVIDB01"
        };
        assert!(
            std::fs::read(base).unwrap().starts_with(magic),
            "{compression}"
        );

        c.cmd(&["SET", "during", "window"]);
        c.cmd(&["DEL", "k:0"]);
        c.cmd(&["SELECT", "3"]);
        c.cmd(&["SET", "during-db-3", "window"]);
        c.cmd(&["SELECT", "0"]);
        c.cmd(&["TS.ADD", "ts:src", "1500", "30"]);
        c.cmd(&["HSET", "doc:2", "t", "hello again"]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(base.metadata().unwrap().len(), base_len);

        assert!(c.cmd(&["BACKUP", "SEAL"]).ok());
        let counter_after_seal: i64 = c.cmd(&["GET", "counter"]).s().parse().unwrap();
        c.cmd(&["SET", "after-seal", "not in the backup"]);
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();

        assert_eq!(status(&mut c), ("sealed".to_string(), String::new()));
        let names: Vec<String> = c
            .cmd(&["BACKUP", "LIST"])
            .strings()
            .iter()
            .map(|p| {
                Path::new(p)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names[0].ends_with(".base.kdb") && names[1].ends_with(".incr.aof"));
        assert_eq!(names[2], "appendonly.aof.manifest");
        assert!(
            c.cmd(&["BACKUP", "START"]).is_err(),
            "sealed: CLEANUP first"
        );
        assert!(
            c.cmd(&["BACKUP", "ABORT"]).is_err(),
            "sealed: too late to abort"
        );
        assert!(
            c.cmd(&["INFO", "persistence"])
                .s()
                .contains("backup_in_progress:0")
        );

        let manifest = copy_backup(&mut c, &source.dir.join("copied"));
        assert!(c.cmd(&["BACKUP", "CLEANUP"]).ok());
        assert_eq!(status(&mut c).0, "idle");
        assert!(c.cmd(&["BACKUP", "LIST"]).arr().is_empty());
        assert_eq!(
            std::fs::read_dir(base.parent().unwrap()).unwrap().count(),
            0
        );

        // ── Restore into a fresh process ─────────────────────────────────
        let preload = format!("aof:{}", manifest.display());
        let restored = Server::start(&["--preload-file", &preload]);
        let mut r = restored.conn();
        wait_until_loaded(&mut r);

        assert_eq!(r.cmd(&["GET", "k:499"]).s(), "v499");
        assert_eq!(r.cmd(&["GET", "k:0"]), V::Nil, "deleted during the window");
        assert_eq!(r.cmd(&["GET", "during"]).s(), "window");
        assert_eq!(r.cmd(&["GET", "after-seal"]), V::Nil);
        let ttl = r.cmd(&["TTL", "ttl"]).i();
        assert!((1..=10000).contains(&ttl), "TTL was {ttl}");
        assert_eq!(
            r.cmd(&["LRANGE", "list", "0", "-1"]).strings(),
            ["a", "b", "c"]
        );
        r.cmd(&["SELECT", "3"]);
        assert_eq!(r.cmd(&["GET", "in-db-3"]).s(), "yes");
        assert_eq!(r.cmd(&["GET", "during-db-3"]).s(), "window");
        r.cmd(&["SELECT", "0"]);

        // The seal boundary: no later than the SEAL command, and whole.
        let counter: i64 = r.cmd(&["GET", "counter"]).s().parse().unwrap();
        let log = r.cmd(&["LLEN", "log"]).i();
        assert!(
            counter > 0 && counter <= counter_after_seal,
            "{counter} vs {counter_after_seal}"
        );
        assert!((log - counter).abs() <= 1, "counter {counter}, log {log}");

        // What a stream remembers about its producers, and a series' rules,
        // are part of the dataset.
        assert_eq!(
            r.cmd(&["XINFO", "STREAM", "stream"])
                .field("iids-tracked")
                .i(),
            1
        );
        // The bucket is still open: with LATEST, from the source the
        // compaction still knows (#128).
        let compacted = r.cmd(&["TS.RANGE", "ts:dst", "-", "+", "LATEST"]);
        assert_eq!(compacted.arr().len(), 1);
        assert_eq!(compacted.arr()[0].arr()[1].s(), "20", "avg of 10 and 30");

        // The index, its alias, and documents from both sides of START.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let found = r.cmd(&["FT.SEARCH", "idxalias", "hello"]);
            if matches!(&found, V::Arr(items) if items.first() == Some(&V::Int(2))) {
                break;
            }
            assert!(Instant::now() < deadline, "index not restored: {found:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn an_unsealed_backup_can_be_aborted_and_started_again() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["SET", "k", "v"]);

    assert_eq!(status(&mut c).0, "idle");
    assert!(c.cmd(&["BACKUP", "SEAL"]).is_err());
    assert!(c.cmd(&["BACKUP", "ABORT"]).is_err());
    assert!(c.cmd(&["BACKUP", "CLEANUP"]).is_err());

    assert!(c.cmd(&["BACKUP", "START"]).ok());
    wait_for_state(&mut c, "incrementing");
    assert!(c.cmd(&["BACKUP", "ABORT"]).ok());
    let (state, error) = status(&mut c);
    assert_eq!(state, "failed");
    assert!(!error.is_empty());
    assert!(c.cmd(&["BACKUP", "SEAL"]).is_err());

    // A failed backup does not stand in the way of the next one.
    std::thread::sleep(Duration::from_millis(200));
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    wait_for_state(&mut c, "incrementing");
    assert!(c.cmd(&["BACKUP", "SEAL"]).ok());
    assert_eq!(c.cmd(&["BACKUP", "LIST"]).arr().len(), 3);
    assert!(c.cmd(&["BACKUP", "CLEANUP"]).ok());

    // The backup directory must be empty: what is in it is the backup.
    std::fs::write(server.dir.join("backupdir").join("stray"), "x").unwrap();
    let reply = c.cmd(&["BACKUP", "START"]);
    assert!(
        reply.is_err() && reply.s().contains("not empty"),
        "{reply:?}"
    );

    assert!(c.cmd(&["BACKUP", "BOGUS"]).is_err());
    assert!(matches!(c.cmd(&["BACKUP", "HELP"]), V::Arr(_)));
}

fn persistence_field(c: &mut Conn, name: &str) -> i64 {
    let info = c.cmd(&["INFO", "persistence"]);
    info.s()
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name}:")))
        .unwrap_or_else(|| panic!("no {name} in INFO persistence"))
        .trim()
        .parse()
        .unwrap()
}

fn wait_for_field(c: &mut Conn, name: &str, wanted: i64) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while persistence_field(c, name) != wanted {
        assert!(Instant::now() < deadline, "{name} never became {wanted}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// `LASTSAVE` was 0 after every start, and moved only for `SAVE` and
/// `BGSAVE`; the AOF's rewrite fields were never set, and
/// `rdb_last_bgsave_time_sec` held the time of the save, not how long it
/// took (#149).
#[test]
fn lastsave_starts_at_the_start_and_moves_with_every_save() {
    let before = unix_now();
    let server = Server::start(&["--aof"]);
    let mut c = server.conn();
    let started = c.cmd(&["LASTSAVE"]).i();
    assert!(started >= before && started <= unix_now(), "{started}");
    for suffix in [
        "time_ms",
        "gate_us",
        "capture_us",
        "handoff_us",
        "workers",
        "worker_median_us",
        "worker_max_us",
    ] {
        assert_eq!(
            persistence_field(&mut c, &format!("aof_last_rewrite_{suffix}")),
            -1
        );
    }
    assert_eq!(persistence_field(&mut c, "rdb_last_bgsave_time_sec"), -1);

    // LASTSAVE counts in seconds.
    std::thread::sleep(Duration::from_millis(1100));
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
    wait_for_field(&mut c, "aof_rewrite_in_progress", 0);
    let deadline = Instant::now() + Duration::from_secs(20);
    while c.cmd(&["LASTSAVE"]).i() == started {
        assert!(
            Instant::now() < deadline,
            "BGREWRITEAOF did not move LASTSAVE"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(persistence_field(&mut c, "aof_last_rewrite_time_ms") >= 0);
    assert!(persistence_field(&mut c, "aof_last_rewrite_time_sec") >= 0);
    let gate = persistence_field(&mut c, "aof_last_rewrite_gate_us");
    let capture = persistence_field(&mut c, "aof_last_rewrite_capture_us");
    let handoff = persistence_field(&mut c, "aof_last_rewrite_handoff_us");
    assert!(capture >= 0 && handoff >= 0 && gate >= capture + handoff);
    // One key is below snapshot::PARALLEL_CAPTURE_MIN_KEYS.
    assert_eq!(persistence_field(&mut c, "aof_last_rewrite_workers"), 1);
    let median = persistence_field(&mut c, "aof_last_rewrite_worker_median_us");
    let max = persistence_field(&mut c, "aof_last_rewrite_worker_max_us");
    assert!(median >= 0 && median == max && max <= capture);

    assert!(c.cmd(&["BGSAVE"]).s().contains("started"));
    wait_for_field(&mut c, "rdb_bgsave_in_progress", 0);
    let took = persistence_field(&mut c, "rdb_last_bgsave_time_sec");
    assert!((0..60).contains(&took), "{took}");
}

/// With the AOF on, a write is acknowledged once its record is in the file:
/// a server killed with no warning keeps every write its clients were told
/// was made. It acknowledged the write once the record was queued, and lost
/// the last few (#147).
#[test]
fn a_killed_server_keeps_every_acknowledged_write() {
    let mut server = Server::start(&["--aof"]);
    // The default; `no` gives up the guarantee for speed (1.1.2's way).
    let mut c = server.conn();
    let setting = c.cmd(&["CONFIG", "GET", "aof-ack-after-write"]);
    assert_eq!(setting.arr()[1].s(), "yes");
    assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
    assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "yes"]).ok());
    assert!(
        c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "maybe"])
            .is_err()
    );
    drop(c);
    for round in 0..3 {
        let port = server.port;
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let writers: Vec<_> = (0..6)
            .map(|w| {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    let mut c = Conn::connect(port);
                    let key = format!("acked:{round}:{w}");
                    let mut acked = 0i64;
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        let reply = c.try_cmd(&["INCR", &key]);
                        match reply {
                            Some(V::Int(n)) => acked = n,
                            _ => break,
                        }
                    }
                    (key, acked)
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(700));
        server.child.kill().unwrap();
        server.child.wait().unwrap();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let acked: Vec<(String, i64)> = writers.into_iter().map(|w| w.join().unwrap()).collect();
        server.restart_with(&["--aof"]);
        let mut c = server.conn();
        for (key, acked) in acked {
            let kept: i64 = match c.cmd(&["GET", &key]) {
                V::Str(n) => n.parse().unwrap(),
                _ => 0,
            };
            assert!(
                kept >= acked,
                "round {round}: {key} kept {kept}, {acked} acknowledged"
            );
        }
    }
}

/// `appendfsync always` (#513): a reply to a write is sent only once its
/// record is synced to disk, whether the setting comes from the
/// configuration file, the command line or `CONFIG SET`. It was accepted
/// and the file synced once a second, so a power failure could lose a
/// second of acknowledged writes. The sync is held at a test failpoint, and
/// no reply may come while it is held.
#[test]
fn appendfsync_always_replies_only_once_the_write_is_synced() {
    const SET: &[u8] = b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$1\r\nv\r\n";
    for how in ["file", "command line", "CONFIG SET"] {
        let dir = tempfile::tempdir().unwrap().keep();
        let port = free_port();
        let mut extra = vec!["--aof"];
        match how {
            "file" => std::fs::write(dir.join("kividb.conf"), "appendfsync always\n").unwrap(),
            "command line" => extra.extend(["--appendfsync", "always"]),
            _ => {}
        }
        let child = kividb(&dir, port, &extra)
            .env("KIVIDB_TEST_FAILPOINTS", "aof-fsync-before-reply")
            .stderr(Stdio::null())
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, dir, child };
        let mut c = server.conn();
        if how == "CONFIG SET" {
            let before = c.cmd(&["CONFIG", "GET", "appendfsync"]);
            assert_eq!(before.arr()[1].s(), "everysec");
            assert!(
                c.cmd(&["CONFIG", "SET", "appendfsync", "sometimes"])
                    .is_err()
            );
            assert!(c.cmd(&["CONFIG", "SET", "appendfsync", "always"]).ok());
        }
        let setting = c.cmd(&["CONFIG", "GET", "appendfsync"]);
        assert_eq!(setting.arr()[1].s(), "always", "{how}");

        let held = server.dir.join("failpoint.aof-fsync-before-reply.1");
        c.writer.write_all(SET).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !held.exists() {
            assert!(
                Instant::now() < deadline,
                "{how}: the write was acknowledged without a sync"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // The sync is held: no reply yet.
        c.writer
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let mut line = String::new();
        let early = c.reader.read_line(&mut line);
        assert!(
            early.is_err() && line.is_empty(),
            "{how}: replied {line:?} before its write was synced"
        );
        c.writer
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        std::fs::remove_file(&held).unwrap();
        assert!(c.read().ok(), "{how}");

        // Under `everysec` the reply does not wait for a sync.
        assert!(c.cmd(&["CONFIG", "SET", "appendfsync", "everysec"]).ok());
        assert!(c.cmd(&["SET", "k2", "v"]).ok());
        assert!(
            !server
                .dir
                .join("failpoint.aof-fsync-before-reply.2")
                .exists(),
            "{how}: synced for a reply under everysec"
        );
    }
}

/// The test hold of the sync for replies under `appendfsync always` is
/// reached by that sync only, not by the second's sync, which answers no
/// reply (#515). The second's sync took it too: when it ran first, with a
/// write's record in the file, it took the hit a test waited for, and the
/// write's own sync then waited at the next hit, which the test above never
/// lets go of. Here the second's sync is held (at `fsync`) with a record
/// unsynced while the setting turns to `always`, and a write is sent: the
/// first hold of the reply's sync is the write's, and its reply comes once
/// that is let go.
#[test]
fn the_reply_sync_failpoint_is_the_replys_not_the_seconds_sync() {
    const SET: &[u8] = b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$1\r\nw\r\n";
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let child = kividb(&dir, port, &["--aof"])
        .env("KIVIDB_TEST_FAILPOINTS", "fsync,aof-fsync-before-reply")
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb");
    let server = Server { port, dir, child };
    let wait_for = |path: &std::path::Path, what: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !path.exists() {
            assert!(Instant::now() < deadline, "{what} was never reached");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let mut c = server.conn();
    // A record written and not yet synced, under `everysec`.
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    // The second's sync, asked for, holds the writer with that record
    // unsynced.
    let mut waiter = server.conn();
    waiter
        .writer
        .write_all(b"*4\r\n$7\r\nWAITAOF\r\n$1\r\n1\r\n$1\r\n0\r\n$1\r\n0\r\n")
        .unwrap();
    let fsync = server.dir.join("failpoint.fsync.1");
    wait_for(&fsync, "the second's sync");
    // Any later second's sync goes on at once.
    let done = Arc::new(AtomicBool::new(false));
    let releaser = {
        let (dir, done) = (server.dir.clone(), done.clone());
        std::thread::spawn(move || {
            let mut next = 2;
            while !done.load(Ordering::Relaxed) {
                if std::fs::remove_file(dir.join(format!("failpoint.fsync.{next}"))).is_ok() {
                    next += 1;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    // Now every reply to a write waits for its sync, and one is sent.
    assert!(c.cmd(&["CONFIG", "SET", "appendfsync", "always"]).ok());
    c.writer.write_all(SET).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    std::fs::remove_file(&fsync).unwrap();
    // The first hold of a reply's sync is the write's.
    let held = server.dir.join("failpoint.aof-fsync-before-reply.1");
    wait_for(&held, "the reply's sync");
    std::fs::remove_file(&held).unwrap();
    c.writer
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut line = String::new();
    let replied = c.reader.read_line(&mut line);
    assert!(
        replied.is_ok() && line == "+OK\r\n",
        "no reply once the reply's sync was let go ({replied:?}, {line:?}); held again: {}",
        server
            .dir
            .join("failpoint.aof-fsync-before-reply.2")
            .exists()
    );
    c.writer
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    assert_eq!(c.cmd(&["GET", "k"]).s(), "w");
    done.store(true, Ordering::Relaxed);
    releaser.join().unwrap();
}

/// Under `appendfsync always`, a sync of the AOF that fails stops the
/// server (#514's review). The checkpoint's sync of the old log used to be
/// logged and passed over, its mark cleared: Linux reports a failed
/// writeback once to each open file, so the next sync of the log returned
/// success and answered replies whose writes could be lost. Here the old
/// log's sync is made to fail while writers keep going: the server exits,
/// and every write it acknowledged is there after a restart.
#[test]
fn appendfsync_always_stops_at_a_failed_sync() {
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let args = ["--aof", "--appendfsync", "always"];
    let mut child = kividb(&dir, port, &args)
        .env("KIVIDB_TEST_FAILPOINTS", "turn-over-sync-fails")
        .stderr(Stdio::piped())
        .spawn()
        .expect("could not start kividb");
    let stderr = child.stderr.take().unwrap();
    let said = std::thread::spawn(move || {
        let mut said = String::new();
        let _ = BufReader::new(stderr).read_to_string(&mut said);
        said
    });
    let mut server = Server { port, dir, child };
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "before", "1"]).ok());

    let writers: Vec<_> = (0..4)
        .map(|w| {
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let key = format!("acked:{w}");
                let mut acked = 0i64;
                while let Some(V::Int(n)) = c.try_cmd(&["INCR", &key]) {
                    acked = n;
                }
                (key, acked)
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(200));
    let _ = c.cmd(&["BGREWRITEAOF"]);

    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the server carried on after a failed sync under appendfsync always"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(!status.success(), "{status:?}");
    let acked: Vec<(String, i64)> = writers.into_iter().map(|w| w.join().unwrap()).collect();
    let said = said.join().unwrap();
    assert!(said.contains("failed under appendfsync always"), "{said}");

    server.restart_with(&args);
    let mut c = server.conn();
    assert_eq!(c.cmd(&["GET", "before"]).s(), "1");
    for (key, acked) in acked {
        let kept: i64 = match c.cmd(&["GET", &key]) {
            V::Str(n) => n.parse().unwrap(),
            _ => 0,
        };
        assert!(kept >= acked, "{key} kept {kept}, {acked} acknowledged");
    }
}

/// A backup's state was only in memory: after a restart, a sealed backup
/// could not be cleaned up, and no other could start (#150).
#[test]
fn a_backup_from_before_a_restart_can_be_listed_and_cleaned_up() {
    let mut server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["SET", "k", "v"]);
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    wait_for_state(&mut c, "incrementing");
    assert!(c.cmd(&["BACKUP", "SEAL"]).ok());
    let listed = c.cmd(&["BACKUP", "LIST"]).strings();
    drop(c);
    server.child.kill().unwrap();
    server.child.wait().unwrap();

    server.restart_with(&[]);
    let mut c = server.conn();
    assert_eq!(status(&mut c).0, "sealed");
    assert_eq!(c.cmd(&["BACKUP", "LIST"]).strings(), listed);
    assert!(c.cmd(&["BACKUP", "CLEANUP"]).ok());
    assert_eq!(status(&mut c).0, "idle");
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    wait_for_state(&mut c, "incrementing");
    drop(c);

    // Cut short by the restart: a failed backup, which the next one clears.
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&[]);
    let mut c = server.conn();
    assert_eq!(status(&mut c).0, "failed");
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    wait_for_state(&mut c, "incrementing");
    assert!(c.cmd(&["BACKUP", "SEAL"]).ok());
    let files = c.cmd(&["BACKUP", "LIST"]).strings();
    assert_eq!(files.len(), 3, "{files:?}");
}

/// A sealed backup's `backup-sealed-ttl` counts from its seal, across a
/// restart (#150).
#[test]
fn a_sealed_backup_from_before_a_restart_still_runs_out() {
    let mut server = Server::start(&["--backup-sealed-ttl", "10"]);
    let mut c = server.conn();
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    wait_for_state(&mut c, "incrementing");
    assert!(c.cmd(&["BACKUP", "SEAL"]).ok());
    drop(c);
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&["--backup-sealed-ttl", "10"]);
    let mut c = server.conn();
    assert_eq!(status(&mut c).0, "sealed");
    wait_for_state(&mut c, "idle");
    let left = std::fs::read_dir(server.dir.join("backupdir"))
        .unwrap()
        .count();
    assert_eq!(left, 0);
}

/// `preload-file` means "start from exactly this". If it cannot be loaded the
/// server must not come up on some other dataset, or an empty one.
#[test]
fn a_preload_target_that_cannot_be_loaded_is_fatal() {
    let dir = tempfile::tempdir().unwrap();
    for target in ["aof:missing.manifest", "rdb:missing.kdb", "nonsense"] {
        let out = kividb(dir.path(), free_port(), &["--preload-file", target])
            .output()
            .expect("could not run kividb");
        assert!(!out.status.success(), "{target} must not start");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("preload-file"), "{target}: {stderr}");
    }
}

/// `rdb:<file>` preloads a single snapshot — here, one written by SAVE.
#[test]
fn a_single_snapshot_can_be_preloaded() {
    let source = Server::start(&[]);
    let mut c = source.conn();
    c.cmd(&["SET", "from-snapshot", "yes"]);
    assert!(c.cmd(&["SAVE"]).ok());

    let preload = format!("rdb:{}", source.dir.join("dump.kdb").display());
    let restored = Server::start(&["--preload-file", &preload]);
    assert_eq!(restored.conn().cmd(&["GET", "from-snapshot"]).s(), "yes");
}

/// A hash loaded from `dump.kdb` whose fields all expire after the restart
/// is deleted when they do, like one written since: the sweep watches it.
#[test]
fn hashes_loaded_from_a_snapshot_lose_their_expired_fields_and_go() {
    // Long enough that the restart below finishes before the fields are due,
    // on a slow runner too; the wait after it counts from when they were set.
    const TTL_MS: u64 = 10_000;
    let ttl = TTL_MS.to_string();
    let ttl = ttl.as_str();
    let mut server = Server::start(&[]);
    let mut c = server.conn();
    let set_at = std::time::Instant::now();
    c.cmd(&["HSET", "h1", "f1", "v1"]);
    c.cmd(&["HPEXPIRE", "h1", ttl, "FIELDS", "1", "f1"]);
    c.cmd(&["HSET", "h2", "f1", "v1", "f2", "v2"]);
    c.cmd(&["HPEXPIRE", "h2", ttl, "FIELDS", "2", "f1", "f2"]);
    c.cmd(&["HSET", "h3", "f1", "v1", "f2", "v2"]);
    c.cmd(&["HPEXPIRE", "h3", ttl, "FIELDS", "1", "f1"]);
    assert!(c.cmd(&["SAVE"]).ok());
    drop(c);
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&[]);

    let mut c = server.conn();
    assert!(
        set_at.elapsed() < Duration::from_millis(TTL_MS),
        "the restart took longer than the fields' TTL"
    );
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 3);
    // Past the deadline, plus time for the background sweep (10 a second).
    let due = Duration::from_millis(TTL_MS + 1_500);
    std::thread::sleep(due.saturating_sub(set_at.elapsed()));
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 1);
    assert_eq!(c.cmd(&["HLEN", "h3"]).i(), 1);
}

// ── AOF replay ────────────────────────────────────────────────────────────────

/// Writes that give a TTL as "this long from now", in every spelling, and the
/// keys (and hash fields) they leave with one.
const RELATIVE_TTL_WRITES: &[&[&str]] = &[
    &["SET", "x:set-ex", "v", "EX", "1000"],
    &["SET", "x:set-px", "v", "PX", "1000000"],
    &["SET", "x:set-ifeq", "EX"],
    &["SET", "x:set-ifeq", "v", "IFEQ", "EX", "PX", "1000000"],
    &["SETEX", "x:setex", "1000", "v"],
    &["PSETEX", "x:psetex", "1000000", "v"],
    &["SET", "x:expire", "v"],
    &["EXPIRE", "x:expire", "1000"],
    &["SET", "x:pexpire", "v"],
    &["PEXPIRE", "x:pexpire", "1000000"],
    &["SET", "x:getex", "v"],
    &["GETEX", "x:getex", "EX", "1000"],
    &["MSETEX", "2", "x:{m}1", "v", "x:{m}2", "v", "EX", "1000"],
    &["INCREX", "x:increx", "BYINT", "5", "EX", "1000"],
    &["INCREX", "x:increx", "BYINT", "5", "EX", "5000", "ENX"],
    &["HSET", "x:hash", "a", "1", "b", "2"],
    &["HEXPIRE", "x:hash", "1000", "FIELDS", "1", "a"],
    &["HPEXPIRE", "x:hash", "1000000", "FIELDS", "1", "b"],
    &["HSETEX", "x:hash", "EX", "1000", "FIELDS", "1", "c", "3"],
    &["HSET", "x:hash", "d", "4"],
    &["HGETEX", "x:hash", "PX", "1000000", "FIELDS", "1", "d"],
    // A TTL that is not in the future deletes the key there and then.
    &["SET", "x:gone-1", "v"],
    &["EXPIRE", "x:gone-1", "-1"],
    &["SET", "x:gone-2", "v"],
    &["PEXPIRE", "x:gone-2", "0"],
    // Taking a TTL away.
    &["SET", "x:persist", "v", "EX", "1000"],
    &["GETEX", "x:persist", "PERSIST"],
];

const KEYS_WITH_A_TTL: &[&str] = &[
    "x:set-ex",
    "x:set-px",
    "x:set-ifeq",
    "x:setex",
    "x:psetex",
    "x:expire",
    "x:pexpire",
    "x:getex",
    "x:{m}1",
    "x:{m}2",
    "x:increx",
];

/// When each key, and each field of the hash, expires: Unix milliseconds.
fn expiry_times(c: &mut Conn) -> Vec<i64> {
    let mut times: Vec<i64> = KEYS_WITH_A_TTL
        .iter()
        .map(|key| c.cmd(&["PEXPIRETIME", key]).i())
        .collect();
    let fields = c.cmd(&["HPEXPIRETIME", "x:hash", "FIELDS", "4", "a", "b", "c", "d"]);
    times.extend(fields.arr().iter().map(|t| t.i()));
    times
}

/// The same moments, give or take the time one command takes to run.
fn assert_same_expiries(expected: &[i64], actual: &[i64]) {
    assert_eq!(expected.len(), actual.len());
    for (i, (want, got)) in expected.iter().zip(actual).enumerate() {
        assert!(*want > 0, "entry {i} has no TTL: {expected:?}");
        assert!(
            (want - got).abs() < 250,
            "entry {i} expires at {got}, expected {want}"
        );
    }
}

/// A TTL does not start over because the server was restarted: the AOF
/// records when a key expires, not how long it had left when it was written.
#[test]
fn ttls_survive_an_aof_replay_unchanged() {
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    for write in RELATIVE_TTL_WRITES {
        let reply = c.cmd(write);
        assert!(!reply.is_err(), "{write:?}: {reply:?}");
    }
    let before = expiry_times(&mut c);
    drop(c);

    // Let the AOF reach the file, stop the server without a shutdown snapshot,
    // and stay down long enough that a TTL counted again from the restart
    // would be visibly later.
    std::thread::sleep(Duration::from_millis(1500));
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    server.restart_with(&["--aof"]);

    let mut c = server.conn();
    assert_same_expiries(&before, &expiry_times(&mut c));
    assert_eq!(c.cmd(&["GET", "x:increx"]).s(), "10");
    assert_eq!(c.cmd(&["EXISTS", "x:gone-1", "x:gone-2"]).i(), 0);
    assert_eq!(c.cmd(&["TTL", "x:persist"]).i(), -1);
    assert_eq!(c.cmd(&["HGETALL", "x:hash"]).arr().len(), 8);
}

// ── A persistence file that cannot be loaded ─────────────────────────────────

/// A `dump.kdb` or an
/// `appendonly.aof` that is there but cannot be loaded used to be skipped with
/// a warning: the server came up empty, served, and overwrote the file at its
/// next save. It must not start.
#[test]
fn a_persistence_file_that_cannot_be_loaded_is_fatal() {
    let garbage = b"this is not a snapshot\x00\x01\x02".repeat(20);
    for (file, extra) in [
        ("dump.kdb", &[][..]),
        ("dump.rdb", &[][..]),
        ("appendonly.aof", &["--aof"][..]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(file), &garbage).unwrap();
        let out = kividb(dir.path(), free_port(), extra)
            .output()
            .expect("could not run kividb");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{file}: started anyway\n{stderr}");
        assert!(
            stderr.contains("[FATAL]") && stderr.contains(file),
            "{file}: {stderr}"
        );
        // And it left the file alone.
        assert_eq!(std::fs::read(dir.path().join(file)).unwrap(), garbage);
    }

    // Something that cannot even be opened as a file.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dump.kdb")).unwrap();
    let out = kividb(dir.path(), free_port(), &[])
        .output()
        .expect("could not run kividb");
    assert!(!out.status.success());

    // A good log with damage in the middle: nothing of it is loaded.
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    for i in 0..50 {
        assert!(c.cmd(&["SET", &format!("k{i}"), "v"]).ok());
    }
    drop(c);
    std::thread::sleep(Duration::from_millis(1500));
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let aof = server.dir.join("appendonly.aof");
    let mut log = std::fs::read(&aof).unwrap();
    let middle = log.len() / 2;
    log.splice(middle..middle, b"!!damage!!".iter().copied());
    std::fs::write(&aof, &log).unwrap();
    let out = kividb(&server.dir, server.port, &["--aof"])
        .output()
        .expect("could not run kividb");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("bad file format"), "{stderr}");
}

/// A log that ends in half a record — the process was killed while appending —
/// is not damage. It loads, the half record is cut off, and the log goes on
/// being appended to and loads again.
#[test]
fn a_truncated_aof_tail_is_cut_off_and_the_log_stays_usable() {
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    for i in 0..20 {
        assert!(c.cmd(&["SET", &format!("k{i}"), "v"]).ok());
    }
    drop(c);
    std::thread::sleep(Duration::from_millis(1500));
    server.child.kill().unwrap();
    server.child.wait().unwrap();

    let aof = server.dir.join("appendonly.aof");
    let whole = std::fs::read(&aof).unwrap();
    let mut torn = whole.clone();
    torn.extend_from_slice(b"*3\r\n$3\r\nSET\r\n$4\r\nhalf");
    std::fs::write(&aof, &torn).unwrap();

    server.restart_with(&["--aof"]);
    let mut c = server.conn();
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 20);
    assert_eq!(c.cmd(&["EXISTS", "half"]).i(), 0);
    assert!(c.cmd(&["SET", "after", "v"]).ok());
    drop(c);
    std::thread::sleep(Duration::from_millis(1500));
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let log = std::fs::read(&aof).unwrap();
    assert!(
        !log.windows(4).any(|w| w == b"half"),
        "the partial record was left in the file"
    );

    // The record written after the tear follows whole records, so this loads.
    server.restart_with(&["--aof"]);
    let mut c = server.conn();
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 21);
    assert_eq!(c.cmd(&["GET", "after"]).s(), "v");
}

/// `parts` as a record of the AOF.
fn record(parts: &[&str]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", parts.len()).into_bytes();
    for p in parts {
        out.extend_from_slice(format!("${}\r\n{p}\r\n", p.len()).as_bytes());
    }
    out
}

fn holds(log: &[u8], records: &[&[&str]]) -> bool {
    let wanted: Vec<u8> = records.iter().flat_map(|r| record(r)).collect();
    log.windows(wanted.len()).any(|w| w == wanted.as_slice())
}

/// A transaction's records are in the AOF between a `MULTI` and an `EXEC`,
/// as in Redis, so that a replay can tell a whole one from one cut off by a
/// crash; a script's too. One that wrote once is logged as that one write
/// (#172).
#[test]
fn a_transaction_is_logged_between_multi_and_exec() {
    let server = Server::start(&["--aof"]);
    let mut c = server.conn();
    // The stream's first write says which database it is for.
    assert!(c.cmd(&["SET", "first", "0"]).ok());
    assert!(c.cmd(&["MULTI"]).ok());
    c.cmd(&["SET", "x", "1"]);
    c.cmd(&["GET", "x"]);
    c.cmd(&["SET", "y", "2"]);
    assert_eq!(c.cmd(&["EXEC"]).arr().len(), 3);
    assert!(c.cmd(&["MULTI"]).ok());
    c.cmd(&["SET", "z", "3"]);
    assert_eq!(c.cmd(&["EXEC"]).arr().len(), 1);
    #[cfg(feature = "lua")]
    {
        c.cmd(&[
            "EVAL",
            "redis.call('SET', KEYS[1], 'a') return redis.call('SET', KEYS[2], 'b')",
            "2",
            "s1",
            "s2",
        ]);
        c.cmd(&["EVAL", "return redis.call('SET', KEYS[1], 'c')", "1", "s3"]);
    }
    assert!(c.cmd(&["SET", "last", "4"]).ok());

    // Acknowledged after it is written: the file holds it now.
    let log = std::fs::read(server.dir.join("appendonly.aof")).unwrap();
    assert!(
        holds(
            &log,
            &[
                &["MULTI"],
                &["SET", "x", "1"],
                &["SET", "y", "2"],
                &["EXEC"]
            ]
        ),
        "{}",
        String::from_utf8_lossy(&log)
    );
    let multis = log
        .windows(record(&["MULTI"]).len())
        .filter(|w| *w == record(&["MULTI"]).as_slice())
        .count();
    #[cfg(feature = "lua")]
    {
        assert!(holds(
            &log,
            &[
                &["MULTI"],
                &["SET", "s1", "a"],
                &["SET", "s2", "b"],
                &["EXEC"]
            ]
        ));
        assert!(holds(&log, &[&["SET", "s3", "c"], &["SET", "last", "4"]]));
        assert_eq!(multis, 2, "{}", String::from_utf8_lossy(&log));
    }
    #[cfg(not(feature = "lua"))]
    assert_eq!(multis, 1, "{}", String::from_utf8_lossy(&log));
    assert!(holds(&log, &[&["EXEC"], &["SET", "z", "3"]]));
}

/// A transaction cut off at the end of the AOF â€” its `EXEC` never written â€”
/// is dropped whole and cut off the file, as Redis reverts it; everything
/// before it is kept. Whether the cut fell between two of its records or in
/// the middle of one (#172).
#[test]
fn a_transaction_cut_off_at_the_end_of_the_aof_is_dropped_whole() {
    for torn in [false, true] {
        let mut server = Server::start(&["--aof"]);
        let mut c = server.conn();
        for i in 0..10 {
            assert!(c.cmd(&["SET", &format!("k{i}"), "v"]).ok());
        }
        assert!(c.cmd(&["MULTI"]).ok());
        c.cmd(&["SET", "whole1", "v"]);
        c.cmd(&["SET", "whole2", "v"]);
        assert_eq!(c.cmd(&["EXEC"]).arr().len(), 2);
        drop(c);
        std::thread::sleep(Duration::from_millis(1500));
        server.child.kill().unwrap();
        server.child.wait().unwrap();

        let aof = server.dir.join("appendonly.aof");
        let mut log = std::fs::read(&aof).unwrap();
        for r in [&["MULTI"][..], &["SET", "cut1", "v"], &["SET", "cut2", "v"]] {
            log.extend_from_slice(&record(r));
        }
        if torn {
            log.extend_from_slice(b"*3\r\n$3\r\nSET\r\n$4\r\ncu");
        }
        std::fs::write(&aof, &log).unwrap();

        let mut c = restart_with_aof(&mut server);
        assert_eq!(c.cmd(&["DBSIZE"]).i(), 12, "torn {torn}");
        assert_eq!(c.cmd(&["EXISTS", "cut1", "cut2"]).i(), 0, "torn {torn}");
        assert_eq!(c.cmd(&["EXISTS", "whole1", "whole2"]).i(), 2, "torn {torn}");
        assert!(c.cmd(&["SET", "after", "v"]).ok());
        drop(c);
        std::thread::sleep(Duration::from_millis(1500));
        server.child.kill().unwrap();
        server.child.wait().unwrap();
        let log = std::fs::read(&aof).unwrap();
        assert!(
            !log.windows(3).any(|w| w == b"cut"),
            "torn {torn}: the unfinished transaction was left in the file"
        );

        // What was written after it follows whole transactions: this loads,
        // and has nothing to revert.
        let mut c = restart_with_aof(&mut server);
        assert_eq!(c.cmd(&["DBSIZE"]).i(), 13, "torn {torn}");
        assert_eq!(c.cmd(&["GET", "after"]).s(), "v");
    }
}

/// A server with the AOF on, a key written, a checkpoint (SAVE), another
/// key written after it, and then killed: the files a checkpoint starts from.
fn checkpointed_then_written(server: &mut Server) {
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "in-dump", "1"]).ok());
    assert!(c.cmd(&["SAVE"]).ok());
    assert!(c.cmd(&["SET", "in-log", "2"]).ok());
    drop(c);
    std::thread::sleep(Duration::from_millis(1500));
    server.child.kill().unwrap();
    server.child.wait().unwrap();
}

fn restart_with_aof(server: &mut Server) -> Conn {
    server.restart_with(&["--aof"]);
    server.conn()
}

/// A checkpoint turns the log over (the old log becomes `.prev`, a new delta
/// for the next save number starts) and only then writes its snapshot, with
/// writes no longer held. Stopped in between, the snapshot on disk is still
/// the old one: the old log and then the new one are replayed on top of it,
/// and nothing written on either side of the turn-over is lost.
/// `auto-aof-rewrite-percentage` and `-min-size` take effect when set, as in
/// Redis: 0 stops automatic rewrites. They were read once at startup, and
/// `CONFIG SET` was answered OK with no effect.
#[test]
fn automatic_rewrites_follow_config_set() {
    let server = Server::start(&["--aof"]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "auto-aof-rewrite-percentage", "0"])
            .ok()
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "auto-aof-rewrite-min-size", "1mb"])
            .ok()
    );
    let get = |c: &mut Conn, name: &str| c.cmd(&["CONFIG", "GET", name]).arr()[1].s().to_string();
    assert_eq!(get(&mut c, "auto-aof-rewrite-percentage"), "0");
    assert_eq!(get(&mut c, "auto-aof-rewrite-min-size"), "1048576");
}

#[test]
fn a_checkpoint_stopped_before_its_snapshot_is_resumed_from_both_logs() {
    let mut server = Server::start(&["--aof"]);
    checkpointed_then_written(&mut server);

    // As the turn-over leaves it: the log moved aside, and a new delta that
    // goes on from the next save number, with a write made after it.
    let aof = server.dir.join("appendonly.aof");
    let old = std::fs::read(&aof).unwrap();
    assert!(
        old.starts_with(b"KIVIDLT1"),
        "the log is a delta after a SAVE"
    );
    let number = u64::from_le_bytes(old[8..16].try_into().unwrap());
    std::fs::rename(&aof, server.dir.join("appendonly.aof.prev")).unwrap();
    let mut fresh = b"KIVIDLT1".to_vec();
    fresh.extend_from_slice(&(number + 1).to_le_bytes());
    fresh.extend_from_slice(b"*3\r\n$3\r\nSET\r\n$9\r\nafter-cut\r\n$1\r\n3\r\n");
    std::fs::write(&aof, &fresh).unwrap();

    let mut c = restart_with_aof(&mut server);
    assert_eq!(c.cmd(&["GET", "in-dump"]).s(), "1");
    assert_eq!(c.cmd(&["GET", "in-log"]).s(), "2");
    assert_eq!(c.cmd(&["GET", "after-cut"]).s(), "3");
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 3);

    // And the next checkpoint finishes what that one did not.
    assert!(c.cmd(&["SET", "later", "4"]).ok());
    assert!(c.cmd(&["SAVE"]).ok());
    assert!(!server.dir.join("appendonly.aof.prev").exists());
    drop(c);
    std::thread::sleep(Duration::from_millis(1500));
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let mut c = restart_with_aof(&mut server);
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 4);
    assert_eq!(c.cmd(&["GET", "after-cut"]).s(), "3");
}

/// A checkpoint that finished, but was stopped before it removed the old
/// log: the snapshot already holds what that log holds. Replaying it would
/// apply those writes twice, so it is set aside.
#[test]
fn the_old_log_of_a_finished_checkpoint_is_not_replayed() {
    let mut server = Server::start(&["--aof"]);
    checkpointed_then_written(&mut server);
    // What the finished checkpoint's old log held: already in its snapshot,
    // and a counter shows it if it is applied again.
    std::fs::write(
        server.dir.join("appendonly.aof.prev"),
        b"*2\r\n$4\r\nINCR\r\n$7\r\ncounter\r\n",
    )
    .unwrap();

    let mut c = restart_with_aof(&mut server);
    assert_eq!(c.cmd(&["EXISTS", "counter"]).i(), 0);
    assert_eq!(c.cmd(&["GET", "in-dump"]).s(), "1");
    assert_eq!(c.cmd(&["GET", "in-log"]).s(), "2");
    assert!(!server.dir.join("appendonly.aof.prev").exists());
}

// ── The config file ──────────────────────────────────────────────────────────

/// `appendonly yes` in the
/// config file did nothing, and an unknown directive or an unreadable value
/// was dropped without a word.
#[test]
fn the_config_file_is_read_strictly() {
    for (body, needle) in [
        ("port 0\nthis-directive-does-not-exist 42\n", "line 2"),
        ("maxmemory notanumber\n", "maxmemory"),
        ("appendonly perhaps\n", "appendonly"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kividb.conf"), body).unwrap();
        let out = kividb(dir.path(), free_port(), &[])
            .output()
            .expect("could not run kividb");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{body:?} started anyway");
        assert!(
            stderr.contains("Bad directive") && stderr.contains(needle),
            "{body:?}: {stderr}"
        );
    }

    // `appendonly yes` turns the AOF on; `dir` is where the files go; an
    // option given on the command line beats the file.
    let dir = tempfile::tempdir().unwrap().keep();
    let data = dir.join("data");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(
        dir.join("kividb.conf"),
        format!(
            "appendonly yes\nmaxmemory 100mb\nport 1\ndir \"{}\"\nsave 900 1\n",
            data.display().to_string().replace('\\', "\\\\")
        ),
    )
    .unwrap();
    let port = free_port();
    let child = kividb(&dir, port, &[])
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb");
    let server = Server { port, dir, child };
    let mut c = server.conn();
    let persistence = c.cmd(&["INFO", "persistence"]);
    assert!(persistence.s().contains("aof_enabled:1"), "{persistence:?}");
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "maxmemory"]).strings(),
        ["maxmemory", "104857600"]
    );
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    std::thread::sleep(Duration::from_millis(1500));
    assert!(data.join("appendonly.aof").exists());
    assert!(!server.dir.join("appendonly.aof").exists());
}

// ── HOTKEYS (Redis 8.6) ───────────────────────────────────────────────────────

#[test]
fn hotkeys_session() {
    // A server process of its own: the tracking session belongs to the
    // process and sees every command it runs.
    let server = Server::start(&[]);
    let mut c = server.conn();
    // Nothing to stop: nil, as in Redis 8.10.
    assert_eq!(c.cmd(&["HOTKEYS", "STOP"]), V::Nil);
    assert!(c.cmd(&["HOTKEYS", "START"]).is_err(), "METRICS is required");
    assert!(
        c.cmd(&["HOTKEYS", "START", "METRICS", "1", "CPU", "SLOTS", "1", "5"])
            .is_err()
    );

    assert!(
        c.cmd(&[
            "HOTKEYS", "START", "METRICS", "2", "CPU", "NET", "COUNT", "3"
        ])
        .ok()
    );
    assert!(
        c.cmd(&["HOTKEYS", "START", "METRICS", "1", "CPU"]).is_err(),
        "already running"
    );
    assert!(
        c.cmd(&["HOTKEYS", "RESET"]).is_err(),
        "must be stopped first"
    );

    let payload = "x".repeat(2000);
    for _ in 0..50 {
        c.cmd(&["SET", "hk:hot", &payload]);
        c.cmd(&["GET", "hk:hot"]);
    }
    c.cmd(&["SET", "hk:cold", "v"]);
    c.cmd(&["MSET", "hk:m1", "1", "hk:m2", "2"]);

    let running = c.cmd(&["HOTKEYS", "GET"]);
    assert_eq!(running.arr().len(), 1);
    assert_eq!(running.arr()[0].field("tracking-active").i(), 1);

    assert!(c.cmd(&["HOTKEYS", "STOP"]).ok());
    let report = c.cmd(&["HOTKEYS", "GET"]);
    let report = &report.arr()[0];
    assert_eq!(report.field("tracking-active").i(), 0);
    assert_eq!(report.field("sample-ratio").i(), 1);
    assert_eq!(
        report.field("selected-slots"),
        &V::Arr(vec![V::Arr(vec![V::Int(0), V::Int(16383)])])
    );
    assert!(report.field("net-bytes-all-commands-all-slots").i() > 200_000);
    assert!(report.field("collection-start-time-unix-ms").i() > 1_600_000_000_000);

    let by_net = report.field("by-net-bytes").arr();
    assert!(by_net.len() <= 6, "top 3 as key/value pairs: {by_net:?}");
    assert_eq!(by_net[0].s(), "hk:hot");
    assert!(by_net[1].i() > 200_000);
    let by_cpu = report.field("by-cpu-time-us").strings_or_ints();
    assert!(by_cpu.iter().any(|k| k == "hk:hot"), "{by_cpu:?}");

    // The results stay until reset.
    assert!(c.cmd(&["HOTKEYS", "RESET"]).ok());
    assert_eq!(c.cmd(&["HOTKEYS", "GET"]), V::Nil);
    assert!(matches!(c.cmd(&["HOTKEYS", "HELP"]), V::Arr(_)));
}

impl V {
    fn strings_or_ints(&self) -> Vec<String> {
        self.arr()
            .iter()
            .map(|v| match v {
                V::Int(n) => n.to_string(),
                other => other.s().to_string(),
            })
            .collect()
    }
}

// ── Scripts ───────────────────────────────────────────────────────────────────

/// What Redis's scripts call that did nothing or was missing (#154):
/// `redis.log` writes to the server's log, `redis.replicate_commands()` is
/// true, `redis.set_repl(redis.REPL_ALL)` is taken and the others refused.
#[cfg(feature = "lua")]
#[test]
fn a_script_logs_and_asks_for_effects_replication() {
    let server = Server::start(&["--logfile", "kividb.log", "--loglevel", "notice"]);
    let mut c = server.conn();
    let reply = c.cmd(&[
        "EVAL",
        "redis.log(redis.LOG_WARNING, 'from', 'a script', 7) \
         redis.log(redis.LOG_DEBUG, 'not at notice') \
         return redis.replicate_commands()",
        "0",
    ]);
    assert_eq!(reply.i(), 1, "{reply:?}");
    let reply = c.cmd(&[
        "EVAL",
        "redis.set_repl(redis.REPL_ALL) return redis.call('SET', KEYS[1], 'v')",
        "1",
        "k",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for script in [
        "redis.set_repl(redis.REPL_NONE)",
        "redis.log(redis.LOG_WARNING)",
        "redis.log(9, 'x')",
    ] {
        assert!(c.cmd(&["EVAL", script, "0"]).is_err(), "{script}");
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let log = std::fs::read_to_string(server.dir.join("kividb.log")).unwrap_or_default();
        if log.contains("from a script 7") {
            assert!(!log.contains("not at notice"), "{log}");
            break;
        }
        assert!(Instant::now() < deadline, "not in the log: {log}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `SCRIPT KILL` does not stop a script that has written: half its writes
/// would stay. It is answered UNKILLABLE, as in Redis, and the script runs
/// on; it was answered OK and ran on all the same (#129).
#[cfg(feature = "lua")]
#[test]
fn a_script_that_has_written_is_unkillable() {
    let server = Server::start(&[]);
    let port = server.port;
    let mut c = server.conn();
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "200"]).ok());

    std::thread::spawn(move || {
        let mut r = Conn::connect(port);
        r.cmd(&["EVAL", "redis.call('SET', 'w', '1') while true do end", "0"])
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let reply = c.cmd(&["GET", "w"]);
        if reply.is_err() && reply.s().starts_with("BUSY") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the script never got busy: {reply:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let reply = c.cmd(&["SCRIPT", "KILL"]);
    assert!(
        reply.is_err() && reply.s().starts_with("UNKILLABLE"),
        "{reply:?}"
    );
    // It runs on: the server is still busy with it.
    let reply = c.cmd(&["PING"]);
    assert!(reply.is_err() && reply.s().starts_with("BUSY"), "{reply:?}");
}

/// While a script runs, other clients wait for it; once it has overrun
/// `lua-time-limit` they are told BUSY — and SCRIPT KILL still gets through
/// to stop it. (A process of its own: the script engine, and its time limit,
/// are shared by every server in a process.)
#[cfg(feature = "lua")]
#[test]
fn a_script_past_its_time_limit_is_busy_and_can_be_killed() {
    let server = Server::start(&[]);
    let port = server.port;
    let mut c = server.conn();
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "300"]).ok());
    assert!(c.cmd(&["SET", "k", "v"]).ok());

    let runner = std::thread::spawn(move || {
        let mut r = Conn::connect(port);
        r.cmd(&["EVAL", "while true do end", "0"])
    });
    std::thread::sleep(Duration::from_millis(100));

    // Sent while the script is within its limit: it waits, and is refused
    // only when the limit has passed.
    let started = Instant::now();
    let reply = c.cmd(&["GET", "k"]);
    assert!(reply.is_err() && reply.s().starts_with("BUSY"), "{reply:?}");
    assert!(
        started.elapsed() >= Duration::from_millis(100),
        "refused after {:?}: it did not wait",
        started.elapsed()
    );
    // From here on, at once.
    let reply = c.cmd(&["SET", "k", "other"]);
    assert!(reply.is_err() && reply.s().starts_with("BUSY"), "{reply:?}");

    assert!(c.cmd(&["SCRIPT", "KILL"]).ok());
    assert!(runner.join().unwrap().is_err());
    // And the server is its usual self again.
    assert_eq!(c.cmd(&["GET", "k"]).s(), "v");
    // A script that finishes in time holds nobody up for long, and nobody
    // is told BUSY.
    let reply = c.cmd(&["EVAL", "return redis.call('GET', KEYS[1])", "1", "k"]);
    assert_eq!(reply.s(), "v");
}

// ── The AOF off: no file made, and none needed (#47) ─────────────────────────

/// Start a server in `dir`, prepared by the test, and wait for it to listen.
/// One that exits instead fails the test with what it said.
fn start_in(dir: &Path, extra: &[&str]) -> Server {
    let port = free_port();
    let mut child = kividb(dir, port, extra)
        .stderr(Stdio::piped())
        .spawn()
        .expect("could not start kividb");
    let mut stderr = child.stderr.take().unwrap();
    let said = std::thread::spawn(move || {
        let mut said = String::new();
        let _ = stderr.read_to_string(&mut said);
        said
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        if let Some(status) = child.try_wait().unwrap() {
            panic!(
                "kividb exited ({status}) instead of starting: {}",
                said.join().unwrap()
            );
        }
        assert!(Instant::now() < deadline, "kividb never listened on {port}");
        std::thread::sleep(Duration::from_millis(50));
    }
    Server {
        port,
        dir: dir.to_path_buf(),
        child,
    }
}

/// Make `dir` read-only, or writable again. A no-op off unix, and for root,
/// which writes anyway: the tests that need a failure also put a directory
/// where the log would go.
fn set_read_only(dir: &Path, read_only: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if read_only { 0o555 } else { 0o755 };
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = (dir, read_only);
}

/// With `appendonly no`, a server makes no `appendonly.aof`, and starts in a
/// data directory it cannot write to: the wrong owner, a full disk, a
/// hardened systemd unit. Every start used to create the log, and one that
/// could not stopped the server.
#[test]
fn the_aof_off_makes_no_log_and_starts_in_a_read_only_directory() {
    let dir = tempfile::tempdir().unwrap().keep();
    set_read_only(&dir, true);
    let server = start_in(&dir, &[]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    assert_eq!(c.cmd(&["GET", "k"]).s(), "v");
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "appendonly"]).strings(),
        ["appendonly", "no"]
    );
    set_read_only(&dir, false);
    assert!(
        !dir.join("appendonly.aof").exists(),
        "appendonly.aof was made with the AOF off"
    );
}

/// The AOF turned on with `CONFIG SET` makes its log then, and keeps what
/// was written before and after across a restart that loads it.
#[test]
fn the_aof_turned_on_at_runtime_keeps_the_writes_across_a_restart() {
    let mut server = Server::start(&[]);
    let aof = server.dir.join("appendonly.aof");
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "before", "1"]).ok());
    assert!(!aof.exists(), "appendonly.aof was made with the AOF off");
    assert!(c.cmd(&["CONFIG", "SET", "appendonly", "yes"]).ok());
    assert!(aof.exists(), "CONFIG SET appendonly yes made no log");
    assert!(c.cmd(&["SET", "after", "2"]).ok());
    drop(c);
    // Killed: what is kept is what the log and the snapshot hold.
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let mut c = restart_with_aof(&mut server);
    assert_eq!(c.cmd(&["GET", "before"]).s(), "1");
    assert_eq!(c.cmd(&["GET", "after"]).s(), "2");
}

/// Turned on where its log cannot be made, the AOF is an error reply, as in
/// Redis, not an exit: it stays off, the server goes on serving, and it can
/// be turned on once the log can be made.
#[test]
fn the_aof_turned_on_where_no_log_can_be_made_is_an_error_not_an_exit() {
    let dir = tempfile::tempdir().unwrap().keep();
    // A directory where the log would go fails the open for root too.
    let blocker = dir.join("appendonly.aof");
    std::fs::create_dir(&blocker).unwrap();
    set_read_only(&dir, true);
    let server = start_in(&dir, &[]);
    let mut c = server.conn();
    let reply = c.cmd(&["CONFIG", "SET", "appendonly", "yes"]);
    assert!(
        reply.is_err() && reply.s().contains("Unable to turn on AOF"),
        "{reply:?}"
    );
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "appendonly"]).strings(),
        ["appendonly", "no"]
    );
    assert!(c.cmd(&["SET", "k", "v"]).ok());
    assert_eq!(c.cmd(&["GET", "k"]).s(), "v");

    set_read_only(&dir, false);
    std::fs::remove_dir(&blocker).unwrap();
    assert!(c.cmd(&["CONFIG", "SET", "appendonly", "yes"]).ok());
    assert!(c.cmd(&["SET", "logged", "1"]).ok());
    let log = std::fs::read(&blocker).unwrap();
    assert!(
        log.windows(6).any(|w| w == b"logged"),
        "the write after turning the AOF on is not in the log"
    );
}

/// Started with the AOF on and a log it cannot open, the server still
/// exits, before it serves: it would take writes and keep none of them. The
/// log is set up before the writer's thread is spawned now, not in it.
#[cfg(unix)]
#[test]
fn the_aof_on_with_a_log_that_cannot_be_opened_still_exits() {
    let dir = tempfile::tempdir().unwrap().keep();
    // A link into a directory that is not there: to recovery there is no
    // log, and none can be made through it, for root too.
    std::os::unix::fs::symlink(
        dir.join("missing").join("appendonly.aof"),
        dir.join("appendonly.aof"),
    )
    .unwrap();
    let output = std::fs::File::create(dir.join("server.log")).unwrap();
    let port = free_port();
    let mut child = kividb(&dir, port, &["--aof"])
        .stdout(output.try_clone().unwrap())
        .stderr(output)
        .spawn()
        .expect("could not start kividb");
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("kividb went on with a log it cannot open");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let said = std::fs::read_to_string(dir.join("server.log")).unwrap();
    assert!(!status.success(), "{status}: {said}");
    assert!(
        said.contains("appendonly.aof cannot be opened for appending"),
        "{said}"
    );
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_err(),
        "something listens on {port}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A backup into the data directory would share its files' prefix with the
/// server's own, and `BACKUP CLEANUP` would delete `appendonly.aof.prev` with
/// them. It is refused.
#[test]
fn a_backup_into_the_data_directory_is_refused() {
    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::write(dir.join("kividb.conf"), "backupdirname .\n").unwrap();
    let server = start_in(&dir, &[]);
    let mut c = server.conn();
    let reply = c.cmd(&["BACKUP", "START"]);
    assert!(
        matches!(&reply, V::Err(e) if e.contains("is the data directory")),
        "{reply:?}"
    );
}

/// Every file of `dir` and what it holds.
fn directory(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(entry.path()).unwrap_or_default())
        })
        .collect();
    files.sort();
    files
}

/// Whether a server started in `dir` with `args` exited with an error within
/// 30 s (one that starts is stopped), and what it logged.
fn fails_to_start(dir: &Path, args: &[&str]) -> (bool, String) {
    let mut child = kividb(dir, free_port(), args)
        .stderr(Stdio::piped())
        .spawn()
        .expect("could not run kividb");
    let deadline = Instant::now() + Duration::from_secs(30);
    let failed = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break !status.success();
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    let _ = child.stderr.take().unwrap().read_to_string(&mut stderr);
    (failed, stderr)
}

/// A preload target that is not a whole snapshot is fatal, and the data
/// directory is left exactly as it was: the same files, holding the same
/// bytes (#444).
///
/// A Dragonfly snapshot in Dragonfly's own format (a summary with no keys,
/// and a file for each shard) started the server empty: "preload-file: 0
/// keys from the base snapshot". Its files are refused by name (`.dfs`),
/// from every Dragonfly version; renamed, by the fields Dragonfly 1.32 and
/// later write in them, and a summary from before 1.32 as a Dragonfly file
/// with no keys. The fixtures are from Dragonfly 2.1, 1.31 and 1.15. A cut
/// file, one with a byte changed, and a KiviDB snapshot cut short loaded as
/// far as they went.
#[test]
fn a_preload_file_that_is_not_a_whole_snapshot_is_fatal() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let fixture = |name: &str| std::fs::read(fixtures.join(name)).unwrap();
    let source = Server::start(&[]);
    let mut c = source.conn();
    for i in 0..50 {
        c.cmd(&["SET", &format!("key:{i}"), &"v".repeat(100)]);
    }
    assert!(c.cmd(&["SAVE"]).ok());
    let kdb = std::fs::read(source.dir.join("dump.kdb")).unwrap();
    let rdb = fixture("redis-8.10.rdb");
    let mut flipped = rdb.clone();
    let at = flipped.windows(5).position(|w| w == b"hello").unwrap();
    flipped[at] = b'j';

    // Each target, and what the refusal says.
    let targets: Vec<(&str, Vec<u8>, &str)> = vec![
        // As Dragonfly names them.
        (
            "dump-2026-11-06T01:48:42-summary.dfs",
            fixture("dragonfly-2.1-summary.dfs"),
            "Dragonfly",
        ),
        (
            "dump-2026-11-06T01:48:42-0000.dfs",
            fixture("dragonfly-2.1-0000.dfs"),
            "Dragonfly",
        ),
        (
            "dump-2026-11-06T01:48:17-summary.dfs",
            fixture("dragonfly-1.31-summary.dfs"),
            "Dragonfly",
        ),
        (
            "dump-2026-11-06T01:48:17-0000.DFS",
            fixture("dragonfly-1.31-0000.dfs"),
            "Dragonfly",
        ),
        (
            "dump-2026-11-06T01:47:48-summary.dfs",
            fixture("dragonfly-1.15-summary.dfs"),
            "Dragonfly",
        ),
        // Renamed: by what is in them.
        (
            "summary-2.1.rdb",
            fixture("dragonfly-2.1-summary.dfs"),
            "Dragonfly",
        ),
        (
            "shard-2.1.rdb",
            fixture("dragonfly-2.1-0000.dfs"),
            "Dragonfly",
        ),
        (
            "summary-1.31.rdb",
            fixture("dragonfly-1.31-summary.dfs"),
            "Dragonfly",
        ),
        (
            "summary-1.15.rdb",
            fixture("dragonfly-1.15-summary.dfs"),
            "could not be loaded",
        ),
        ("empty", Vec::new(), "could not be loaded"),
        ("cut.rdb", rdb[..rdb.len() - 8].to_vec(), "checksum"),
        ("damaged.rdb", flipped, "rdbchecksum no"),
        (
            "cut.kdb",
            kdb[..kdb.len() / 2].to_vec(),
            "could not be loaded",
        ),
        ("header.kdb", kdb[..12].to_vec(), "cut short"),
    ];
    // The data directory holds a dump of its own and the lock file a server
    // makes, all of which must stay as they are.
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(data.join("dump.rdb"), b"REDIS0011\xFF\0\0\0\0\0\0\0\0").unwrap();
    std::fs::write(data.join("kividb.lock"), b"").unwrap();
    let before = directory(&data);
    for (name, bytes, says) in targets {
        let file = dir.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        let target = format!("rdb:{}", file.display());
        let (failed, stderr) = fails_to_start(&data, &["--preload-file", &target]);
        assert!(failed, "{name} must not start: {stderr}");
        assert!(stderr.contains("could not be loaded"), "{name}: {stderr}");
        assert!(stderr.contains(says), "{name}: {stderr}");
        assert!(
            directory(&data) == before,
            "{name} changed the data directory"
        );
    }

    // A Dragonfly shard's file as `dump.rdb` does not start the server on
    // that shard's keys either.
    std::fs::write(data.join("dump.rdb"), fixture("dragonfly-2.1-0000.dfs")).unwrap();
    let before = directory(&data);
    let (failed, stderr) = fails_to_start(&data, &[]);
    assert!(failed, "{stderr}");
    assert!(stderr.contains("Dragonfly"), "{stderr}");
    assert!(
        directory(&data) == before,
        "dump.rdb changed the data directory"
    );
}

/// `rdbchecksum no` skips the check of an RDB file's checksum as it is
/// loaded, as in Redis, so that a file whose only fault is its checksum can
/// still be loaded on purpose (#444).
#[test]
fn rdbchecksum_no_loads_a_file_whose_checksum_is_wrong() {
    let mut damaged =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/redis-8.10.rdb"))
            .unwrap();
    let at = damaged.windows(5).position(|w| w == b"hello").unwrap();
    damaged[at] = b'j';
    let dir = tempfile::tempdir().unwrap().keep();
    let file = dir.join("damaged.rdb");
    std::fs::write(&file, damaged).unwrap();
    std::fs::write(dir.join("kividb.conf"), "rdbchecksum no\n").unwrap();
    let port = free_port();
    let target = format!("rdb:{}", file.display());
    let child = kividb(&dir, port, &["--preload-file", &target])
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb");
    let server = Server { port, dir, child };
    let mut c = server.conn();
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 9);
    let reply = c.cmd(&["CONFIG", "GET", "rdbchecksum"]);
    assert_eq!(reply.arr()[1].s(), "no");
}

// ── The empty key (#441) ─────────────────────────────────────────────────────
//
// Redis allows the empty key. In a snapshot it was written with the key
// length that ends a database, and the next start failed: "dump.kdb cannot
// be loaded: failed to fill whole buffer".

/// Stop `server` with no warning and start another in its directory, as
/// `extra` says. One that does not start fails the test with what it said.
fn killed_and_started_again(server: &mut Server, extra: &[&str]) -> Server {
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    start_in(&server.dir, extra)
}

/// The empty key of each kind of value, and empty members and fields.
fn write_empty_keys(c: &mut Conn) {
    assert!(c.cmd(&["SET", "", "x", "EX", "100000"]).ok());
    assert_eq!(c.cmd(&["HSET", "hash", "", "v"]).i(), 1);
    assert_eq!(c.cmd(&["SADD", "set", ""]).i(), 1);
    assert_eq!(c.cmd(&["ZADD", "zset", "1.5", ""]).i(), 1);
    assert_eq!(c.cmd(&["RPUSH", "list", "", "e"]).i(), 2);
    assert!(c.cmd(&["SELECT", "1"]).ok());
    assert_eq!(c.cmd(&["HSET", "", "", "in-1"]).i(), 1);
    assert_eq!(c.cmd(&["EXPIRE", "", "200000"]).i(), 1);
    assert!(c.cmd(&["SET", "after", "1"]).ok());
    assert!(c.cmd(&["SELECT", "0"]).ok());
}

fn assert_empty_keys(c: &mut Conn) {
    assert_eq!(c.cmd(&["GET", ""]).s(), "x");
    let ttl = c.cmd(&["TTL", ""]).i();
    assert!((1..=100000).contains(&ttl), "TTL of the empty key: {ttl}");
    assert_eq!(c.cmd(&["HGET", "hash", ""]).s(), "v");
    assert_eq!(c.cmd(&["SISMEMBER", "set", ""]).i(), 1);
    assert_eq!(c.cmd(&["ZSCORE", "zset", ""]).s(), "1.5");
    assert_eq!(c.cmd(&["LRANGE", "list", "0", "-1"]).strings(), ["", "e"]);
    assert!(c.cmd(&["SELECT", "1"]).ok());
    assert_eq!(c.cmd(&["HGET", "", ""]).s(), "in-1");
    let ttl = c.cmd(&["TTL", ""]).i();
    assert!(
        (100001..=200000).contains(&ttl),
        "TTL of the empty key in database 1: {ttl}"
    );
    assert_eq!(c.cmd(&["GET", "after"]).s(), "1");
    assert!(c.cmd(&["SELECT", "0"]).ok());
}

#[test]
fn the_empty_key_survives_a_save_and_a_restart() {
    let mut server = Server::start(&[]);
    let mut c = server.conn();
    write_empty_keys(&mut c);
    assert!(c.cmd(&["SAVE"]).ok());
    drop(c);
    // Written under the stand-in length: the stand-in, the string tag, a
    // length of 1 and the value. The server also reads 1.2.0's layout, so
    // a restart alone would not show the writer had gone back to it.
    let dump = std::fs::read(server.dir.join("dump.kdb")).unwrap();
    let entry = [0xFF, 0xFF, 0xFF, 0xFF, 1, 1, 0, 0, 0, b'x'];
    assert!(
        dump.windows(entry.len()).any(|w| w == entry),
        "the empty key is not under the stand-in length"
    );
    let restarted = killed_and_started_again(&mut server, &[]);
    let mut c = restarted.conn();
    assert_empty_keys(&mut c);
    // And the image the restarted server writes loads again.
    assert!(c.cmd(&["SAVE"]).ok());
    drop(c);
    let mut restarted = restarted;
    let again = killed_and_started_again(&mut restarted, &[]);
    assert_empty_keys(&mut again.conn());
}

/// With the AOF on, a `SAVE` is a checkpoint: the snapshot it writes is
/// where the next start begins, and the log after it is replayed on top.
#[test]
fn the_empty_key_survives_an_aof_checkpoint_and_a_restart() {
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    write_empty_keys(&mut c);
    assert!(c.cmd(&["SAVE"]).ok());
    assert!(c.cmd(&["SELECT", "2"]).ok());
    assert!(c.cmd(&["SET", "", "in-the-log"]).ok());
    drop(c);
    std::thread::sleep(Duration::from_millis(1500));
    let restarted = killed_and_started_again(&mut server, &["--aof"]);
    let mut c = restarted.conn();
    assert_empty_keys(&mut c);
    assert!(c.cmd(&["SELECT", "2"]).ok());
    assert_eq!(c.cmd(&["GET", ""]).s(), "in-the-log");
}

/// `MIGRATE` of the empty key, a hash with an empty field, named after
/// `KEYS`, to another server.
#[test]
fn the_empty_key_can_be_migrated() {
    let from = Server::start(&[]);
    let to = Server::start(&[]);
    let mut c = from.conn();
    assert_eq!(c.cmd(&["HSET", "", "", "v"]).i(), 1);
    let port = to.port.to_string();
    let reply = c.cmd(&["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS", ""]);
    assert!(reply.ok(), "MIGRATE: {reply:?}");
    assert_eq!(c.cmd(&["EXISTS", ""]).i(), 0);
    assert_eq!(to.conn().cmd(&["HGET", "", ""]).s(), "v");

    // Without `KEYS`, the empty key argument is the empty key, as in Redis:
    // it was a syntax error (#458). `KEYS` and nothing after it moves
    // nothing.
    assert!(c.cmd(&["SET", "", "plain"]).ok());
    let reply = c.cmd(&["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "REPLACE"]);
    assert!(reply.ok(), "MIGRATE: {reply:?}");
    assert_eq!(c.cmd(&["EXISTS", ""]).i(), 0);
    assert_eq!(to.conn().cmd(&["GET", ""]).s(), "plain");
    let reply = c.cmd(&["MIGRATE", "127.0.0.1", &port, "", "0", "5000"]);
    assert_eq!(reply.s(), "NOKEY");
    let reply = c.cmd(&["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"]);
    assert_eq!(reply.s(), "NOKEY");
}

// ── MIGRATE's connections ─────────────────────────────────────────────────────
//
// MIGRATE keeps its connection to a target for the next call, as Redis does,
// rather than dialling one per call and leaving a socket in TIME_WAIT per
// call on the source (#726).

/// The connections `server` has accepted so far.
fn connections_received(c: &mut Conn) -> i64 {
    let info = c.cmd(&["INFO", "stats"]);
    info.s()
        .lines()
        .find_map(|l| l.strip_prefix("total_connections_received:"))
        .expect("total_connections_received")
        .trim()
        .parse()
        .unwrap()
}

/// `MIGRATE` of `key` from `c` to the server on `port`, with `extra` after
/// the timeout.
fn migrate(c: &mut Conn, port: &str, key: &str, db: &str, extra: &[&str]) -> V {
    let mut args = vec!["MIGRATE", "127.0.0.1", port, key, db, "5000"];
    args.extend_from_slice(extra);
    c.cmd(&args)
}

/// Two thousand `MIGRATE`s of one key each to one target go over one
/// connection: they each opened one. Going from one database to another
/// selects the other on it, and every key lands where it was sent.
#[test]
fn many_migrates_to_one_target_go_over_one_connection() {
    let from = Server::start(&[]);
    let to = Server::start(&[]);
    let mut c = from.conn();
    let mut t = to.conn();
    let port = to.port.to_string();
    let before = connections_received(&mut t);
    for i in 0..2000 {
        let key = format!("k{i}");
        assert!(c.cmd(&["SET", &key, "v"]).ok());
        let reply = migrate(&mut c, &port, &key, "0", &[]);
        assert!(reply.ok(), "MIGRATE {key}: {reply:?}");
    }
    let opened = connections_received(&mut t) - before;
    assert!(opened <= 3, "{opened} connections for 2000 MIGRATEs");
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 0);
    assert_eq!(t.cmd(&["DBSIZE"]).i(), 2000);

    // Database 3, then 0 again, on the same connection.
    for (key, db) in [("in3", "3"), ("also3", "3"), ("in0", "0")] {
        assert!(c.cmd(&["SET", key, db]).ok());
        let reply = migrate(&mut c, &port, key, db, &[]);
        assert!(reply.ok(), "MIGRATE {key}: {reply:?}");
    }
    assert_eq!(connections_received(&mut t) - before, opened);
    assert_eq!(t.cmd(&["GET", "in0"]).s(), "0");
    assert!(t.cmd(&["SELECT", "3"]).ok());
    assert_eq!(t.cmd(&["GET", "in3"]).s(), "3");
    assert_eq!(t.cmd(&["GET", "also3"]).s(), "3");
    assert_eq!(t.cmd(&["DBSIZE"]).i(), 2);
}

/// A kept connection the target has closed since (`CLIENT KILL`) is not
/// used: the next `MIGRATE` dials a new one, and goes through.
#[test]
fn a_migrate_after_the_target_killed_its_connection_goes_through() {
    let from = Server::start(&[]);
    let to = Server::start(&[]);
    let mut c = from.conn();
    let mut t = to.conn();
    let port = to.port.to_string();
    assert!(c.cmd(&["SET", "first", "1"]).ok());
    assert!(migrate(&mut c, &port, "first", "0", &[]).ok());
    let killed = t.cmd(&["CLIENT", "KILL", "TYPE", "normal", "SKIPME", "yes"]);
    assert!(killed.i() >= 1, "the MIGRATE connection: {killed:?}");
    std::thread::sleep(Duration::from_millis(100));
    let before = connections_received(&mut t);
    assert!(c.cmd(&["SET", "second", "2"]).ok());
    let reply = migrate(&mut c, &port, "second", "0", &[]);
    assert!(reply.ok(), "MIGRATE: {reply:?}");
    assert_eq!(connections_received(&mut t) - before, 1);
    assert_eq!(t.cmd(&["GET", "second"]).s(), "2");
    assert_eq!(c.cmd(&["EXISTS", "second"]).i(), 0);
}

/// A connection is kept for the `AUTH` or `AUTH2` it was opened with: other
/// credentials open another. A wrong password fails the call, and keeps
/// the key here.
#[test]
fn migrate_keeps_a_connection_per_login() {
    let from = Server::start(&[]);
    let to = Server::start(&[]);
    let mut c = from.conn();
    let mut t = to.conn();
    assert!(t.cmd(&["CONFIG", "SET", "requirepass", "pw"]).ok());
    assert!(t.cmd(&["AUTH", "pw"]).ok());
    let port = to.port.to_string();
    let before = connections_received(&mut t);
    let opened = |t: &mut Conn| connections_received(t) - before;

    for key in ["a", "b"] {
        assert!(c.cmd(&["SET", key, "v"]).ok());
        let reply = migrate(&mut c, &port, key, "0", &["AUTH", "pw"]);
        assert!(reply.ok(), "MIGRATE {key}: {reply:?}");
    }
    assert_eq!(opened(&mut t), 1);
    for key in ["c", "d"] {
        assert!(c.cmd(&["SET", key, "v"]).ok());
        let reply = migrate(&mut c, &port, key, "0", &["AUTH2", "default", "pw"]);
        assert!(reply.ok(), "MIGRATE {key}: {reply:?}");
    }
    assert_eq!(opened(&mut t), 2);

    assert!(c.cmd(&["SET", "e", "v"]).ok());
    let reply = migrate(&mut c, &port, "e", "0", &["AUTH", "wrong"]);
    assert!(
        reply.is_err() && reply.s().contains("AUTH"),
        "MIGRATE: {reply:?}"
    );
    assert_eq!(c.cmd(&["GET", "e"]).s(), "v");
    assert_eq!(opened(&mut t), 3);
    // Without credentials: refused by the target, on a new connection.
    let reply = migrate(&mut c, &port, "e", "0", &[]);
    assert!(reply.is_err(), "MIGRATE: {reply:?}");
    assert_eq!(c.cmd(&["GET", "e"]).s(), "v");
    assert_eq!(opened(&mut t), 4);
    // The first login's connection is still kept.
    let reply = migrate(&mut c, &port, "e", "0", &["AUTH", "pw"]);
    assert!(reply.ok(), "MIGRATE: {reply:?}");
    assert_eq!(opened(&mut t), 4);
    assert_eq!(t.cmd(&["DBSIZE"]).i(), 5);
}

/// A `RESTORE` refused by the target (`BUSYKEY`, without `REPLACE`) fails
/// the call and keeps the key here, as before. Its reply was whole, so the
/// connection is kept, and the next call goes over it.
#[test]
fn a_migrate_whose_restore_fails_keeps_its_key() {
    let from = Server::start(&[]);
    let to = Server::start(&[]);
    let mut c = from.conn();
    let mut t = to.conn();
    let port = to.port.to_string();
    assert!(t.cmd(&["SET", "busy", "there"]).ok());
    assert!(c.cmd(&["SET", "busy", "here"]).ok());
    assert!(c.cmd(&["SET", "free", "here"]).ok());
    let before = connections_received(&mut t);

    let reply = migrate(&mut c, &port, "busy", "0", &[]);
    assert!(
        reply.is_err() && reply.s().contains("BUSYKEY"),
        "MIGRATE: {reply:?}"
    );
    assert_eq!(c.cmd(&["GET", "busy"]).s(), "here");
    assert_eq!(t.cmd(&["GET", "busy"]).s(), "there");

    let reply = migrate(&mut c, &port, "free", "0", &[]);
    assert!(reply.ok(), "MIGRATE: {reply:?}");
    let reply = migrate(&mut c, &port, "busy", "0", &["REPLACE"]);
    assert!(reply.ok(), "MIGRATE: {reply:?}");
    assert_eq!(t.cmd(&["GET", "busy"]).s(), "here");
    assert_eq!(c.cmd(&["EXISTS", "busy", "free"]).i(), 0);
    assert_eq!(connections_received(&mut t) - before, 1);
}

/// A `dump.kdb` as 1.2.0 wrote it, with the empty key under the length that
/// ends a database: `databases` databases, the empty key in `at`, and every
/// key with a time to live.
fn dump_1_2_0(databases: usize, at: usize) -> Vec<u8> {
    use kividb::shared_bytes::SharedBytes;
    use kividb::types::KiviDBValue;
    let string = |v: &str| KiviDBValue::String(SharedBytes::from(v.as_bytes()));
    let far = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
        + 100_000_000;
    let mut image = Vec::new();
    kividb::snapshot::write_kdb_header(&mut image, databases as u32).unwrap();
    let mut expiries = Vec::new();
    for db in 0..databases {
        let mut keys = Vec::new();
        let before = format!("before-{db}");
        kividb::snapshot::write_kdb_entry(&mut image, &before, string("1").view()).unwrap();
        keys.push(before);
        if db == at {
            image.extend(0u32.to_le_bytes());
            kividb::snapshot::write_kdb_value(&mut image, string("x").view()).unwrap();
            keys.push(String::new());
        }
        let after = format!("after-{db}");
        kividb::snapshot::write_kdb_entry(&mut image, &after, string("2").view()).unwrap();
        keys.push(after);
        kividb::snapshot::write_kdb_db_end(&mut image).unwrap();
        expiries.push(keys);
    }
    // The expiry section, as `write_kdb_expiry_maps` lays it out.
    image.extend(b"KIVIEX1\0");
    image.extend((databases as u32).to_le_bytes());
    for keys in expiries {
        image.extend((keys.len() as u32).to_le_bytes());
        for key in keys {
            image.extend((key.len() as u32).to_le_bytes());
            image.extend(key.as_bytes());
            image.extend(far.to_le_bytes());
        }
    }
    image
}

/// 1.2.0 wrote the empty key with the length that ends a database. With it
/// in the first of 16 databases neither 1.2.0 nor 1.2.1 started; with it in
/// the only database, both started without the keys after it and without
/// any time to live. Each such file now loads whole.
#[test]
fn a_1_2_0_dump_with_the_empty_key_loads_whole() {
    for (databases, at) in [(16, 0), (16, 7), (16, 15), (1, 0)] {
        let dir = tempfile::tempdir().unwrap().keep();
        std::fs::write(dir.join("dump.kdb"), dump_1_2_0(databases, at)).unwrap();
        let databases_arg = databases.to_string();
        let server = start_in(&dir, &["--databases", &databases_arg]);
        let mut c = server.conn();
        for db in 0..databases {
            assert!(c.cmd(&["SELECT", &db.to_string()]).ok());
            let mut keys = vec![format!("before-{db}"), format!("after-{db}")];
            if db == at {
                assert_eq!(
                    c.cmd(&["GET", ""]).s(),
                    "x",
                    "{databases} databases, at {at}"
                );
                keys.push(String::new());
            }
            assert_eq!(c.cmd(&["DBSIZE"]).i(), keys.len() as i64, "database {db}");
            for key in keys {
                let ttl = c.cmd(&["TTL", &key]).i();
                assert!(
                    ttl > 99_000,
                    "{databases} databases, at {at}: TTL of {key:?} in {db}: {ttl}"
                );
            }
        }
    }
}

/// An `appendonly.aof` that opens with a KDB preamble, as earlier releases
/// wrote them, with the empty key in the preamble.
#[test]
fn the_empty_key_in_an_aof_preamble_loads() {
    use kividb::shared_bytes::SharedBytes;
    use kividb::types::KiviDBValue;
    let string = |v: &str| KiviDBValue::String(SharedBytes::from(v.as_bytes()));
    let db0 = std::collections::HashMap::from([
        (String::new(), string("x")),
        ("k".to_string(), string("1")),
    ]);
    let mut image = Vec::new();
    kividb::snapshot::write_kdb_image(&mut image, &[db0], None).unwrap();
    let mut log = b"KIVIAOF1".to_vec();
    log.push(1); // a preamble follows
    log.extend((image.len() as u64).to_le_bytes());
    log.extend(&image);
    log.extend(record(&["SET", "tail", "2"]));
    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::write(dir.join("appendonly.aof"), &log).unwrap();
    let server = start_in(&dir, &["--aof"]);
    let mut c = server.conn();
    assert_eq!(c.cmd(&["GET", ""]).s(), "x");
    assert_eq!(c.cmd(&["GET", "k"]).s(), "1");
    assert_eq!(c.cmd(&["GET", "tail"]).s(), "2");
}

/// A `SELECT` changes no data: a script that has only selected a database
/// can still be killed, as in Redis (#424). Its `SELECT` used to count as a
/// write, and `SCRIPT KILL` was answered UNKILLABLE.
#[cfg(feature = "lua")]
#[test]
fn a_script_that_has_only_selected_a_database_can_be_killed() {
    let server = Server::start(&[]);
    let port = server.port;
    let mut c = server.conn();
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "200"]).ok());

    let runner = std::thread::spawn(move || {
        let mut r = Conn::connect(port);
        r.cmd(&["EVAL", "redis.call('SELECT', 1) while true do end", "0"])
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let reply = c.cmd(&["PING"]);
        if reply.is_err() && reply.s().starts_with("BUSY") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the script never got busy: {reply:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let reply = c.cmd(&["SCRIPT", "KILL"]);
    assert!(reply.ok(), "{reply:?}");
    assert!(runner.join().unwrap().is_err());
    assert_eq!(c.cmd(&["PING"]).s(), "PONG");
}

/// What a script may do with `SELECT`, as Redis 8.10.2 lets it: a read-only
/// script may select another database (#424), and on a cluster node no
/// script may select one other than 0, as no client may (#428).
#[cfg(feature = "lua")]
#[test]
fn scripts_select_databases_as_redis_lets_them() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["SELECT", "1"]).ok());
    assert!(c.cmd(&["SET", "x", "one"]).ok());
    assert!(c.cmd(&["SELECT", "0"]).ok());
    let read = "redis.call('SELECT', 1) return redis.call('GET', 'x')";
    assert_eq!(c.cmd(&["EVAL_RO", read, "0"]).s(), "one");
    let no_writes = format!("#!lua flags=no-writes\n{read}");
    assert_eq!(c.cmd(&["EVAL", &no_writes, "0"]).s(), "one");

    let node = Server::start(&["--cluster-enabled", "yes"]);
    let mut n = node.conn();
    let reply = n.cmd(&["EVAL", "return redis.call('SELECT', 3)", "0"]);
    assert!(
        reply.is_err()
            && reply
                .s()
                .starts_with("ERR SELECT is not allowed in cluster mode"),
        "{reply:?}"
    );
    assert!(n.cmd(&["EVAL", "return redis.call('SELECT', 0)", "0"]).ok());
}

/// A read-only replica loads and flushes scripts, as Redis does: its script
/// cache is its own, and a client loads a script there before it runs it by
/// its SHA (#527). What changes data is still refused.
#[cfg(feature = "lua")]
#[test]
fn a_read_only_replica_loads_and_flushes_scripts() {
    let master = Server::start(&[]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut r = replica.conn();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !r
        .cmd(&["INFO", "replication"])
        .s()
        .contains("master_link_status:up")
    {
        assert!(Instant::now() < deadline, "the replica never linked up");
        std::thread::sleep(Duration::from_millis(50));
    }

    let sha = r.cmd(&["SCRIPT", "LOAD", "return 1"]).s().to_string();
    assert_eq!(sha.len(), 40, "{sha}");
    assert_eq!(r.cmd(&["EVALSHA", &sha, "0"]).i(), 1);
    assert!(r.cmd(&["SCRIPT", "FLUSH"]).ok());
    let reply = r.cmd(&["EVALSHA", &sha, "0"]);
    assert!(
        reply.is_err() && reply.s().starts_with("NOSCRIPT"),
        "{reply:?}"
    );
    for refused in [&["FUNCTION", "FLUSH"][..], &["SET", "k", "v"]] {
        let reply = r.cmd(refused);
        assert!(
            reply.is_err() && reply.s().starts_with("READONLY"),
            "{refused:?}: {reply:?}"
        );
    }
}

// ── WAITAOF's local count ────────────────────────────────────────────────────
//
// `WAITAOF numlocal ...` answers 1 for this node once every write made
// before it is in the AOF and synced: a sync covers what is in the file
// when it reads the count, not what is still queued. Each test holds the
// writer at a failpoint while a record is queued and not yet in the file,
// and looks at the file while WAITAOF answers.

/// The I/O models a test runs under: both connection loops answer WAITAOF.
fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    }
}

fn kividb_with_io(dir: &Path, port: u16, io: &str, extra: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kividb"));
    cmd.current_dir(dir)
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--io-model",
            io,
            "--threads",
            "4",
            "--aof",
        ])
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn start_with_failpoints(io: &str, failpoints: &str) -> Server {
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let child = kividb_with_io(&dir, port, io, &[])
        .env("KIVIDB_TEST_FAILPOINTS", failpoints)
        .spawn()
        .expect("could not start kividb");
    let server = Server { port, dir, child };
    assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
    server
}

/// `WAITAOF 1 0 <timeout_ms>`: (local, replicas).
fn waitaof(c: &mut Conn, timeout_ms: u64) -> (i64, i64) {
    let reply = c.cmd(&["WAITAOF", "1", "0", &timeout_ms.to_string()]);
    (reply.arr()[0].i(), reply.arr()[1].i())
}

fn wait_for_path(path: &Path, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !path.exists() {
        assert!(Instant::now() < deadline, "{what} was never reached");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn aof_holds(server: &Server, needle: &str) -> bool {
    let log = std::fs::read(server.dir.join("appendonly.aof")).unwrap_or_default();
    log.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// Lets every failpoint go as it is reached, until dropped.
struct LetGo {
    done: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl LetGo {
    fn start(dir: &Path) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let thread = {
            let (dir, done) = (dir.to_path_buf(), done.clone());
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                        if entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with("failpoint.")
                        {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        LetGo {
            done,
            thread: Some(thread),
        }
    }
}

impl Drop for LetGo {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A write queued while the second's sync is between its drain of the
/// queue and its sync is not in what that sync makes durable: WAITAOF does
/// not count it until it is in the file and synced.
#[test]
fn waitaof_counts_a_write_queued_during_a_sync_only_once_it_is_in_the_file() {
    for &io in io_models() {
        let server = start_with_failpoints(io, "aof-fsync-start,aof-fsync-drained,aof-fsync-done");
        let mut c = server.conn();
        // Replies do not wait for the file: nothing but the writer writes it.
        assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        let start = server.dir.join("failpoint.aof-fsync-start.1");
        wait_for_path(&start, "the second's sync");
        std::fs::remove_file(&start).unwrap();
        let drained = server.dir.join("failpoint.aof-fsync-drained.1");
        wait_for_path(&drained, "the sync's drain");
        // Queued after the drain, before the sync.
        let mut writer = server.conn();
        assert!(
            writer
                .cmd(&["SET", "victim", "queued-during-the-sync"])
                .ok()
        );
        std::fs::remove_file(&drained).unwrap();
        // The sync is done, and the writer held: the record is still queued.
        wait_for_path(
            &server.dir.join("failpoint.aof-fsync-done.1"),
            "the end of the sync",
        );
        assert!(!aof_holds(&server, "queued-during-the-sync"), "{io}");
        assert_eq!(
            waitaof(&mut writer, 300),
            (0, 0),
            "{io}: WAITAOF counts a write once it is in the file and synced"
        );
        let _go = LetGo::start(&server.dir);
        assert_eq!(waitaof(&mut writer, 0), (1, 0), "{io}");
        assert!(aof_holds(&server, "queued-during-the-sync"), "{io}");
    }
}

/// A sync writes at most a pass's budget of what is queued (64 MB) before
/// it syncs: what it leaves queued is not in what that sync makes durable.
#[test]
fn waitaof_counts_a_write_left_queued_by_a_sync_only_once_it_is_in_the_file() {
    for &io in io_models() {
        let server = start_with_failpoints(io, "aof-fsync-start,aof-fsync-drained,aof-fsync-done");
        let mut c = server.conn();
        assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        let start = server.dir.join("failpoint.aof-fsync-start.1");
        wait_for_path(&start, "the second's sync");
        // With the writer held, 72 MB are queued, and then the write waited
        // for: more than one pass writes.
        let value = "x".repeat(1024 * 1024);
        let mut pipeline = Vec::new();
        for i in 0..72 {
            let key = format!("big:{i}");
            pipeline.extend_from_slice(
                format!(
                    "*3\r\n$3\r\nSET\r\n${}\r\n{key}\r\n${}\r\n{value}\r\n",
                    key.len(),
                    value.len()
                )
                .as_bytes(),
            );
        }
        c.writer.write_all(&pipeline).unwrap();
        for _ in 0..72 {
            assert!(c.read().ok());
        }
        let mut writer = server.conn();
        assert!(writer.cmd(&["SET", "victim", "behind-72-mb"]).ok());
        std::fs::remove_file(&start).unwrap();
        let drained = server.dir.join("failpoint.aof-fsync-drained.1");
        wait_for_path(&drained, "the sync's drain");
        std::fs::remove_file(&drained).unwrap();
        wait_for_path(
            &server.dir.join("failpoint.aof-fsync-done.1"),
            "the end of the sync",
        );
        assert!(
            !aof_holds(&server, "behind-72-mb"),
            "{io}: a pass writes at most its budget"
        );
        assert_eq!(
            waitaof(&mut writer, 300),
            (0, 0),
            "{io}: WAITAOF counts a write once it is in the file and synced"
        );
        let _go = LetGo::start(&server.dir);
        assert_eq!(waitaof(&mut writer, 0), (1, 0), "{io}");
        assert!(aof_holds(&server, "behind-72-mb"), "{io}");
    }
}

fn persistence_text(c: &mut Conn, name: &str) -> String {
    let info = c.cmd(&["INFO", "persistence"]);
    info.s()
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name}:")))
        .unwrap_or_else(|| panic!("no {name} in INFO persistence"))
        .trim()
        .to_string()
}

// ── When a sync of the AOF fails ─────────────────────────────────────────────
//
// A sync of the log that fails (`EIO`) refuses write commands with
// `-MISCONF`, and WAITAOF counts no local write, until a checkpoint has put
// the dataset in a snapshot. Each test injects the failure (`inject.<name>`
// in the data directory, while it is named in KIVIDB_TEST_FAILPOINTS).

const IO_ERROR: &str = "MISCONF Errors writing to the AOF file: Input/output error";

fn assert_misconf(reply: &V, _expected: &str, what: &str) {
    assert!(reply.is_err(), "{what}: {reply:?}");
    #[cfg(unix)]
    assert_eq!(reply.s(), _expected, "{what}");
    #[cfg(not(unix))]
    assert!(reply.s().starts_with("MISCONF "), "{what}: {reply:?}");
}

fn wait_for_text(c: &mut Conn, name: &str, wanted: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while persistence_text(c, name) != wanted {
        assert!(Instant::now() < deadline, "{name} never became {wanted}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Killed, and started again on its data directory without failpoints.
fn kill_and_restart(server: &mut Server, io: &str) {
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let (child, port, _) = restart_verified(
        |port| {
            kividb_with_io(&server.dir, port, io, &[])
                .spawn()
                .expect("could not restart kividb")
        },
        server.port,
    );
    server.child = child;
    server.port = port;
}

/// A sync of the log that fails (`EIO`) refuses writes, as in Redis, and
/// WAITAOF counts nothing local, until a checkpoint has put the dataset in a
/// snapshot: a sync that succeeds after one that failed says nothing about
/// what was written before it.
#[test]
fn a_failed_aof_sync_refuses_writes_until_a_checkpoint() {
    for &io in io_models() {
        let mut server = start_with_failpoints(io, "aof-fsync-fails,aof-fsync-done");
        let dir = server.dir.clone();
        let mut c = server.conn();
        let go = LetGo::start(&dir);
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        assert_eq!(waitaof(&mut c, 0), (1, 0), "{io}");
        let failing = server.dir.join("inject.aof-fsync-fails");
        std::fs::write(&failing, b"").unwrap();
        assert!(c.cmd(&["SET", "written", "2"]).ok(), "{io}");
        // The second's sync fails.
        wait_for_text(&mut c, "aof_last_write_status", "err");
        assert_misconf(&c.cmd(&["SET", "next", "refused"]), IO_ERROR, io);
        assert_eq!(c.cmd(&["GET", "next"]), V::Nil, "{io}");
        assert_eq!(c.cmd(&["GET", "written"]).s(), "2", "{io}");
        assert_eq!(waitaof(&mut c, 300), (0, 0), "{io}");
        // The syncs succeed again, but that does not clear it: held after
        // one begun once the disk was healthy (the one after the sync held
        // now), neither has changed.
        std::fs::remove_file(&failing).unwrap();
        drop(go);
        let held = wait_for_hold(&dir, "aof-fsync-done");
        release(&dir, "aof-fsync-done", held);
        wait_for_path(
            &hold_path(&dir, "aof-fsync-done", held + 1),
            "a sync that succeeds",
        );
        assert_eq!(persistence_text(&mut c, "aof_last_write_status"), "err");
        assert_eq!(waitaof(&mut c, 300), (0, 0), "{io}");
        // A checkpoint does.
        let _go = LetGo::start(&dir);
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        wait_for_field(&mut c, "aof_rewrite_in_progress", 0);
        wait_for_text(&mut c, "aof_last_write_status", "ok");
        assert!(c.cmd(&["SET", "after", "3"]).ok(), "{io}");
        assert_eq!(waitaof(&mut c, 5000), (1, 0), "{io}");
        drop(c);
        kill_and_restart(&mut server, io);
        let mut c = server.conn();
        assert_eq!(c.cmd(&["GET", "before"]).s(), "1", "{io}");
        assert_eq!(c.cmd(&["GET", "written"]).s(), "2", "{io}");
        assert_eq!(c.cmd(&["GET", "after"]).s(), "3", "{io}");
        assert_eq!(c.cmd(&["GET", "next"]), V::Nil, "{io}");
    }
}

/// The number of the hold at failpoint `name` the server waits at, once it
/// waits at one.
fn wait_for_hold(dir: &Path, name: &str) -> u64 {
    let prefix = format!("failpoint.{name}.");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let held = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let file = entry.file_name().to_string_lossy().into_owned();
                file.strip_prefix(&prefix)?.parse::<u64>().ok()
            })
            .max();
        if let Some(n) = held {
            return n;
        }
        assert!(Instant::now() < deadline, "{name} was never reached");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn hold_path(dir: &Path, name: &str, n: u64) -> PathBuf {
    dir.join(format!("failpoint.{name}.{n}"))
}

fn release(dir: &Path, name: &str, n: u64) {
    std::fs::remove_file(hold_path(dir, name, n)).unwrap();
}

/// Each `(key, value)` is there; `None` for a key that is not.
fn assert_values(c: &mut Conn, io: &str, expected: &[(&str, Option<&str>)]) {
    for &(key, value) in expected {
        match value {
            Some(value) => assert_eq!(c.cmd(&["GET", key]).s(), value, "{io}: {key}"),
            None => assert_eq!(c.cmd(&["GET", key]), V::Nil, "{io}: {key}"),
        }
    }
}

/// The checkpoint's sync of the old log its turn-over moved aside fails
/// (`EIO`), and the checkpoint with it. A sync of that log that succeeds
/// later does not show that its records reached the disk: writes are
/// refused, and WAITAOF counts no local write, until a checkpoint succeeds.
#[test]
fn a_failed_sync_of_the_old_log_refuses_writes_until_a_checkpoint() {
    for &io in io_models() {
        let mut server = start_with_failpoints(
            io,
            "aof-fsync-start,aof-fsync-done,old-log-sync-fails,turn-over-marked",
        );
        let dir = server.dir.clone();
        let mut c = server.conn();
        // Replies do not wait for the file: nothing but the writer writes
        // it, and the writer is held.
        assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        assert!(c.cmd(&["SET", "victim", "in-the-old-log"]).ok());
        let start = hold_path(&dir, "aof-fsync-start", 1);
        wait_for_path(&start, "the second's sync");
        // The writer turns the log over at its next sync; the syncs of the
        // old log, the checkpoint's and the writer's, fail.
        let failing = dir.join("inject.old-log-sync-fails");
        std::fs::write(&failing, b"").unwrap();
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        let marked = hold_path(&dir, "turn-over-marked", 1);
        wait_for_path(&marked, "the checkpoint's mark");
        std::fs::remove_file(&marked).unwrap();
        std::fs::remove_file(&start).unwrap();
        wait_for_text(&mut c, "aof_last_bgrewrite_status", "err");
        assert_eq!(persistence_field(&mut c, "aof_last_rewrite_capture_us"), -1);
        // The disk is healthy again: the writer's next sync, of the old log
        // and of the log, succeeds.
        std::fs::remove_file(&failing).unwrap();
        let next = wait_for_hold(&dir, "aof-fsync-start");
        release(&dir, "aof-fsync-start", next);
        wait_for_path(
            &hold_path(&dir, "aof-fsync-done", 1),
            "a sync that succeeds",
        );
        assert_eq!(
            waitaof(&mut c, 300),
            (0, 0),
            "{io}: WAITAOF counts no local write between a failed sync and a checkpoint"
        );
        assert_eq!(
            persistence_text(&mut c, "aof_last_write_status"),
            "err",
            "{io}"
        );
        assert_misconf(&c.cmd(&["SET", "next", "refused"]), IO_ERROR, io);

        // A checkpoint that succeeds puts the dataset in a snapshot.
        let _go = LetGo::start(&dir);
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        wait_for_text(&mut c, "aof_last_write_status", "ok");
        assert_eq!(
            persistence_text(&mut c, "aof_last_bgrewrite_status"),
            "ok",
            "{io}"
        );
        assert!(c.cmd(&["SET", "after", "3"]).ok(), "{io}");
        assert_eq!(waitaof(&mut c, 5000), (1, 0), "{io}");
        drop(c);
        kill_and_restart(&mut server, io);
        let mut c = server.conn();
        assert_values(
            &mut c,
            io,
            &[
                ("before", Some("1")),
                ("victim", Some("in-the-old-log")),
                ("after", Some("3")),
                ("next", None),
            ],
        );
    }
}

/// The writer's sync of the old log a turn-over moved aside fails while the
/// checkpoint has yet to make its own. A sync of it that succeeds later does
/// not show that its records reached the disk: writes are refused, and
/// WAITAOF counts no local write, until that checkpoint has its snapshot.
#[test]
fn a_failed_sync_of_the_old_log_by_the_writer_refuses_writes_until_the_checkpoint() {
    for &io in io_models() {
        let mut server = start_with_failpoints(
            io,
            "aof-fsync-start,aof-fsync-done,old-log-sync-fails,turn-over-syncing,turn-over-marked",
        );
        let dir = server.dir.clone();
        let mut c = server.conn();
        assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        assert!(c.cmd(&["SET", "victim", "in-the-old-log"]).ok());
        let start = hold_path(&dir, "aof-fsync-start", 1);
        wait_for_path(&start, "the second's sync");
        let failing = dir.join("inject.old-log-sync-fails");
        std::fs::write(&failing, b"").unwrap();
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        let marked = hold_path(&dir, "turn-over-marked", 1);
        wait_for_path(&marked, "the checkpoint's mark");
        std::fs::remove_file(&marked).unwrap();
        std::fs::remove_file(&start).unwrap();
        // The checkpoint is held before its own sync of the old log, and
        // the writer has made its own, which failed: it is at its next one.
        wait_for_path(
            &hold_path(&dir, "turn-over-syncing", 1),
            "the checkpoint's sync",
        );
        let next = wait_for_hold(&dir, "aof-fsync-start");
        // The disk is healthy again: that sync, of the old log and of the
        // log, succeeds.
        std::fs::remove_file(&failing).unwrap();
        release(&dir, "aof-fsync-start", next);
        wait_for_path(
            &hold_path(&dir, "aof-fsync-done", 1),
            "a sync that succeeds",
        );
        assert_eq!(
            waitaof(&mut c, 300),
            (0, 0),
            "{io}: WAITAOF counts no local write between a failed sync and a checkpoint"
        );
        assert_eq!(
            persistence_text(&mut c, "aof_last_write_status"),
            "err",
            "{io}"
        );
        assert_misconf(&c.cmd(&["SET", "next", "refused"]), IO_ERROR, io);

        // The checkpoint finishes: its snapshot holds what the old log does.
        let _go = LetGo::start(&dir);
        wait_for_text(&mut c, "aof_last_write_status", "ok");
        wait_for_field(&mut c, "aof_rewrite_in_progress", 0);
        assert_eq!(
            persistence_text(&mut c, "aof_last_bgrewrite_status"),
            "ok",
            "{io}"
        );
        assert!(c.cmd(&["SET", "after", "3"]).ok(), "{io}");
        assert_eq!(waitaof(&mut c, 5000), (1, 0), "{io}");
        drop(c);
        kill_and_restart(&mut server, io);
        let mut c = server.conn();
        assert_values(
            &mut c,
            io,
            &[
                ("before", Some("1")),
                ("victim", Some("in-the-old-log")),
                ("after", Some("3")),
                ("next", None),
            ],
        );
    }
}

/// A sync that failed under `appendfsync everysec` is cleared by a
/// checkpoint only: a switch to `always`, whose syncs succeed, does not
/// make WAITAOF count local writes or writes accepted.
#[test]
fn a_failed_sync_is_not_cleared_by_a_switch_to_appendfsync_always() {
    for &io in io_models() {
        let mut server = start_with_failpoints(io, "aof-fsync-fails,aof-fsync-done");
        let dir = server.dir.clone();
        let mut c = server.conn();
        let go = LetGo::start(&dir);
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        assert_eq!(waitaof(&mut c, 0), (1, 0), "{io}");
        let failing = dir.join("inject.aof-fsync-fails");
        std::fs::write(&failing, b"").unwrap();
        assert!(c.cmd(&["SET", "written", "2"]).ok(), "{io}");
        wait_for_text(&mut c, "aof_last_write_status", "err");
        std::fs::remove_file(&failing).unwrap();
        assert!(c.cmd(&["CONFIG", "SET", "appendfsync", "always"]).ok());
        // A sync begun after the switch: the one after the sync held now.
        drop(go);
        let held = wait_for_hold(&dir, "aof-fsync-done");
        release(&dir, "aof-fsync-done", held);
        let synced = hold_path(&dir, "aof-fsync-done", held + 1);
        let deadline = Instant::now() + Duration::from_secs(30);
        while !synced.exists() {
            assert_eq!(
                waitaof(&mut c, 1),
                (0, 0),
                "{io}: WAITAOF counts no local write between a failed sync and a checkpoint"
            );
            assert!(Instant::now() < deadline, "{io}: no sync under always");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            waitaof(&mut c, 300),
            (0, 0),
            "{io}: WAITAOF counts no local write between a failed sync and a checkpoint"
        );
        assert_eq!(
            persistence_text(&mut c, "aof_last_write_status"),
            "err",
            "{io}"
        );

        // Under `always` the reply to a write, refused or not, waits for
        // the writer's next sync: with the writer let go.
        let _go = LetGo::start(&dir);
        assert_misconf(&c.cmd(&["SET", "next", "refused"]), IO_ERROR, io);
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        wait_for_text(&mut c, "aof_last_write_status", "ok");
        assert!(c.cmd(&["SET", "after", "3"]).ok(), "{io}");
        assert_eq!(waitaof(&mut c, 5000), (1, 0), "{io}");
        drop(c);
        kill_and_restart(&mut server, io);
        let mut c = server.conn();
        assert_values(
            &mut c,
            io,
            &[
                ("before", Some("1")),
                ("written", Some("2")),
                ("after", Some("3")),
                ("next", None),
            ],
        );
    }
}

/// A sync fails while a checkpoint clears an earlier failure, held between
/// its count of failures and its clear: that failure is noted after the
/// clear, and writes stay refused, and WAITAOF counts no local write, until
/// a checkpoint after it.
#[test]
fn a_sync_failing_while_a_checkpoint_clears_an_earlier_one_keeps_writes_refused() {
    for &io in io_models() {
        let mut server = start_with_failpoints(
            io,
            "aof-fsync-fails,sync-failure-noting,sync-failure-clearing",
        );
        let dir = server.dir.clone();
        let mut c = server.conn();
        assert!(c.cmd(&["SET", "before", "1"]).ok());
        assert_eq!(waitaof(&mut c, 0), (1, 0), "{io}");
        let failing = dir.join("inject.aof-fsync-fails");
        std::fs::write(&failing, b"").unwrap();
        assert!(c.cmd(&["SET", "written", "2"]).ok(), "{io}");
        // The second's sync fails; the disk is healthy again once it has.
        wait_for_path(
            &hold_path(&dir, "sync-failure-noting", 1),
            "the first failed sync",
        );
        std::fs::remove_file(&failing).unwrap();
        release(&dir, "sync-failure-noting", 1);
        wait_for_text(&mut c, "aof_last_write_status", "err");

        // A checkpoint clears it, held between its count and its clear.
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        let clearing = hold_path(&dir, "sync-failure-clearing", 1);
        wait_for_path(&clearing, "the checkpoint's clear");
        // Meanwhile the second's sync fails again.
        std::fs::write(&failing, b"").unwrap();
        wait_for_path(
            &hold_path(&dir, "sync-failure-noting", 2),
            "the second failed sync",
        );
        std::fs::remove_file(&failing).unwrap();
        release(&dir, "sync-failure-noting", 2);
        // Time for the second failure to be noted, if it is not held.
        std::thread::sleep(Duration::from_millis(300));
        std::fs::remove_file(&clearing).unwrap();
        wait_for_field(&mut c, "aof_rewrite_in_progress", 0);
        wait_for_text(&mut c, "aof_last_write_status", "err");
        assert_misconf(&c.cmd(&["SET", "next", "refused"]), IO_ERROR, io);
        assert_eq!(
            waitaof(&mut c, 300),
            (0, 0),
            "{io}: WAITAOF counts no local write between a failed sync and a checkpoint"
        );

        // A checkpoint after the second failure clears it.
        let _go = LetGo::start(&dir);
        assert!(!c.cmd(&["BGREWRITEAOF"]).is_err());
        wait_for_field(&mut c, "aof_rewrite_in_progress", 0);
        wait_for_text(&mut c, "aof_last_write_status", "ok");
        assert!(c.cmd(&["SET", "after", "3"]).ok(), "{io}");
        assert_eq!(waitaof(&mut c, 5000), (1, 0), "{io}");
        drop(c);
        kill_and_restart(&mut server, io);
        let mut c = server.conn();
        assert_values(
            &mut c,
            io,
            &[
                ("before", Some("1")),
                ("written", Some("2")),
                ("after", Some("3")),
                ("next", None),
            ],
        );
    }
}

// ── Time series from 1.1 ─────────────────────────────────────────────────────

/// Saved by the KiviDB 1.1.3 release binary (linux-x86_64) after `TS.CREATE
/// src RETENTION 86400000 DUPLICATE_POLICY MAX LABELS sensor s1`, `TS.CREATE
/// dst LABELS sensor s1-avg`, `TS.CREATERULE src dst AGGREGATION AVG 60000`,
/// `TS.ADD src 1000 10`, `TS.ADD src 2000 20` and `SAVE`. 1.1.3 wrote the
/// open bucket to `dst`: (0, 15).
const TS_RULES_1_1_3: &str = "tests/fixtures/kividb-1.1.3-ts-rules.kdb";

/// Saved by the same binary after `TS.CREATE a`, `TS.CREATE b`, `TS.CREATE
/// shared`, `TS.CREATERULE b shared AGGREGATION SUM 1000`, `TS.CREATERULE a
/// shared AGGREGATION SUM 1000`, `TS.CREATE src2`, `TS.CREATE dexp`,
/// `TS.CREATERULE src2 dexp AGGREGATION SUM 1000`, `PEXPIRE dexp 1500` and
/// `SAVE`: two sources of one series, and a destination long past its time.
const TS_TWO_SOURCES_1_1_3: &str = "tests/fixtures/kividb-1.1.3-ts-two-sources.kdb";

/// `TS.INFO key`'s field `name`.
fn ts_info(c: &mut Conn, key: &str, name: &str) -> V {
    c.cmd(&["TS.INFO", key]).field(name).clone()
}

/// The samples of series `key` from `from` to `to`: (timestamp, value).
fn samples(c: &mut Conn, key: &str, from: &str, to: &str) -> Vec<(String, String)> {
    let text = |v: &V| match v {
        V::Int(n) => n.to_string(),
        other => other.s().to_string(),
    };
    c.cmd(&["TS.RANGE", key, from, to])
        .arr()
        .iter()
        .map(|pair| (text(&pair.arr()[0]), text(&pair.arr()[1])))
        .collect()
}

/// `TS.INFO src`'s rules as the fixture's rule is shown.
fn fixture_rule() -> V {
    V::Arr(vec![V::Arr(vec![
        V::Str("dst".into()),
        V::Str("60000".into()),
        V::Str("AVG".into()),
        V::Str("0".into()),
    ])])
}

/// A directory with `fixture` as its `dump.kdb`.
fn dir_with(fixture: &str) -> PathBuf {
    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::copy(fixture, dir.join("dump.kdb")).unwrap();
    dir
}

/// The links of the fixture as a master has them once it has linked them,
/// and the rest of the series as 1.1.3 kept it.
fn assert_fixture_linked(c: &mut Conn) {
    assert_eq!(ts_info(c, "src", "rules"), fixture_rule());
    assert_eq!(ts_info(c, "dst", "sourceKey").s(), "src");
    assert_eq!(ts_info(c, "src", "retentionTime").s(), "86400000");
    assert_eq!(ts_info(c, "src", "chunkSize").s(), "4096");
    assert_eq!(
        ts_info(c, "src", "duplicatePolicy").s().to_lowercase(),
        "max"
    );
    assert_eq!(
        ts_info(c, "src", "labels"),
        V::Arr(vec![V::Arr(vec![
            V::Str("sensor".into()),
            V::Str("s1".into())
        ])])
    );
}

/// A time series loaded from a 1.1 snapshot by a master keeps its compaction
/// rule, with the semantics of a rule `TS.CREATERULE` makes: the destination
/// names its source, and a sample that closes a bucket writes that bucket,
/// from all of its samples, over the open bucket 1.1 wrote. All of it holds
/// again after a save and a restart.
#[test]
fn a_1_1_snapshot_keeps_its_compaction_rules() {
    let mut server = start_in(&dir_with(TS_RULES_1_1_3), &[]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    // 1.1.3 wrote (0, 15) for 10 and 20; with 60 the bucket at 0 is 30,
    // written once 61000 closes it.
    assert_eq!(c.cmd(&["TS.ADD", "src", "30000", "60"]).i(), 30000);
    assert_eq!(c.cmd(&["TS.ADD", "src", "61000", "30"]).i(), 61000);
    assert_eq!(
        samples(&mut c, "dst", "0", "0"),
        [("0".to_string(), "30".to_string())]
    );

    assert!(c.cmd(&["SAVE"]).ok());
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&[]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    // 120000 closes the bucket at 60000.
    assert_eq!(c.cmd(&["TS.ADD", "src", "120000", "40"]).i(), 120000);
    assert_eq!(
        samples(&mut c, "dst", "60000", "60000"),
        [("60000".to_string(), "30".to_string())]
    );

    // Started once more on what was saved: the same links.
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&[]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    assert_eq!(
        samples(&mut c, "dst", "0", "0"),
        [("0".to_string(), "30".to_string())]
    );
    assert_eq!(c.cmd(&["TS.ADD", "src", "120000", "3"]).i(), 120000);
    assert_eq!(
        samples(&mut c, "dst", "60000", "60000"),
        [("60000".to_string(), "30".to_string())]
    );
}

/// Under the AOF, the links a master makes are in its log as
/// `TS.CREATERULE`: a restart that loads the 1.1 snapshot again and replays
/// the log on top ends with the same links and the same buckets, and links
/// nothing more.
#[test]
fn links_made_from_a_1_1_snapshot_are_in_the_aof() {
    let mut server = start_in(&dir_with(TS_RULES_1_1_3), &["--aof"]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    assert_eq!(c.cmd(&["TS.ADD", "src", "61000", "30"]).i(), 61000);
    let before = samples(&mut c, "dst", "-", "+");
    assert_eq!(before, [("0".to_string(), "15".to_string())]);
    let deadline = Instant::now() + Duration::from_secs(10);
    let log = server.dir.join("appendonly.aof");
    while !std::fs::read(&log).is_ok_and(|bytes| {
        bytes
            .windows(b"TS.CREATERULE".len())
            .any(|w| w == b"TS.CREATERULE")
    }) {
        assert!(Instant::now() < deadline, "no TS.CREATERULE in the AOF");
        std::thread::sleep(Duration::from_millis(50));
    }
    server.child.kill().unwrap();
    server.child.wait().unwrap();

    server.restart_with(&["--aof"]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    assert_eq!(samples(&mut c, "dst", "-", "+"), before);
    assert_eq!(c.cmd(&["TS.ADD", "src", "120000", "40"]).i(), 120000);
    assert_eq!(
        samples(&mut c, "dst", "60000", "60000"),
        [("60000".to_string(), "30".to_string())]
    );
    let log = std::fs::read(&log).unwrap();
    let rules = log
        .windows(b"TS.CREATERULE".len())
        .filter(|w| *w == b"TS.CREATERULE")
        .count();
    assert_eq!(rules, 1, "linked again on the restart");

    // Started once more: the log has the links, and nothing is linked again.
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&["--aof"]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    assert_eq!(c.cmd(&["TS.ADD", "src", "180000", "1"]).i(), 180000);
    assert_eq!(
        samples(&mut c, "dst", "120000", "120000"),
        [("120000".to_string(), "40".to_string())]
    );
    let log = std::fs::read(server.dir.join("appendonly.aof")).unwrap();
    let rules = log
        .windows(b"TS.CREATERULE".len())
        .filter(|w| *w == b"TS.CREATERULE")
        .count();
    assert_eq!(rules, 1, "linked again on the second restart");
}

/// A server started at `port` in `dir`.
fn start_on(dir: &Path, port: u16, extra: &[&str]) -> Server {
    let child = kividb(dir, port, extra)
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb");
    let server = Server {
        port,
        dir: dir.to_path_buf(),
        child,
    };
    assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
    server
}

/// What a series shows of its links and buckets, to compare two nodes.
fn series_state(c: &mut Conn) -> Vec<V> {
    vec![
        ts_info(c, "src", "rules"),
        ts_info(c, "dst", "sourceKey"),
        c.cmd(&["TS.RANGE", "dst", "-", "+"]),
    ]
}

/// `INFO stats`' field `name`.
fn stat(c: &mut Conn, name: &str) -> u64 {
    let info = c.cmd(&["INFO", "stats"]);
    let prefix = format!("{name}:");
    info.s()
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(|| panic!("no {name} in INFO stats"))
}

/// A node started as a replica on a 1.1 snapshot does not link it: it takes
/// its links from its master. A master started on the same snapshot links
/// it and sends the links down its stream. A replica that holds the same
/// snapshot is continued, and takes the links from the stream; one that
/// holds nothing is sent the master's image, linked. Either way it ends with
/// the master's links and buckets.
#[test]
fn a_replica_takes_the_links_from_its_master() {
    for holds_the_snapshot in [true, false] {
        let master_port = free_port();
        let replica_dir = if holds_the_snapshot {
            dir_with(TS_RULES_1_1_3)
        } else {
            tempfile::tempdir().unwrap().keep()
        };
        let mut replica = start_on(
            &replica_dir,
            free_port(),
            &["--replicaof", "127.0.0.1", &master_port.to_string()],
        );
        let mut r = replica.conn();
        if holds_the_snapshot {
            assert_eq!(ts_info(&mut r, "src", "rules"), V::Arr(vec![]));
            assert_eq!(ts_info(&mut r, "dst", "sourceKey"), V::Nil);
        }

        let master = start_on(&dir_with(TS_RULES_1_1_3), master_port, &[]);
        let mut m = master.conn();
        assert_fixture_linked(&mut m);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !r
            .cmd(&["INFO", "replication"])
            .s()
            .contains("master_link_status:up")
        {
            assert!(Instant::now() < deadline, "the replica never synced");
            std::thread::sleep(Duration::from_millis(50));
        }
        let (full, continued) = (stat(&mut m, "sync_full"), stat(&mut m, "sync_partial_ok"));
        if holds_the_snapshot {
            assert!(
                full == 0 && continued >= 1,
                "continued: sync_full {full}, sync_partial_ok {continued}"
            );
        } else {
            assert!(
                full >= 1 && continued == 0,
                "sent the data: sync_full {full}, sync_partial_ok {continued}"
            );
        }
        // Two buckets closed, at 0 and at 60000.
        for (at, value) in [(30000, "60"), (61000, "30"), (121000, "1")] {
            let added = m.cmd(&["TS.ADD", "src", &at.to_string(), value]);
            assert_eq!(added.i(), at);
        }
        assert_eq!(
            samples(&mut m, "dst", "-", "+"),
            [
                ("0".to_string(), "30".to_string()),
                ("60000".to_string(), "30".to_string())
            ]
        );
        let want = series_state(&mut m);
        let deadline = Instant::now() + Duration::from_secs(20);
        while series_state(&mut r) != want {
            assert!(
                Instant::now() < deadline,
                "replica {:?}, master {want:?}",
                series_state(&mut r)
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        replica.child.kill().unwrap();
        replica.child.wait().unwrap();
    }
}

/// A series that two sources have a 1.1 rule to is linked to the first of
/// them by name; the other's rule is dead (#593). A destination long past
/// its time is linked as the snapshot has it, then expired: its source's
/// rule is dead after.
#[test]
fn a_1_1_snapshot_with_two_sources_of_one_series() {
    let server = start_in(&dir_with(TS_TWO_SOURCES_1_1_3), &[]);
    let mut c = server.conn();
    assert_eq!(ts_info(&mut c, "shared", "sourceKey").s(), "a");
    let rule = V::Arr(vec![V::Arr(vec![
        V::Str("shared".into()),
        V::Str("1000".into()),
        V::Str("SUM".into()),
        V::Str("0".into()),
    ])]);
    assert_eq!(ts_info(&mut c, "a", "rules"), rule);
    assert_eq!(ts_info(&mut c, "b", "rules"), V::Arr(vec![]));
    for (key, at) in [("a", "100"), ("b", "200"), ("a", "1500")] {
        c.cmd(&["TS.ADD", key, at, "1"]);
    }
    assert_eq!(
        samples(&mut c, "shared", "-", "+"),
        [("0".to_string(), "1".to_string())]
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while c.cmd(&["EXISTS", "dexp"]).i() != 0 {
        assert!(Instant::now() < deadline, "dexp never expired");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(ts_info(&mut c, "src2", "rules"), V::Arr(vec![]));
}

/// A rule whose destination was deleted and made again is dead (#593), and
/// stays so through a save and a restart: the snapshot says its links are as
/// written.
#[test]
fn a_dead_compaction_rule_stays_dead_across_a_restart() {
    let mut server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["TS.CREATE", "s"]).ok());
    assert!(c.cmd(&["TS.CREATE", "d"]).ok());
    assert!(
        c.cmd(&["TS.CREATERULE", "s", "d", "AGGREGATION", "SUM", "10"])
            .ok()
    );
    assert_eq!(c.cmd(&["DEL", "d"]).i(), 1);
    assert!(c.cmd(&["TS.CREATE", "d"]).ok());
    assert_eq!(ts_info(&mut c, "s", "rules"), V::Arr(vec![]));
    assert!(c.cmd(&["SAVE"]).ok());
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&[]);
    let mut c = server.conn();
    assert_eq!(ts_info(&mut c, "s", "rules"), V::Arr(vec![]));
    assert_eq!(ts_info(&mut c, "d", "sourceKey"), V::Nil);
    assert_eq!(c.cmd(&["TS.ADD", "s", "1", "1"]).i(), 1);
    assert_eq!(c.cmd(&["TS.ADD", "s", "20", "1"]).i(), 20);
    assert!(samples(&mut c, "d", "-", "+").is_empty());
}

/// A master as 1.1 is to a replica: the handshake answered; a `PSYNC` that
/// asks to continue its stream continued, and any other answered with a full
/// sync carrying `image` and then `stream`, after which it sends nothing.
struct OldMaster {
    port: u16,
    full_syncs: Arc<std::sync::atomic::AtomicUsize>,
}

/// The id of [`OldMaster`]'s stream.
const OLD_MASTER_ID: &str = "0000000000000000000000000000000000000000";

impl OldMaster {
    fn start(image: Vec<u8>, stream: Vec<u8>) -> OldMaster {
        let port = free_port();
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
        let full_syncs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&full_syncs);
        std::thread::spawn(move || {
            for link in listener.incoming().flatten() {
                let (image, stream) = (image.clone(), stream.clone());
                let counted = Arc::clone(&counted);
                std::thread::spawn(move || serve_as_old_master(link, &image, &stream, &counted));
            }
        });
        OldMaster { port, full_syncs }
    }

    /// The full syncs it has sent.
    fn full_syncs(&self) -> usize {
        self.full_syncs.load(Ordering::SeqCst)
    }
}

/// `args` as a command in the stream.
fn resp(args: &[&str]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for arg in args {
        out.extend_from_slice(format!("${}\r\n{arg}\r\n", arg.len()).as_bytes());
    }
    out
}

/// One replica's link to an [`OldMaster`].
fn serve_as_old_master(
    link: TcpStream,
    image: &[u8],
    stream: &[u8],
    full_syncs: &std::sync::atomic::AtomicUsize,
) {
    let mut reader = BufReader::new(link.try_clone().unwrap());
    let mut link = link;
    let mut synced = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let Some(count) = line.trim_end().strip_prefix('*') else {
            continue;
        };
        let count: usize = count.parse().unwrap_or(0);
        let mut args = Vec::new();
        for _ in 0..count {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return;
            }
            let len: usize = header.trim_end()[1..].parse().unwrap();
            let mut data = vec![0u8; len + 2];
            if reader.read_exact(&mut data).is_err() {
                return;
            }
            args.push(String::from_utf8_lossy(&data[..len]).to_ascii_uppercase());
        }
        // What the replica sends after the sync (its acknowledgements) is
        // not answered: the stream is the master's alone.
        if synced {
            continue;
        }
        let reply: Vec<u8> = match args.first().map(String::as_str) {
            Some("PING") => b"+PONG\r\n".to_vec(),
            Some("PSYNC") if args.get(1).map(String::as_str) == Some(OLD_MASTER_ID) => {
                synced = true;
                format!("+CONTINUE {OLD_MASTER_ID}\r\n").into_bytes()
            }
            Some("PSYNC") | Some("SYNC") => {
                synced = true;
                full_syncs.fetch_add(1, Ordering::SeqCst);
                let mut out =
                    format!("+FULLRESYNC {OLD_MASTER_ID} 0\r\n${}\r\n", image.len()).into_bytes();
                out.extend_from_slice(image);
                out.extend_from_slice(stream);
                out
            }
            _ => b"+OK\r\n".to_vec(),
        };
        if link.write_all(&reply).is_err() {
            return;
        }
    }
}

/// Waits until `c`'s node follows its master, its link up.
fn wait_for_link(c: &mut Conn) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !c
        .cmd(&["INFO", "replication"])
        .s()
        .contains("master_link_status:up")
    {
        assert!(Instant::now() < deadline, "the link never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until series `key` on `c`'s node names `source` as its source.
fn wait_for_source(c: &mut Conn, key: &str, source: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !matches!(ts_info_or_nil(c, key), V::Str(ref named) if named == source) {
        assert!(Instant::now() < deadline, "{key} never named {source}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits for `key` to be on the node `c` is connected to.
fn wait_for_key(c: &mut Conn, key: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while c.cmd(&["EXISTS", key]) != V::Int(1) {
        assert!(Instant::now() < deadline, "{key} never arrived");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The undecided section, as an image ends with it.
const UNDECIDED_SECTION: &[u8] = b"KIVITU1\0";

/// A replica on a 1.1 snapshot links nothing; promoted with `REPLICAOF NO
/// ONE`, it links its compactions before it answers, and what it saves
/// keeps the links through a restart.
#[test]
fn a_replica_promoted_on_a_1_1_snapshot_links_its_compactions() {
    // No master there: the replica serves what it loaded.
    let port = free_port();
    let nowhere = free_port();
    let mut server = start_on(
        &dir_with(TS_RULES_1_1_3),
        port,
        &["--replicaof", "127.0.0.1", &nowhere.to_string()],
    );
    let mut c = server.conn();
    assert_eq!(ts_info(&mut c, "src", "rules"), V::Arr(vec![]));
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
    assert!(c.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
    assert_fixture_linked(&mut c);
    assert_eq!(c.cmd(&["TS.ADD", "src", "61000", "30"]).i(), 61000);
    assert_eq!(
        samples(&mut c, "dst", "-", "+"),
        [("0".to_string(), "15".to_string())]
    );

    assert!(c.cmd(&["SAVE"]).ok());
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    server.restart_with(&[]);
    let mut c = server.conn();
    assert_fixture_linked(&mut c);
    assert_eq!(c.cmd(&["TS.ADD", "src", "120000", "40"]).i(), 120000);
    assert_eq!(
        samples(&mut c, "dst", "60000", "60000"),
        [("60000".to_string(), "30".to_string())]
    );
}

/// A replica sent a 1.1 master's data links nothing, also once its master
/// makes a rule at runtime, and what it saves says its links are undecided.
/// Started again as a master, with the resync point it saved, it links
/// nothing until it writes as a master, and links the 1.1 rules then; the
/// rule made at runtime keeps its link.
#[test]
fn a_replica_synced_from_1_1_links_at_its_first_write_as_a_master() {
    let image = std::fs::read(TS_RULES_1_1_3).unwrap();
    let stream = [
        resp(&["TS.CREATE", "n1"]),
        resp(&["TS.CREATE", "n2"]),
        resp(&["TS.CREATERULE", "n1", "n2", "AGGREGATION", "SUM", "1000"]),
    ]
    .concat();
    let old = OldMaster::start(image, stream);
    let mut replica = start_on(
        &tempfile::tempdir().unwrap().keep(),
        free_port(),
        &["--replicaof", "127.0.0.1", &old.port.to_string()],
    );
    let mut r = replica.conn();
    wait_for_key(&mut r, "dst");
    wait_for_source(&mut r, "n2", "n1");
    assert_eq!(ts_info(&mut r, "dst", "sourceKey"), V::Nil);
    assert!(r.cmd(&["SAVE"]).ok());
    let saved = std::fs::read(replica.dir.join("dump.kdb")).unwrap();
    assert!(saved.ends_with(UNDECIDED_SECTION));

    replica.child.kill().unwrap();
    replica.child.wait().unwrap();
    replica.restart_with(&[]);
    let mut c = replica.conn();
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
    assert_eq!(ts_info(&mut c, "n2", "sourceKey").s(), "n1");
    assert!(c.cmd(&["SET", "x", "1"]).ok());
    wait_for_source(&mut c, "dst", "src");
    assert_fixture_linked(&mut c);
    assert_eq!(ts_info(&mut c, "n2", "sourceKey").s(), "n1");
    assert_eq!(c.cmd(&["TS.ADD", "src", "61000", "30"]).i(), 61000);
    assert_eq!(
        samples(&mut c, "dst", "-", "+"),
        [("0".to_string(), "15".to_string())]
    );
}

/// A replica of a 1.1 master that saved its data and its resync point, and
/// is started again without `replicaof`, links nothing at startup and keeps
/// its point: pointed at its master again, it is continued, not sent the
/// data again.
#[test]
fn a_replica_with_a_saved_point_is_continued_by_its_master() {
    let image = std::fs::read(TS_RULES_1_1_3).unwrap();
    let old = OldMaster::start(image, Vec::new());
    let mut replica = start_on(
        &tempfile::tempdir().unwrap().keep(),
        free_port(),
        &["--replicaof", "127.0.0.1", &old.port.to_string()],
    );
    let mut r = replica.conn();
    wait_for_key(&mut r, "dst");
    wait_for_link(&mut r);
    assert!(r.cmd(&["SAVE"]).ok());
    replica.child.kill().unwrap();
    replica.child.wait().unwrap();

    replica.restart_with(&[]);
    let mut c = replica.conn();
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
    assert!(
        c.cmd(&["REPLICAOF", "127.0.0.1", &old.port.to_string()])
            .ok()
    );
    wait_for_link(&mut c);
    assert_eq!(old.full_syncs(), 1, "sent the data again");
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
}

/// A promotion made inside a transaction, as Sentinel makes it (`MULTI`,
/// `REPLICAOF NO ONE`, `EXEC`), on a 1.1 snapshot, with a client writing to
/// a source all along: the node refuses the writes until it has linked the
/// rules, then takes them; a replica attached after ends with the same links
/// and buckets.
#[test]
fn a_promotion_inside_a_transaction_links_with_writes_held() {
    let port = free_port();
    let nowhere = free_port();
    let mut node = start_on(
        &dir_with(TS_RULES_1_1_3),
        port,
        &["--replicaof", "127.0.0.1", &nowhere.to_string()],
    );
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut w = Conn::connect(port);
            let (mut at, mut taken) = (3000i64, 0usize);
            while !stop.load(Ordering::SeqCst) {
                if w.cmd(&["TS.ADD", "src", &at.to_string(), "1"]) == V::Int(at) {
                    taken += 1;
                    at += 500;
                }
            }
            taken
        })
    };
    std::thread::sleep(Duration::from_millis(200));
    let mut c = node.conn();
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["REPLICAOF", "NO", "ONE"]).s(), "QUEUED");
    assert_eq!(c.cmd(&["EXEC"]), V::Arr(vec![V::Str("OK".into())]));
    wait_for_source(&mut c, "dst", "src");
    assert_eq!(ts_info(&mut c, "src", "rules"), fixture_rule());

    let mut replica = start_on(
        &tempfile::tempdir().unwrap().keep(),
        free_port(),
        &["--replicaof", "127.0.0.1", &port.to_string()],
    );
    let mut r = replica.conn();
    wait_for_link(&mut r);
    std::thread::sleep(Duration::from_millis(500));
    stop.store(true, Ordering::SeqCst);
    let taken = writer.join().unwrap();
    assert!(taken > 0, "no write was taken after the promotion");
    let want = series_state(&mut c);
    let deadline = Instant::now() + Duration::from_secs(20);
    while series_state(&mut r) != want {
        assert!(
            Instant::now() < deadline,
            "replica {:?}, master {want:?}",
            series_state(&mut r)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    replica.child.kill().unwrap();
    replica.child.wait().unwrap();
    node.child.kill().unwrap();
    node.child.wait().unwrap();
}

/// A replica on the 1.1 snapshot, with the test steps `failpoints` named,
/// waiting for a master that is not there.
fn pending_replica_with(failpoints: &str) -> Server {
    let (port, nowhere) = (free_port(), free_port());
    let dir = dir_with(TS_RULES_1_1_3);
    let child = kividb(
        &dir,
        port,
        &["--replicaof", "127.0.0.1", &nowhere.to_string()],
    )
    .stderr(Stdio::null())
    .env("KIVIDB_TEST_FAILPOINTS", failpoints)
    .spawn()
    .expect("could not start kividb");
    let server = Server { port, dir, child };
    assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
    server
}

/// `MULTI`, `REPLICAOF NO ONE`, `EXEC`, as Sentinel promotes.
fn promote_in_a_transaction(c: &mut Conn) {
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["REPLICAOF", "NO", "ONE"]).s(), "QUEUED");
    assert_eq!(c.cmd(&["EXEC"]), V::Arr(vec![V::Str("OK".into())]));
}

/// Whether the node refuses `TS.ADD src` as a replica does.
fn refuses_writes(c: &mut Conn) -> bool {
    let reply = c.cmd(&["TS.ADD", "src", "3000", "1"]);
    reply.is_err() && reply.s().starts_with("READONLY")
}

/// Lets failpoint `name` go once it is reached.
fn let_go(server: &Server, name: &str) {
    let path = server.dir.join(name);
    wait_for_path(&path, name);
    std::fs::remove_file(&path).unwrap();
}

/// A promotion inside a transaction whose linking thread stops before it
/// holds writes (here a panic the test injects) is ended all the same: the
/// node takes writes as a master, its links left undecided, and a start as
/// a master on what it saved links them.
#[test]
fn a_promotion_inside_a_transaction_ends_when_its_linking_thread_stops() {
    let mut node = pending_replica_with("ts-links-panic");
    let mut c = node.conn();
    promote_in_a_transaction(&mut c);
    let deadline = Instant::now() + Duration::from_secs(20);
    while refuses_writes(&mut c) {
        assert!(
            Instant::now() < deadline,
            "the node stays a replica to writes"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(c.cmd(&["ROLE"]).arr()[0].s(), "master");
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
    assert!(c.cmd(&["SAVE"]).ok());
    let saved = std::fs::read(node.dir.join("dump.kdb")).unwrap();
    assert!(saved.ends_with(UNDECIDED_SECTION));

    node.child.kill().unwrap();
    node.child.wait().unwrap();
    node.restart_with(&[]);
    let mut c = node.conn();
    assert_fixture_linked(&mut c);
    assert_eq!(
        samples(&mut c, "src", "3000", "3000"),
        [("3000".to_string(), "1".to_string())]
    );
}

/// A promotion inside a transaction while a save holds the applier's lock,
/// on a 1.1 snapshot: `EXEC` answers at once and the node refuses writes
/// while the save goes on. Once the save is done, the thread that completes
/// the promotion links the rules with writes held, before the node takes
/// its first write as a master.
#[test]
fn a_promotion_put_off_in_a_transaction_links_the_compactions() {
    let node = pending_replica_with("save-applying");
    let mut c = node.conn();
    let held = node.dir.join("failpoint.save-applying.1");
    assert!(!matches!(c.cmd(&["BGSAVE"]), V::Err(_)));
    wait_for_path(&held, "save-applying");
    promote_in_a_transaction(&mut c);
    assert!(held.exists(), "EXEC answered with the save held");
    assert_eq!(c.cmd(&["ROLE"]).arr()[0].s(), "master");
    assert!(refuses_writes(&mut c));
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);

    let_go(&node, "failpoint.save-applying.1");
    let deadline = Instant::now() + Duration::from_secs(20);
    while refuses_writes(&mut c) {
        assert!(
            Instant::now() < deadline,
            "the node stays a replica to writes"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_fixture_linked(&mut c);
    assert_eq!(
        samples(&mut c, "src", "3000", "3000"),
        [("3000".to_string(), "1".to_string())]
    );
}

/// A promotion inside a transaction, its links still to be made, followed
/// by `REPLICAOF host port` before its thread holds writes: the node is a
/// replica, and the thread then neither links nor makes it a master. Promoted
/// again while the first promotion's thread still waits, it ends that second
/// promotion only with the second's thread, which links.
#[test]
fn a_pending_promotion_undone_by_replicaof_stays_undone() {
    let node = pending_replica_with("ts-links-gate,ts-links-ended");
    let mut c = node.conn();
    promote_in_a_transaction(&mut c);
    let gate = |n: u32| format!("failpoint.ts-links-gate.{n}");
    let ended = |n: u32| format!("failpoint.ts-links-ended.{n}");
    wait_for_path(&node.dir.join(gate(1)), "the first linking thread");
    assert!(refuses_writes(&mut c));
    let nowhere = free_port().to_string();
    assert!(c.cmd(&["REPLICAOF", "127.0.0.1", &nowhere]).ok());
    let_go(&node, &gate(1));
    let_go(&node, &ended(1));
    assert_eq!(c.cmd(&["ROLE"]).arr()[0].s(), "slave");
    assert!(refuses_writes(&mut c));
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
    assert_eq!(ts_info(&mut c, "src", "rules"), V::Arr(vec![]));

    // Made a replica and promoted again while the first thread waits.
    promote_in_a_transaction(&mut c);
    wait_for_path(&node.dir.join(gate(2)), "the second linking thread");
    assert!(c.cmd(&["REPLICAOF", "127.0.0.1", &nowhere]).ok());
    promote_in_a_transaction(&mut c);
    wait_for_path(&node.dir.join(gate(3)), "the third linking thread");
    let_go(&node, &gate(2));
    let_go(&node, &ended(2));
    assert!(
        refuses_writes(&mut c),
        "ended by an earlier promotion's thread"
    );
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);
    let_go(&node, &gate(3));
    let_go(&node, &ended(3));
    assert_fixture_linked(&mut c);
    assert_eq!(c.cmd(&["TS.ADD", "src", "3000", "1"]).i(), 3000);
}

/// A promotion inside a transaction whose linking thread stops (a panic the
/// test injects while `inject.ts-links-panic-for-now` is there) ends all the
/// same. The node, a master with its links undecided, makes them later on a
/// thread of its own, with writes held, once that thread gets through; the
/// write it took meanwhile is kept.
#[test]
fn links_a_stopped_thread_left_undecided_are_made_later() {
    let node = pending_replica_with("ts-links-panic-for-now");
    let inject = node.dir.join("inject.ts-links-panic-for-now");
    std::fs::write(&inject, b"").unwrap();
    let mut c = node.conn();
    promote_in_a_transaction(&mut c);
    let deadline = Instant::now() + Duration::from_secs(20);
    while refuses_writes(&mut c) {
        assert!(
            Instant::now() < deadline,
            "the node stays a replica to writes"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(c.cmd(&["ROLE"]).arr()[0].s(), "master");
    // Tried again while the fault is there: still undecided.
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);

    std::fs::remove_file(&inject).unwrap();
    wait_for_source(&mut c, "dst", "src");
    assert_fixture_linked(&mut c);
    assert_eq!(
        samples(&mut c, "src", "3000", "3000"),
        [("3000".to_string(), "1".to_string())]
    );
}

/// The first write of a master started on a saved resync point, its links
/// undecided, links them on a thread of its own. A client renames the
/// source after that thread read the rules and before it holds writes: the
/// rule, on the renamed source, is linked all the same, and the links are
/// decided.
#[test]
fn a_source_renamed_before_the_links_are_made_is_linked() {
    let failpoints = "ts-links-gate,ts-links-ended";
    let image = std::fs::read(TS_RULES_1_1_3).unwrap();
    let old = OldMaster::start(image, Vec::new());
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let child = kividb(
        &dir,
        port,
        &["--replicaof", "127.0.0.1", &old.port.to_string()],
    )
    .stderr(Stdio::null())
    .env("KIVIDB_TEST_FAILPOINTS", failpoints)
    .spawn()
    .expect("could not start kividb");
    let mut node = Server { port, dir, child };
    let mut c = node.conn();
    wait_for_key(&mut c, "dst");
    assert!(c.cmd(&["SAVE"]).ok());
    node.child.kill().unwrap();
    node.child.wait().unwrap();
    let (child, port, _) = restart_verified(
        |port| {
            kividb(&node.dir, port, &[])
                .stderr(Stdio::null())
                .env("KIVIDB_TEST_FAILPOINTS", failpoints)
                .spawn()
                .expect("could not restart kividb")
        },
        node.port,
    );
    node.child = child;
    node.port = port;
    let mut c = node.conn();

    assert!(c.cmd(&["SET", "x", "1"]).ok());
    wait_for_path(
        &node.dir.join("failpoint.ts-links-gate.1"),
        "the first write's linking thread",
    );
    assert!(c.cmd(&["RENAME", "src", "src3"]).ok());
    let_go(&node, "failpoint.ts-links-gate.1");
    let_go(&node, "failpoint.ts-links-ended.1");
    assert_eq!(ts_info(&mut c, "dst", "sourceKey").s(), "src3");
    assert_eq!(ts_info(&mut c, "src3", "rules"), fixture_rule());
    assert!(c.cmd(&["SAVE"]).ok());
    let saved = std::fs::read(node.dir.join("dump.kdb")).unwrap();
    assert!(!saved.ends_with(UNDECIDED_SECTION));
}

/// The first write of a master started on a saved resync point, its links
/// undecided, links them on a thread of its own. Before that thread holds
/// writes, the node is made a replica, sent a dataset with a rule kept as
/// 1.1 kept it, and promoted inside a transaction whose thread stops: the
/// first thread, let go then, links the rule of the dataset the node has,
/// not the rule it read before (from `src2`, a source that dataset has not).
#[test]
fn the_first_writes_linking_thread_links_the_dataset_the_node_has() {
    let failpoints = "ts-links-gate,ts-links-ended,ts-links-panic-for-now";
    let image = std::fs::read(TS_RULES_1_1_3).unwrap();
    // Undecided links: the fixture's rule, on a source of another name.
    let first = OldMaster::start(image.clone(), resp(&["RENAME", "src", "src2"]));
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let child = kividb(
        &dir,
        port,
        &["--replicaof", "127.0.0.1", &first.port.to_string()],
    )
    .stderr(Stdio::null())
    .env("KIVIDB_TEST_FAILPOINTS", failpoints)
    .spawn()
    .expect("could not start kividb");
    let mut node = Server { port, dir, child };
    let mut c = node.conn();
    wait_for_key(&mut c, "src2");
    assert_eq!(c.cmd(&["EXISTS", "src"]), V::Int(0));
    assert!(c.cmd(&["SAVE"]).ok());
    let saved = std::fs::read(node.dir.join("dump.kdb")).unwrap();
    assert!(saved.ends_with(UNDECIDED_SECTION));
    node.child.kill().unwrap();
    node.child.wait().unwrap();
    let (child, port, _) = restart_verified(
        |port| {
            kividb(&node.dir, port, &[])
                .stderr(Stdio::null())
                .env("KIVIDB_TEST_FAILPOINTS", failpoints)
                .spawn()
                .expect("could not restart kividb")
        },
        node.port,
    );
    node.child = child;
    node.port = port;
    let mut c = node.conn();

    let gate = |n: u32| format!("failpoint.ts-links-gate.{n}");
    let ended = |n: u32| format!("failpoint.ts-links-ended.{n}");
    assert!(c.cmd(&["SET", "x", "1"]).ok());
    wait_for_path(&node.dir.join(gate(1)), "the first write's linking thread");

    let second = OldMaster::start(image, Vec::new());
    assert!(
        c.cmd(&["REPLICAOF", "127.0.0.1", &second.port.to_string()])
            .ok()
    );
    wait_for_key(&mut c, "src");
    let inject = node.dir.join("inject.ts-links-panic-for-now");
    std::fs::write(&inject, b"").unwrap();
    promote_in_a_transaction(&mut c);
    let_go(&node, &gate(2));
    let_go(&node, &ended(1));
    std::fs::remove_file(&inject).unwrap();
    assert_eq!(c.cmd(&["ROLE"]).arr()[0].s(), "master");
    assert_eq!(ts_info(&mut c, "dst", "sourceKey"), V::Nil);

    let_go(&node, &gate(1));
    let_go(&node, &ended(2));
    assert_fixture_linked(&mut c);
}

/// A 1.1 pair upgraded replica first. The replica, sent the old master's
/// data, links nothing, saves, and is promoted: it links the compactions
/// then. The old master, upgraded and started as the new master's replica
/// on its own 1.1 snapshot, is sent the links. Each keeps them through a
/// save and a start as a master.
#[test]
fn a_1_1_pair_upgraded_replica_first_keeps_its_compactions() {
    let image = std::fs::read(TS_RULES_1_1_3).unwrap();
    let old = OldMaster::start(image, Vec::new()).port;
    let mut promoted = start_on(
        &tempfile::tempdir().unwrap().keep(),
        free_port(),
        &["--replicaof", "127.0.0.1", &old.to_string()],
    );
    let mut p = promoted.conn();
    wait_for_key(&mut p, "dst");
    assert!(p.cmd(&["SAVE"]).ok());
    assert!(p.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
    assert_fixture_linked(&mut p);

    let mut upgraded = start_on(
        &dir_with(TS_RULES_1_1_3),
        free_port(),
        &["--replicaof", "127.0.0.1", &promoted.port.to_string()],
    );
    let mut u = upgraded.conn();
    // It answers from its own files, then `LOADING` while the full sync puts
    // the promoted node's dataset in their place: compared once it has it.
    wait_for_link(&mut u);
    assert_eq!(p.cmd(&["TS.ADD", "src", "61000", "30"]).i(), 61000);
    let want = series_state(&mut p);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let linked = matches!(ts_info_or_nil(&mut u, "dst"), V::Str(ref source) if source == "src");
        if linked && series_state(&mut u) == want {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the upgraded node never took the links"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    for node in [&mut promoted, &mut upgraded] {
        let mut c = node.conn();
        assert!(c.cmd(&["SAVE"]).ok());
        node.child.kill().unwrap();
        node.child.wait().unwrap();
        node.restart_with(&[]);
        let mut c = node.conn();
        assert_fixture_linked(&mut c);
        assert_eq!(
            samples(&mut c, "dst", "-", "+"),
            [("0".to_string(), "15".to_string())]
        );
    }
}

/// A replica takes from its master's stream what 1.3.0 took from a client
/// and this version may refuse one: an infinite component in a `VADD`, and
/// any value of `PHONETIC`. It then holds what its master holds.
#[test]
fn a_replica_takes_a_vadd_and_a_phonetic_of_1_3_0() {
    let stream = [
        resp(&["SELECT", "0"]),
        resp(&["VADD", "vs", "VALUES", "2", "inf", "0", "a"]),
        resp(&["VADD", "vs", "VALUES", "2", "1", "0", "b"]),
        resp(&[
            "FT.CREATE",
            "old",
            "ON",
            "HASH",
            "SCHEMA",
            "x",
            "TEXT",
            "PHONETIC",
            "dm:xx",
        ]),
        resp(&[
            "FT.ALTER", "old", "SCHEMA", "ADD", "y", "TEXT", "PHONETIC", "xx",
        ]),
        resp(&["HSET", "doc", "x", "hello", "y", "bye"]),
    ]
    .concat();
    let image = std::fs::read(TS_RULES_1_1_3).unwrap();
    let master = OldMaster::start(image, stream);
    let replica = start_on(
        &tempfile::tempdir().unwrap().keep(),
        free_port(),
        &["--replicaof", "127.0.0.1", &master.port.to_string()],
    );
    let mut c = replica.conn();
    wait_for_key(&mut c, "doc");
    assert_eq!(c.cmd(&["VCARD", "vs"]), V::Int(2));
    for word in ["hello", "bye"] {
        let found = c.cmd(&["FT.SEARCH", "old", word, "NOCONTENT"]);
        assert_eq!(
            found,
            V::Arr(vec![V::Int(1), V::Str("doc".into())]),
            "{word}"
        );
    }
}

/// `TS.INFO key`'s source, or nil while the node is loading or has no such
/// series.
fn ts_info_or_nil(c: &mut Conn, key: &str) -> V {
    match c.cmd(&["TS.INFO", key]) {
        V::Arr(_) => ts_info(c, key, "sourceKey"),
        _ => V::Nil,
    }
}
