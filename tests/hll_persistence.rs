#![allow(clippy::disallowed_methods)]
// HyperLogLogs of each encoding through restarts, AOF replay, replicas, RESTORE and format changes.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{restart_verified, start_verified};

const LEGACY_HLL_ABC: &[u8] = include_bytes!("fixtures/kividb-legacy-hll-abc.bin");

#[derive(Debug, Clone, PartialEq)]
enum V {
    Str(String),
    Bulk(Vec<u8>),
    Err(String),
    Int(i64),
    Arr(Vec<V>),
    Nil,
}

impl V {
    fn s(&self) -> String {
        match self {
            V::Str(s) | V::Err(s) => s.clone(),
            V::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
            other => panic!("not a string: {other:?}"),
        }
    }
    fn i(&self) -> i64 {
        match self {
            V::Int(n) => *n,
            other => panic!("not an integer: {other:?}"),
        }
    }
    fn bulk(&self) -> &[u8] {
        match self {
            V::Bulk(b) => b,
            other => panic!("not a bulk string: {other:?}"),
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

    fn cmd<A: AsRef<str>>(&mut self, args: &[A]) -> V {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_ref().as_bytes()).collect();
        self.cmd_bytes(&args)
    }

    /// One command, asked again for up to 10 s while the server answers `LOADING`.
    fn cmd_bytes(&mut self, args: &[&[u8]]) -> V {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut buf = format!("*{}\r\n", args.len()).into_bytes();
            for a in args {
                buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
                buf.extend_from_slice(a);
                buf.extend_from_slice(b"\r\n");
            }
            self.writer.write_all(&buf).unwrap();
            let reply = self.read();
            match &reply {
                V::Err(e) if e.starts_with("LOADING") && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return reply,
            }
        }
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
                V::Bulk(data)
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

    fn info(&mut self, section: &str, field: &str) -> String {
        let reply = self.cmd(&["INFO", section]).s();
        reply
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{field}:")))
            .unwrap_or_else(|| panic!("no {field} in INFO {section}"))
            .trim()
            .to_string()
    }
}

fn spawn(bin: &Path, dir: &Path, port: u16, extra: &[String]) -> Child {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("server.log"))
        .unwrap();
    let mut command = Command::new(bin);
    command.current_dir(dir).args([
        "--port",
        &port.to_string(),
        "--bind",
        "127.0.0.1",
        "--threads",
        "4",
        "--configfile",
        "kividb.conf",
    ]);
    if let Ok(model) = std::env::var("KIVIDB_TEST_IO_MODEL") {
        command.args(["--io-model", &model]);
    }
    // 1.2 has no such flag.
    if bin == this_bin() {
        command.args(["--enable-debug-command", "yes"]);
    }
    command
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

fn this_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kividb"))
}

/// The 1.2 or 1.3 release, from `KIVIDB_1_2_BIN` or `KIVIDB_1_3_BIN`: never skipped.
fn old_bin(release: &str) -> PathBuf {
    let var = format!("KIVIDB_{}_BIN", release.replace('.', "_"));
    let bin = std::env::var(&var)
        .unwrap_or_else(|_| panic!("{var} must name a KiviDB {release} release binary"));
    // Absolute, as the server is started in its own directory.
    let bin = std::fs::canonicalize(&bin).unwrap_or_else(|e| panic!("{var}={bin}: {e}"));
    let out = Command::new(&bin)
        .arg("--version")
        .output()
        .unwrap_or_else(|e| panic!("{} does not run: {e}", bin.display()));
    let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(
        version.starts_with(&format!("kividb {release}.")),
        "{} is {version:?}, not a {release} release",
        bin.display()
    );
    bin
}

struct Server {
    port: u16,
    dir: PathBuf,
    /// Removed with the server, unless a test failed: then kept for its log.
    tmp: Option<tempfile::TempDir>,
    child: Child,
    bin: PathBuf,
    args: Vec<String>,
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        Self::start_bin(this_bin(), tempfile::tempdir().unwrap(), extra)
    }

    /// Started with an empty `kividb.conf`, which `CONFIG REWRITE` needs.
    fn start_with_config_file(extra: &[&str]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("kividb.conf"), "").unwrap();
        Self::start_bin(this_bin(), tmp, extra)
    }

    fn start_bin(bin: PathBuf, tmp: tempfile::TempDir, extra: &[&str]) -> Self {
        let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        let dir = tmp.path().to_path_buf();
        // Verified to be the process started: see tests/common/mod.rs.
        let (child, port) = start_verified(|port| spawn(&bin, &dir, port, &args));
        let mut server = Server {
            port,
            dir,
            tmp: Some(tmp),
            child,
            bin,
            args,
        };
        server.wait_up();
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("server.log")).unwrap_or_default()
    }

    fn shutdown(&mut self) {
        let mut c = self.conn();
        let _ = c.writer.write_all(b"*1\r\n$8\r\nSHUTDOWN\r\n");
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "the server did not shut down");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// No final save: only the AOF can bring writes back.
    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn restart(&mut self) {
        assert!(self.child.try_wait().unwrap().is_some(), "still running");
        let (child, port, _) = restart_verified(
            |port| spawn(&self.bin, &self.dir, port, &self.args),
            self.port,
        );
        self.child = child;
        self.port = port;
        self.wait_up();
    }

    /// Started again on the same files, as another binary or with other arguments.
    fn restart_as(&mut self, bin: PathBuf, extra: &[&str]) {
        self.bin = bin;
        self.args = extra.iter().map(|s| s.to_string()).collect();
        self.restart();
    }

    fn wait_up(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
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
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("the server exited ({status}):\n{}", self.log());
            }
            assert!(Instant::now() < deadline, "the server did not come up");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if std::thread::panicking()
            && let Some(tmp) = self.tmp.take()
        {
            let kept = tmp.keep();
            eprintln!("kept {} for its server.log", kept.display());
        }
    }
}

fn wait_until(what: &str, secs: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_caught_up(master: &mut Conn, replica: &mut Conn) {
    wait_until("the replica's link to come up", 30, || {
        replica.info("replication", "master_link_status") == "up"
    });
    wait_until("the replica to catch up", 60, || {
        let offset = master.info("replication", "master_repl_offset");
        replica.info("replication", "slave_repl_offset") == offset
    });
}

fn rewrite(c: &mut Conn) {
    assert!(!matches!(c.cmd(&["BGREWRITEAOF"]), V::Err(_)));
    wait_until("the rewrite", 30, || {
        c.info("persistence", "aof_rewrite_in_progress") == "0"
            && c.info("persistence", "aof_last_bgrewrite_status") == "ok"
    });
}

const SPARSE: [&str; 4] = ["small", "medium", "merged", "empty"];

const KEYS: [&str; 9] = [
    "small", "medium", "promoted", "merged", "mixed", "empty", "legacy", "grows:1", "grows:2",
];

fn pfadd(c: &mut Conn, key: &str, elements: &[&str]) -> V {
    let mut args = vec!["PFADD", key];
    args.extend_from_slice(elements);
    c.cmd(&args)
}

fn pfadd_many(c: &mut Conn, key: &str, prefix: &str, count: usize) {
    let elements: Vec<String> = (0..count).map(|n| format!("{prefix}:{n}")).collect();
    for chunk in elements.chunks(100) {
        let mut args = vec!["PFADD", key];
        args.extend(chunk.iter().map(String::as_str));
        assert!(!matches!(c.cmd(&args), V::Err(_)), "PFADD {key}");
    }
}

fn get(c: &mut Conn, key: &str) -> Vec<u8> {
    c.cmd(&["GET", key]).bulk().to_vec()
}

fn is_sparse(value: &[u8]) -> bool {
    value[4] == 1 && value.len() < 12304
}

/// Every encoding a redis-sparse node writes, and a legacy value it keeps legacy.
fn populate(c: &mut Conn) {
    assert_eq!(pfadd(c, "small", &["a", "b", "c"]).i(), 1);
    pfadd_many(c, "medium", "m", 300);
    pfadd_many(c, "promoted", "p", 3000);
    assert_eq!(c.cmd(&["PFMERGE", "merged", "small", "medium"]).s(), "OK");
    assert_eq!(c.cmd(&["PFMERGE", "mixed", "small", "promoted"]).s(), "OK");
    assert_eq!(c.cmd(&["PFADD", "empty"]).i(), 1);
    assert_eq!(c.cmd_bytes(&[b"SET", b"legacy", LEGACY_HLL_ABC]).s(), "OK");
    assert_eq!(pfadd(c, "legacy", &["d"]).i(), 1);
    for (key, encoding) in [
        ("small", "sparse"),
        ("medium", "sparse"),
        ("promoted", "dense"),
        ("merged", "sparse"),
        ("mixed", "dense"),
        ("empty", "sparse"),
    ] {
        assert_eq!(c.cmd(&["PFDEBUG", "ENCODING", key]).s(), encoding, "{key}");
    }
    let legacy = get(c, "legacy");
    assert_eq!((legacy[4], legacy.len()), (1, 12304), "legacy stays legacy");
}

/// Streamed writes: no-ops, growth, a promotion, merges and a raw byte change.
fn write_more(c: &mut Conn, round: &str) {
    assert_eq!(pfadd(c, "small", &["a"]).i(), 0);
    pfadd_many(c, "medium", &format!("{round}:m"), 50);
    pfadd_many(c, &format!("grows:{round}"), "g", 3000);
    assert_eq!(c.cmd(&["PFMERGE", "merged", "small", "medium"]).s(), "OK");
    assert_eq!(c.cmd(&["PFMERGE", "mixed", "merged", "promoted"]).s(), "OK");
    assert_eq!(pfadd(c, "empty", &[round]).i(), 1);
    assert!(!matches!(
        c.cmd_bytes(&[b"SETRANGE", b"small", b"15", b"\x80"]),
        V::Err(_)
    ));
    assert_eq!(pfadd(c, "small", &[&format!("{round}:s")]).i(), 1);
    assert_eq!(pfadd(c, "legacy", &[&format!("{round}:l")]).i(), 1);
    assert_eq!(c.cmd(&["PFDEBUG", "ENCODING", "medium"]).s(), "sparse");
    let grown = format!("grows:{round}");
    assert_eq!(c.cmd(&["PFDEBUG", "ENCODING", &grown]).s(), "dense");
}

fn count_all(c: &mut Conn) {
    for key in KEYS {
        if c.cmd(&["EXISTS", key]).i() == 1 {
            assert!(c.cmd(&["PFCOUNT", key]).i() >= 0, "{key}");
        }
    }
}

/// What a restart, a replay or a sync must keep, digests included.
/// `DEBUG DIGEST-VALUE key`, checked to be a digest: two errors would compare equal.
fn digest(c: &mut Conn, key: &str) -> V {
    let reply = c.cmd(&["DEBUG", "DIGEST-VALUE", key]);
    assert!(
        matches!(&reply, V::Arr(digests) if matches!(&digests[..], [V::Bulk(d)] if d.len() == 40)),
        "DEBUG DIGEST-VALUE {key}: {reply:?}"
    );
    reply
}

fn capture(c: &mut Conn, keys: &[&str]) -> Vec<(String, V)> {
    let mut seen = vec![];
    for &key in keys {
        for args in [
            ["GET", key].as_slice(),
            &["DUMP", key],
            &["PFDEBUG", "ENCODING", key],
            &["PFDEBUG", "GETREG", key],
        ] {
            seen.push((args.join(" "), c.cmd(args)));
        }
        seen.push((format!("DEBUG DIGEST-VALUE {key}"), digest(c, key)));
    }
    seen
}

/// Names the first reply that differs, instead of dumping both.
fn assert_same(a: &[(String, V)], b: &[(String, V)], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}");
    for ((name, x), (_, y)) in a.iter().zip(b) {
        assert!(x == y, "{what}: {name} differs");
    }
}

/// `counted` is `stale` with its cached count filled in, and nothing else changed.
fn assert_only_the_count_differs(counted: &[u8], stale: &[u8], count: i64, what: &str) {
    assert_eq!(counted.len(), stale.len(), "{what}");
    assert_eq!(counted[..8], stale[..8], "{what}");
    assert_eq!(counted[16..], stale[16..], "{what}");
    assert_ne!(
        stale[15] & 0x80,
        0,
        "{what}: the stale count is marked stale"
    );
    assert_eq!(counted[8..16], count.to_le_bytes(), "{what}");
}

#[test]
fn a_snapshot_keeps_each_encoding_and_the_cached_counts() {
    let mut server = Server::start(&["--hll-write-format", "redis-sparse"]);
    let mut c = server.conn();
    populate(&mut c);
    count_all(&mut c);
    let before = capture(&mut c, &KEYS);
    assert_eq!(c.cmd(&["SAVE"]).s(), "OK");
    server.shutdown();
    server.restart();
    assert_same(&capture(&mut server.conn(), &KEYS), &before, "restart");
}

#[test]
fn an_aof_replay_writes_the_same_bytes() {
    let mut server = Server::start(&["--aof", "--hll-write-format", "redis-sparse"]);
    let mut c = server.conn();
    populate(&mut c);
    write_more(&mut c, "1");
    let before = capture(&mut c, &KEYS);
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_same(&capture(&mut c, &KEYS), &before, "replay");

    // A PFCOUNT is not logged: a replay leaves the count stale, sparse or dense.
    let mut stale = vec![];
    for key in ["small", "promoted"] {
        let value = get(&mut c, key);
        let count = c.cmd(&["PFCOUNT", key]).i();
        assert_only_the_count_differs(&get(&mut c, key), &value, count, key);
        stale.push((key, value, digest(&mut c, key)));
    }
    server.kill();
    server.restart();
    let mut c = server.conn();
    for (key, value, before) in stale {
        assert_eq!(get(&mut c, key), value, "{key}");
        assert_eq!(digest(&mut c, key), before, "{key}");
    }
}

#[test]
fn replicas_get_the_same_bytes_by_full_and_partial_sync() {
    let master = Server::start(&["--hll-write-format", "redis-sparse"]);
    let mut m = master.conn();
    populate(&mut m);
    count_all(&mut m);
    let port = master.port.to_string();
    let replica = Server::start(&[
        "--hll-write-format",
        "redis-sparse",
        "--replicaof",
        "127.0.0.1",
        &port,
    ]);
    let mut r = replica.conn();
    wait_caught_up(&mut m, &mut r);
    // The snapshot carries the master's cached counts too.
    assert_same(
        &capture(&mut r, &KEYS),
        &capture(&mut m, &KEYS),
        "full sync",
    );

    write_more(&mut m, "1");
    wait_caught_up(&mut m, &mut r);
    assert_same(&capture(&mut r, &KEYS), &capture(&mut m, &KEYS), "streamed");

    let partial: u64 = m.info("stats", "sync_partial_ok").parse().unwrap();
    assert!(!matches!(
        r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
        V::Err(_)
    ));
    write_more(&mut m, "2");
    wait_until("the replica to be continued", 30, || {
        m.info("stats", "sync_partial_ok").parse::<u64>().unwrap() > partial
    });
    wait_caught_up(&mut m, &mut r);
    assert_eq!(m.info("stats", "sync_full"), "1");
    assert_same(
        &capture(&mut r, &KEYS),
        &capture(&mut m, &KEYS),
        "continued",
    );
}

// Pins today's behaviour: a PFCOUNT fills the cache on its own node only.
#[test]
fn a_pfcount_on_the_master_fills_only_the_masters_cached_count() {
    let master = Server::start(&["--hll-write-format", "redis-sparse"]);
    let port = master.port.to_string();
    let replica = Server::start(&[
        "--hll-write-format",
        "redis-sparse",
        "--replicaof",
        "127.0.0.1",
        &port,
    ]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_caught_up(&mut m, &mut r);
    populate(&mut m);
    wait_caught_up(&mut m, &mut r);
    assert_same(&capture(&mut r, &KEYS), &capture(&mut m, &KEYS), "streamed");

    let counted = ["small", "merged", "empty", "promoted", "legacy"];
    for key in counted {
        let count = m.cmd(&["PFCOUNT", key]).i();
        wait_caught_up(&mut m, &mut r);
        let what = format!("{key} after a PFCOUNT on the master");
        assert_only_the_count_differs(&get(&mut m, key), &get(&mut r, key), count, &what);
        assert_ne!(m.cmd(&["DUMP", key]), r.cmd(&["DUMP", key]), "{what}");
        for args in [
            ["PFDEBUG", "ENCODING", key].as_slice(),
            &["PFDEBUG", "GETREG", key],
        ] {
            assert_eq!(m.cmd(args), r.cmd(args), "{what}: {}", args.join(" "));
        }
        assert_eq!(digest(&mut m, key), digest(&mut r, key), "{what}: digest");
    }

    for key in counted {
        r.cmd(&["PFCOUNT", key]);
    }
    assert_same(
        &capture(&mut r, &KEYS),
        &capture(&mut m, &KEYS),
        "both counted",
    );
}

/// A no-op keeps an imported sparse value; a changing write makes it Redis dense.
fn assert_kept_until_changed(c: &mut Conn, key: &str, present: &[&str], reference: &str) {
    let imported = get(c, key);
    assert!(is_sparse(&imported), "{key} arrives sparse");
    assert_eq!(pfadd(c, key, present).i(), 0, "{key}");
    assert_eq!(get(c, key), imported, "{key}: a no-op keeps the bytes");
    assert_eq!(pfadd(c, key, &["z"]).i(), 1, "{key}");
    let written = get(c, key);
    assert_eq!((written[4], written.len()), (0, 12304), "{key}");
    assert_eq!(
        c.cmd(&["PFDEBUG", "GETREG", key]),
        c.cmd(&["PFDEBUG", "GETREG", reference]),
        "{key}"
    );
}

const PRESENT: [&[&str]; 4] = [&["a"], &["m:0"], &["m:1", "b"], &[]];

#[test]
fn legacy_and_redis_nodes_keep_imported_sparse_values_until_a_register_changes() {
    for format in ["legacy", "redis"] {
        let mut server = Server::start(&["--hll-write-format", "redis-sparse"]);
        let mut c = server.conn();
        populate(&mut c);
        let mut dumps = vec![];
        for key in SPARSE {
            let reference = format!("{key}:with-z");
            assert_eq!(c.cmd(&["COPY", key, &reference]).i(), 1);
            assert_eq!(pfadd(&mut c, &reference, &["z"]).i(), 1, "{key}");
            assert!(is_sparse(&get(&mut c, &reference)));
            dumps.push((c.cmd(&["DUMP", key]), c.cmd(&["DUMP", &reference])));
        }

        assert_eq!(c.cmd(&["SAVE"]).s(), "OK");
        server.shutdown();
        server.restart_as(this_bin(), &["--hll-write-format", format]);
        let mut c = server.conn();
        for (key, present) in SPARSE.iter().zip(PRESENT) {
            assert_kept_until_changed(&mut c, key, present, &format!("{key}:with-z"));
        }

        for ((key, present), (dump, _)) in SPARSE.iter().zip(PRESENT).zip(&dumps) {
            let restored = format!("restored:{key}");
            let reply = c.cmd_bytes(&[b"RESTORE", restored.as_bytes(), b"0", dump.bulk()]);
            assert_eq!(reply.s(), "OK");
            assert_kept_until_changed(&mut c, &restored, present, &format!("{key}:with-z"));
        }

        // Unlike PFADD, PFMERGE writes dense here even when no register changes.
        for (key, (dump, _)) in SPARSE.iter().zip(&dumps) {
            let source = format!("source:{key}");
            let reply = c.cmd_bytes(&[b"RESTORE", source.as_bytes(), b"0", dump.bulk()]);
            assert_eq!(reply.s(), "OK");
            let registers = c.cmd(&["PFDEBUG", "GETREG", &source]);
            let created = format!("created:{key}");
            assert_eq!(c.cmd(&["PFMERGE", &created, &source]).s(), "OK");
            assert_eq!(c.cmd(&["PFMERGE", &source]).s(), "OK");
            for merged in [&created, &source] {
                let written = get(&mut c, merged);
                assert_eq!(
                    (written[4], written.len()),
                    (0, 12304),
                    "{merged} in {format}"
                );
                assert_eq!(c.cmd(&["PFDEBUG", "GETREG", merged]), registers, "{merged}");
            }
        }

        let master = Server::start(&["--hll-write-format", format]);
        let port = master.port.to_string();
        let replica = Server::start(&[
            "--hll-write-format",
            format,
            "--replicaof",
            "127.0.0.1",
            &port,
        ]);
        let (mut m, mut r) = (master.conn(), replica.conn());
        wait_caught_up(&mut m, &mut r);
        for (key, (dump, reference_dump)) in SPARSE.iter().zip(&dumps) {
            let reference = format!("{key}:with-z");
            for (name, payload) in [(*key, dump), (reference.as_str(), reference_dump)] {
                let reply = m.cmd_bytes(&[b"RESTORE", name.as_bytes(), b"0", payload.bulk()]);
                assert_eq!(reply.s(), "OK");
            }
        }
        for (key, present) in SPARSE.iter().zip(PRESENT) {
            let imported = get(&mut m, key);
            assert_eq!(pfadd(&mut m, key, present).i(), 0, "{key}");
            wait_caught_up(&mut m, &mut r);
            assert_eq!(
                get(&mut r, key),
                imported,
                "{key} in {format}: the replica keeps it"
            );
            assert_eq!(pfadd(&mut m, key, &["z"]).i(), 1, "{key}");
            wait_caught_up(&mut m, &mut r);
            let written = get(&mut r, key);
            assert_eq!((written[4], written.len()), (0, 12304), "{key} in {format}");
            assert_eq!(written, get(&mut m, key), "{key} in {format}");
            let reference = format!("{key}:with-z");
            assert_eq!(
                r.cmd(&["PFDEBUG", "GETREG", key]),
                r.cmd(&["PFDEBUG", "GETREG", &reference]),
                "{key} in {format}"
            );
        }
    }
}

/// The order PERSISTENCE.md gives: writes paused, replicas caught up, checkpoints, then the setting.
fn switch_to_redis_sparse(m: &mut Conn, r: &mut Conn) {
    let run_ids = (m.info("server", "run_id"), r.info("server", "run_id"));
    assert_eq!(m.cmd(&["CLIENT", "PAUSE", "60000", "WRITE"]).s(), "OK");
    wait_caught_up(m, r);
    rewrite(m);
    rewrite(r);
    for c in [&mut *r, &mut *m] {
        let reply = c.cmd(&["CONFIG", "SET", "hll-write-format", "redis-sparse"]);
        assert_eq!(reply.s(), "OK");
        assert_eq!(c.cmd(&["CONFIG", "REWRITE"]).s(), "OK");
        let reply = c.cmd(&["CONFIG", "GET", "hll-write-format"]);
        assert_eq!(reply.arr()[1].s(), "redis-sparse");
    }
    assert_eq!(
        (m.info("server", "run_id"), r.info("server", "run_id")),
        run_ids
    );
    assert_eq!(m.cmd(&["CLIENT", "UNPAUSE"]).s(), "OK");
}

#[test]
fn a_checkpoint_first_switch_to_redis_sparse_survives_a_crash_of_both_nodes() {
    let mut master = Server::start_with_config_file(&["--aof"]);
    let port = master.port.to_string();
    let mut replica = Server::start_with_config_file(&["--aof", "--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_caught_up(&mut m, &mut r);
    let before: Vec<String> = (0..20).map(|n| format!("before:{n}")).collect();
    let after: Vec<String> = (0..20).map(|n| format!("after:{n}")).collect();
    for key in &before {
        pfadd_many(&mut m, key, key, 10);
    }

    switch_to_redis_sparse(&mut m, &mut r);

    for (old, new) in before.iter().zip(&after) {
        pfadd_many(&mut m, new, new, 10);
        pfadd_many(&mut m, old, new, 10);
    }
    wait_caught_up(&mut m, &mut r);
    for (old, new) in before.iter().zip(&after) {
        let value = get(&mut m, old);
        assert_eq!((value[4], value.len()), (1, 12304), "{old} stays legacy");
        assert!(is_sparse(&get(&mut m, new)), "{new}");
    }
    let keys: Vec<&str> = before.iter().chain(&after).map(String::as_str).collect();
    let want = capture(&mut m, &keys);
    assert_same(&capture(&mut r, &keys), &want, "replica");

    master.kill();
    replica.kill();
    master.restart();
    // The master's port as it is now: a restart can have moved it.
    let port = master.port.to_string();
    replica.restart_as(this_bin(), &["--aof", "--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    assert_same(&capture(&mut m, &keys), &want, "master replayed");
    wait_caught_up(&mut m, &mut r);
    assert_same(&capture(&mut r, &keys), &want, "replica restarted");
}

#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn a_1_2_node_reads_sparse_values_and_writes_them_dense() {
    an_older_node_reads_sparse_values_and_writes_them_dense("1.2");
}

#[test]
#[ignore = "needs a 1.3 binary in KIVIDB_1_3_BIN"]
fn a_1_3_node_reads_sparse_values_and_writes_them_dense() {
    an_older_node_reads_sparse_values_and_writes_them_dense("1.3");
}

/// An older release reads what redis-sparse writes, by snapshot and RESTORE, and writes it dense.
fn an_older_node_reads_sparse_values_and_writes_them_dense(release: &str) {
    let mut server = Server::start(&["--hll-write-format", "redis-sparse"]);
    let mut c = server.conn();
    populate(&mut c);
    let mut saved = vec![];
    for key in &KEYS[..7] {
        // Counted on a copy, so the saved value keeps its stale count.
        let copy = format!("count:{key}");
        assert_eq!(c.cmd(&["COPY", key, &copy]).i(), 1);
        saved.push((*key, get(&mut c, key), c.cmd(&["PFCOUNT", &copy]).i()));
    }
    let mut dumps = vec![];
    for key in SPARSE {
        let reference = format!("{key}:with-z");
        assert_eq!(c.cmd(&["COPY", key, &reference]).i(), 1);
        assert_eq!(pfadd(&mut c, &reference, &["z"]).i(), 1, "{key}");
        dumps.push(c.cmd(&["DUMP", key]));
    }
    assert_eq!(c.cmd(&["SAVE"]).s(), "OK");
    server.shutdown();

    server.restart_as(old_bin(release), &[]);
    let mut c = server.conn();
    for (key, value, count) in saved {
        assert_eq!(get(&mut c, key), value, "{key}");
        assert_eq!(c.cmd(&["PFCOUNT", key]).i(), count, "{key}");
    }
    for ((key, present), dump) in SPARSE.iter().zip(PRESENT).zip(&dumps) {
        let restored = format!("restored:{key}");
        let reply = c.cmd_bytes(&[b"RESTORE", restored.as_bytes(), b"0", dump.bulk()]);
        assert_eq!(reply.s(), "OK", "{key}");
        assert_kept_until_changed(&mut c, &restored, present, &format!("{key}:with-z"));
    }
}

#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn a_1_2_replica_of_a_redis_sparse_master_writes_changed_values_dense() {
    an_older_replica_of_a_redis_sparse_master_writes_changed_values_dense("1.2");
}

#[test]
#[ignore = "needs a 1.3 binary in KIVIDB_1_3_BIN"]
fn a_1_3_replica_of_a_redis_sparse_master_writes_changed_values_dense() {
    an_older_replica_of_a_redis_sparse_master_writes_changed_values_dense("1.3");
}

/// Why sparse writes wait for every node: an older replica writes changed values dense.
fn an_older_replica_of_a_redis_sparse_master_writes_changed_values_dense(release: &str) {
    let master = Server::start(&["--hll-write-format", "redis-sparse"]);
    let mut m = master.conn();
    populate(&mut m);
    let port = master.port.to_string();
    let replica = Server::start_bin(
        old_bin(release),
        tempfile::tempdir().unwrap(),
        &["--replicaof", "127.0.0.1", &port],
    );
    let mut r = replica.conn();
    wait_caught_up(&mut m, &mut r);
    for key in &KEYS[..7] {
        assert_eq!(get(&mut r, key), get(&mut m, key), "{key} by full sync");
    }
    for (key, present) in SPARSE.iter().zip(PRESENT) {
        assert_eq!(pfadd(&mut m, key, present).i(), 0, "{key}");
        wait_caught_up(&mut m, &mut r);
        assert_eq!(get(&mut r, key), get(&mut m, key), "{key} after a no-op");
        assert_eq!(pfadd(&mut m, key, &["z"]).i(), 1, "{key}");
        wait_caught_up(&mut m, &mut r);
        assert!(is_sparse(&get(&mut m, key)), "{key}");
        let written = get(&mut r, key);
        assert_eq!((written[4], written.len()), (0, 12304), "{key}");
        assert_eq!(
            m.cmd(&["PFDEBUG", "GETREG", key]),
            r.cmd(&["PFDEBUG", "GETREG", key]),
            "{key}"
        );
    }
}
