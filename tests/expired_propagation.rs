#![allow(clippy::disallowed_methods)]
// A key that goes for its time, as the AOF and replicas see it.
//
// Only the master deletes a key for its time, and it sends the deletion on
// (`UNLINK`, or `DEL` with `lazyfree-lazy-expire no`) before any write that
// needs the key gone. A replay of the AOF, and a replica, apply that stream
// and never decide by their own clock that a key is gone: `SET k 5 PXAT t`
// and an `INCR k` the master ran while `k` lived, replayed after `t`, used
// to come back as a `k` of 1 with no time to live that the master never had.
//
// Each test runs its own servers, as processes: an AOF is replayed by a
// restart, and a replica is held back by stopping its process.
//
// The I/O model is the platform's own unless `KIVIDB_TEST_IO_MODEL` says.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod common;
use common::{free_port, restart_verified};

#[derive(Debug, Clone, PartialEq)]
enum V {
    Simple(String),
    Error(String),
    Int(i64),
    Bulk(Vec<u8>),
    Array(Vec<V>),
    Nil,
}

impl V {
    fn int(&self) -> i64 {
        match self {
            V::Int(n) => *n,
            other => panic!("not an integer: {other:?}"),
        }
    }

    fn text(&self) -> Option<String> {
        match self {
            V::Bulk(b) => Some(String::from_utf8_lossy(b).into_owned()),
            V::Simple(s) => Some(s.clone()),
            V::Nil => None,
            other => panic!("not a string: {other:?}"),
        }
    }
}

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(20);
        let stream = loop {
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                break stream;
            }
            assert!(Instant::now() < deadline, "no server on {port}");
            thread::sleep(Duration::from_millis(20));
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    fn encode(args: &[&str]) -> Vec<u8> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n{arg}\r\n", arg.len()).as_bytes());
        }
        buf
    }

    /// One command. A server that answers `LOADING` (its dataset or indexes
    /// are still being loaded after a start or restart) did not run it, so it
    /// is asked again, for at most 10 seconds.
    fn cmd(&mut self, args: &[&str]) -> V {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let reply = self.cmd_once(args);
            match &reply {
                V::Error(e) if e.starts_with("LOADING") && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return reply,
            }
        }
    }

    fn cmd_once(&mut self, args: &[&str]) -> V {
        self.stream.write_all(&Self::encode(args)).unwrap();
        self.read()
    }

    /// Several commands in one write, and their replies. Sent again when
    /// every reply is `LOADING`: none of them ran. A mix means the load
    /// ended inside the pipeline and the replies stand.
    fn pipeline(&mut self, commands: &[Vec<&str>]) -> Vec<V> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let replies = self.pipeline_once(commands);
            let loading = replies
                .iter()
                .all(|r| matches!(r, V::Error(e) if e.starts_with("LOADING")));
            if !loading || Instant::now() >= deadline {
                return replies;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn pipeline_once(&mut self, commands: &[Vec<&str>]) -> Vec<V> {
        let mut buf = Vec::new();
        for args in commands {
            buf.extend_from_slice(&Self::encode(args));
        }
        self.stream.write_all(&buf).unwrap();
        commands.iter().map(|_| self.read()).collect()
    }

    fn read(&mut self) -> V {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches("\r\n");
        match line.as_bytes().first() {
            Some(b'+') => V::Simple(line[1..].to_string()),
            Some(b'-') => V::Error(line[1..].to_string()),
            Some(b':') => V::Int(line[1..].parse().unwrap()),
            Some(b'$') => {
                let len: i64 = line[1..].parse().unwrap();
                if len < 0 {
                    return V::Nil;
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                V::Bulk(data)
            }
            Some(b'*') => {
                let count: i64 = line[1..].parse().unwrap();
                if count < 0 {
                    return V::Nil;
                }
                V::Array((0..count).map(|_| self.read()).collect())
            }
            _ => panic!("unexpected RESP: {line:?}"),
        }
    }

    /// The next message within `wait`, if one comes.
    fn read_within(&mut self, wait: Duration) -> Option<V> {
        self.stream.set_read_timeout(Some(wait)).unwrap();
        let got = matches!(self.reader.fill_buf(), Ok(buf) if !buf.is_empty());
        self.stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        got.then(|| self.read())
    }

    fn ok(&mut self, args: &[&str]) {
        assert_eq!(self.cmd(args), V::Simple("OK".into()), "{args:?}");
    }

    fn get(&mut self, key: &str) -> Option<String> {
        self.cmd(&["GET", key]).text()
    }

    fn info(&mut self, field: &str) -> i64 {
        let info = self.cmd(&["INFO", "all"]).text().unwrap();
        info.lines()
            .find_map(|l| l.strip_prefix(&format!("{field}:")))
            .unwrap_or_else(|| panic!("no {field} in INFO"))
            .trim()
            .parse()
            .unwrap()
    }
}

/// A server process in a directory of its own, which outlives it, for a
/// restart to replay.
struct Server {
    dir: PathBuf,
    port: u16,
    extra: Vec<String>,
    child: Option<Child>,
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let mut server = Server {
            dir,
            port: free_port(),
            extra: extra.iter().map(|s| s.to_string()).collect(),
            child: None,
        };
        server.run();
        server
    }

    fn with_aof() -> Self {
        Self::start(&["--aof"])
    }

    fn replica_of(master: &Server) -> Self {
        let port = master.port.to_string();
        let replica = Self::start(&["--replicaof", "127.0.0.1", &port]);
        let mut c = replica.conn();
        wait_for("the replica's link", || {
            c.cmd(&["INFO", "replication"])
                .text()
                .unwrap()
                .contains("master_link_status:up")
        });
        replica
    }

    fn run(&mut self) {
        let io_model = std::env::var("KIVIDB_TEST_IO_MODEL").ok();
        let (dir, extra) = (self.dir.clone(), self.extra.clone());
        // Accepted only when the server answering on the port is the process
        // started (it can be another test's, started on the port while it was
        // free); if not, started again on another port. See tests/common/mod.rs.
        let (child, port, _) = restart_verified(
            |port| {
                Command::new(env!("CARGO_BIN_EXE_kividb"))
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
                    ])
                    .args(io_model.iter().flat_map(|m| ["--io-model", m.as_str()]))
                    .args(&extra)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(std::fs::File::create(dir.join("server.log")).unwrap())
                    .spawn()
                    .expect("could not start kividb")
            },
            self.port,
        );
        self.child = Some(child);
        self.port = port;
        assert_eq!(self.conn().cmd(&["PING"]), V::Simple("PONG".into()));
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// Killed, as a crash: what is in the AOF is what is left.
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// On a port of its own: the old one may be another test's by now.
    fn restart(&mut self) {
        self.kill();
        self.port = free_port();
        self.run();
    }

    fn signal(&self, signal: &str) -> bool {
        let pid = self.child.as_ref().unwrap().id().to_string();
        Command::new("kill")
            .args([signal, &pid])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    fn aof(&self) -> Vec<Vec<String>> {
        records(&std::fs::read(self.dir.join("appendonly.aof")).unwrap_or_default())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.child.is_some() {
            self.signal("-CONT");
        }
        self.kill();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The commands of an AOF, in order. Whatever is not a command (a header)
/// is passed over.
fn records(buf: &[u8]) -> Vec<Vec<String>> {
    fn line(buf: &[u8], at: &mut usize) -> Option<String> {
        let end = buf[*at..].windows(2).position(|w| w == b"\r\n")? + *at;
        let text = String::from_utf8_lossy(&buf[*at..end]).into_owned();
        *at = end + 2;
        Some(text)
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at < buf.len() {
        if buf[at] != b'*' {
            at += 1;
            continue;
        }
        let start = at;
        let parsed = (|| {
            let n: usize = line(buf, &mut at)?[1..].parse().ok()?;
            let mut parts = Vec::with_capacity(n);
            for _ in 0..n {
                let len: usize = line(buf, &mut at)?.strip_prefix('$')?.parse().ok()?;
                let end = at.checked_add(len)?;
                if end + 2 > buf.len() {
                    return None;
                }
                parts.push(String::from_utf8_lossy(&buf[at..end]).into_owned());
                at = end + 2;
            }
            Some(parts)
        })();
        match parsed {
            Some(parts) => out.push(parts),
            None => at = start + 1,
        }
    }
    out
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn until(ms: u64) {
    while now_ms() <= ms {
        thread::sleep(Duration::from_millis(5));
    }
}

/// Where in the AOF each record of `command` on `key` is.
fn positions(aof: &[Vec<String>], command: &str, key: &str) -> Vec<usize> {
    aof.iter()
        .enumerate()
        .filter(|(_, r)| r.len() >= 2 && r[0].eq_ignore_ascii_case(command) && r[1] == key)
        .map(|(i, _)| i)
        .collect()
}

/// Wait until the AOF holds `n` records of `command`.
fn aof_holds(server: &Server, command: &str, n: usize) {
    wait_for(&format!("{n} {command} in the AOF"), || {
        server
            .aof()
            .iter()
            .filter(|r| r[0].eq_ignore_ascii_case(command))
            .count()
            >= n
    });
}

/// Writes are held, and with them the sweep, until `then` is sent: the keys
/// past their time when it is meet the commands of `then`, which are sent in
/// the same write as the `CLIENT UNPAUSE`, before the sweep can get to them.
fn after_a_pause(c: &mut Conn, deadline: u64, then: &[Vec<&str>]) -> Vec<V> {
    c.ok(&["CLIENT", "PAUSE", "30000", "WRITE"]);
    until(deadline + 20);
    let mut commands = vec![vec!["CLIENT", "UNPAUSE"]];
    commands.extend(then.iter().cloned());
    let mut replies = c.pipeline(&commands);
    assert_eq!(replies.remove(0), V::Simple("OK".into()));
    replies
}

/// The replica has applied everything its master sent before this.
fn caught_up(master: &mut Conn, replica: &mut Conn) {
    let mark = format!("{}", now_ms());
    master.ok(&["SET", "caught-up", &mark]);
    wait_for("the replica to catch up", || {
        replica.get("caught-up").as_deref() == Some(mark.as_str())
    });
}

/// Every key, its value and when it expires.
fn dataset(c: &mut Conn) -> Vec<(String, Option<String>, i64)> {
    let V::Array(keys) = c.cmd(&["KEYS", "*"]) else {
        panic!("KEYS");
    };
    let mut out: Vec<_> = keys
        .iter()
        .map(|k| k.text().unwrap())
        .filter(|k| k != "caught-up")
        .map(|k| {
            let value = match c.cmd(&["DUMP", &k]) {
                V::Bulk(b) => Some(b.iter().map(|x| format!("{x:02x}")).collect()),
                _ => None,
            };
            let at = c.cmd(&["PEXPIRETIME", &k]).int();
            (k, value, at)
        })
        .collect();
    out.sort();
    out
}

// ── The AOF ──────────────────────────────────────────────────────────────

/// The maintainer's case: `SET k 5 PXAT t`, `INCR k` while `k` lives, and
/// the process gone before `t`. Replayed after `t`, the `INCR` is applied as
/// the master ran it: `k` is 6 with the time `t`, past, so absent. It came
/// back as a `k` of 1 with no time to live, for every key. The restarted
/// master then deletes them, and sends each deletion once.
#[test]
fn a_replay_after_the_deadline_has_what_the_master_had() {
    let mut s = Server::with_aof();
    let mut c = s.conn();
    let t = now_ms() + 1_500;
    let at = t.to_string();
    let keys: Vec<String> = (0..100).map(|i| format!("k:{i}")).collect();
    for key in &keys {
        c.ok(&["SET", key, "5", "PXAT", &at]);
        assert_eq!(c.cmd(&["INCR", key]).int(), 6);
    }
    aof_holds(&s, "INCR", keys.len());
    assert!(now_ms() < t, "the INCRs ran while the keys lived");
    s.kill();
    until(t + 50);

    s.run();
    let mut c = s.conn();
    for key in &keys {
        assert_eq!(c.get(key), None, "{key} is past its time");
    }
    // Deleted by the restarted master, as it would have been by the old.
    wait_for("the keys to go", || c.cmd(&["DBSIZE"]).int() == 0);
    aof_holds(&s, "UNLINK", keys.len());
    let aof = s.aof();
    for key in &keys {
        assert_eq!(
            positions(&aof, "SET", key).len(),
            1,
            "{key}: replayed, not logged again"
        );
        assert_eq!(positions(&aof, "INCR", key).len(), 1, "{key}");
        assert_eq!(
            positions(&aof, "UNLINK", key).len(),
            1,
            "{key}: one deletion"
        );
    }

    // And replayed again, with the deletions: still nothing.
    s.restart();
    let mut c = s.conn();
    assert_eq!(c.cmd(&["DBSIZE"]).int(), 0);
    assert_eq!(
        s.aof().iter().filter(|r| r[0] == "UNLINK").count(),
        keys.len(),
        "no deletion sent twice"
    );
}

/// The sweep deletes a key past its time on a running master: the deletion
/// is in the AOF after the key's writes, once, and a replay has no key.
#[test]
fn the_sweep_logs_each_deletion_once_and_a_replay_follows_it() {
    let mut s = Server::with_aof();
    let mut c = s.conn();
    let keys: Vec<String> = (0..100).map(|i| format!("swept:{i}")).collect();
    let active_before = c.info("expired_keys_active");
    for key in &keys {
        c.ok(&["SET", key, "5"]);
        assert_eq!(c.cmd(&["INCR", key]).int(), 6);
    }
    // The times to live once every write is in: the writes are logged before
    // their deletions however slow the machine (a TTL set with the first
    // write could pass before the last write was sent).
    for key in &keys {
        assert_eq!(c.cmd(&["PEXPIRE", key, "300"]).int(), 1);
    }
    wait_for("the sweep", || c.cmd(&["DBSIZE"]).int() == 0);
    assert_eq!(
        c.info("expired_keys_active") - active_before,
        keys.len() as i64
    );
    aof_holds(&s, "UNLINK", keys.len());
    let aof = s.aof();
    for key in &keys {
        let incr = positions(&aof, "INCR", key);
        let unlink = positions(&aof, "UNLINK", key);
        assert_eq!(unlink.len(), 1, "{key}");
        assert!(incr[0] < unlink[0], "{key}: deleted after its write");
    }
    s.restart();
    let mut c = s.conn();
    assert_eq!(c.cmd(&["DBSIZE"]).int(), 0);
}

/// A write that finds its key past its time: the deletion goes into the AOF
/// before the write, once, and a replay applies them in that order, to the
/// master's values and times to live.
#[test]
fn a_deletion_is_logged_before_the_write_that_needs_the_key_gone() {
    let mut s = Server::with_aof();
    let mut c = s.conn();
    let t = now_ms() + 200;
    let at = t.to_string();
    let counters: Vec<String> = (0..50).map(|i| format!("counter:{i}")).collect();
    let lists: Vec<String> = (0..50).map(|i| format!("list:{i}")).collect();
    for (counter, list) in counters.iter().zip(&lists) {
        c.ok(&["SET", counter, "5", "PXAT", &at]);
        assert_eq!(c.cmd(&["RPUSH", list, "old"]).int(), 1);
        assert_eq!(c.cmd(&["PEXPIREAT", list, &at]).int(), 1);
    }
    let lazy_before = c.info("expired_keys") - c.info("expired_keys_active");
    let mut writes = Vec::new();
    for (counter, list) in counters.iter().zip(&lists) {
        writes.push(vec!["INCR", counter.as_str()]);
        writes.push(vec!["RPUSH", list.as_str(), "new"]);
    }
    let replies = after_a_pause(&mut c, t, &writes);
    assert!(replies.iter().all(|r| *r == V::Int(1)), "{replies:?}");
    let lazy = c.info("expired_keys") - c.info("expired_keys_active") - lazy_before;
    eprintln!("found past their time by the writes: {lazy} of 100");

    aof_holds(&s, "UNLINK", 100);
    let aof = s.aof();
    for (key, old, new) in counters
        .iter()
        .map(|k| (k, "SET", "INCR"))
        .chain(lists.iter().map(|k| (k, "RPUSH", "RPUSH")))
    {
        let unlink = positions(&aof, "UNLINK", key);
        let (old, new) = (positions(&aof, old, key), positions(&aof, new, key));
        assert_eq!(unlink.len(), 1, "{key}: one deletion");
        assert!(
            old[0] < unlink[0] && unlink[0] < *new.last().unwrap(),
            "{key}: deleted between the old write and the new"
        );
    }

    s.restart();
    let mut c = s.conn();
    for (counter, list) in counters.iter().zip(&lists) {
        assert_eq!(c.get(counter).as_deref(), Some("1"), "{counter}");
        assert_eq!(c.cmd(&["PTTL", counter]).int(), -1, "{counter}");
        assert_eq!(
            c.cmd(&["LRANGE", list, "0", "-1"]),
            V::Array(vec![V::Bulk(b"new".to_vec())]),
            "{list}"
        );
        assert_eq!(c.cmd(&["PTTL", list]).int(), -1, "{list}");
    }
}

/// With `lazyfree-lazy-expire no` the deletion is a `DEL`.
#[test]
fn without_lazyfree_lazy_expire_the_deletion_is_del() {
    let s = Server::with_aof();
    let mut c = s.conn();
    c.ok(&["CONFIG", "SET", "lazyfree-lazy-expire", "no"]);
    c.ok(&["SET", "k", "v", "PX", "50"]);
    wait_for("the sweep", || c.cmd(&["DBSIZE"]).int() == 0);
    aof_holds(&s, "DEL", 1);
    assert!(positions(&s.aof(), "UNLINK", "k").is_empty());
}

/// The same from a config file (#232). It was accepted, logged as having
/// no effect, and on 1.1 ignored: `CONFIG GET` said `yes` and the AOF got
/// `UNLINK`. A value other than yes or no stops the server, as any value a
/// config file gives that cannot be used does.
#[test]
fn lazyfree_lazy_expire_no_in_a_config_file_makes_the_deletion_del() {
    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::write(
        dir.join("kividb.conf"),
        "appendonly yes\nlazyfree-lazy-expire no\n",
    )
    .unwrap();
    let mut s = Server {
        dir,
        port: free_port(),
        extra: Vec::new(),
        child: None,
    };
    s.run();
    let mut c = s.conn();
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "lazyfree-lazy-expire"]),
        V::Array(vec![
            V::Bulk(b"lazyfree-lazy-expire".to_vec()),
            V::Bulk(b"no".to_vec())
        ])
    );
    c.ok(&["SET", "k", "v", "PX", "50"]);
    wait_for("the sweep", || c.cmd(&["DBSIZE"]).int() == 0);
    aof_holds(&s, "DEL", 1);
    assert!(positions(&s.aof(), "UNLINK", "k").is_empty());
    let log = std::fs::read_to_string(s.dir.join("server.log")).unwrap();
    assert!(
        !log.contains("'lazyfree-lazy-expire' is accepted but has no effect"),
        "{log}"
    );
    assert!(matches!(
        c.cmd(&["CONFIG", "SET", "lazyfree-lazy-expire", "maybe"]),
        V::Error(e) if e.contains("'yes' or 'no'")
    ));

    s.kill();
    std::fs::write(s.dir.join("kividb.conf"), "lazyfree-lazy-expire maybe\n").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(&s.dir)
        .args([
            "--port",
            &free_port().to_string(),
            "--configfile",
            "kividb.conf",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
}

/// A key of another database is deleted there, and the AOF goes back to
/// the database its next write is in.
#[test]
fn a_deletion_in_another_database_is_replayed_there() {
    let mut s = Server::with_aof();
    let mut c = s.conn();
    c.ok(&["SELECT", "3"]);
    c.ok(&["SET", "k", "in-3", "PX", "100"]);
    c.ok(&["SELECT", "0"]);
    c.ok(&["SET", "k", "in-0"]);
    wait_for("the sweep", || c.info("expired_keys_active") >= 1);
    c.ok(&["SET", "after", "in-0"]);
    aof_holds(&s, "UNLINK", 1);
    // In the file before the kill: a write can be answered before its
    // record is written.
    wait_for("the last write to reach the AOF", || {
        !positions(&s.aof(), "SET", "after").is_empty()
    });
    s.restart();
    let mut c = s.conn();
    assert_eq!(c.get("k").as_deref(), Some("in-0"));
    assert_eq!(c.get("after").as_deref(), Some("in-0"));
    c.ok(&["SELECT", "3"]);
    assert_eq!(c.cmd(&["DBSIZE"]).int(), 0);
}

// ── Replicas ─────────────────────────────────────────────────────────────

/// A replica held back past the keys' time applies `SET k 5 PXAT t` and the
/// `INCR k` its master ran while `k` lived, then the master's own writes to
/// `k`, as the master did: it does not take `k` for gone by its own clock.
/// Keys the master let go are gone on the replica too, by the master's
/// deletions, and the replica deletes nothing by itself.
#[test]
fn a_replica_held_back_past_the_deadline_converges() {
    let master = Server::start(&[]);
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());
    caught_up(&mut m, &mut r);

    assert!(replica.signal("-STOP"));
    // Every write below must find its key alive. They go out in one
    // pipeline (400 round trips, each one a chance to be descheduled past
    // the deadline on a busy machine, otherwise) with seconds to spare; the
    // test waits for the deadline anyway, below.
    let t = now_ms() + 3_000;
    let at = t.to_string();
    let later = (now_ms() + 600_000).to_string();
    let mut writes: Vec<Vec<String>> = Vec::new();
    for i in 0..100 {
        let kept = format!("kept:{i}");
        let gone = format!("gone:{i}");
        for args in [
            vec!["SET", &kept, "5", "PXAT", &at],
            vec!["INCR", &kept],
            vec!["PEXPIREAT", &kept, &later],
            vec!["SET", &gone, "5", "PXAT", &at],
            vec!["INCR", &gone],
        ] {
            writes.push(args.into_iter().map(String::from).collect());
        }
    }
    let commands: Vec<Vec<&str>> = writes
        .iter()
        .map(|c| c.iter().map(String::as_str).collect())
        .collect();
    let replies = m.pipeline(&commands);
    let sent_by = now_ms();
    let want = [
        V::Simple("OK".into()),
        V::Int(6),
        V::Int(1),
        V::Simple("OK".into()),
        V::Int(6),
    ];
    for (i, reply) in replies.chunks(5).enumerate() {
        assert_eq!(reply, want, "kept:{i} and gone:{i}");
    }
    assert!(
        sent_by < t,
        "the writes took until {sent_by}, past the deadline {t}"
    );
    // The master deletes `gone:*` meanwhile; the replica has not even seen
    // them yet.
    // 100 kept, and caught-up.
    wait_for("the master's sweep", || m.cmd(&["DBSIZE"]).int() == 101);
    assert!(replica.signal("-CONT"));

    caught_up(&mut m, &mut r);
    assert_eq!(dataset(&mut r), dataset(&mut m));
    for i in 0..100 {
        assert_eq!(r.get(&format!("kept:{i}")).as_deref(), Some("6"));
    }
    assert_eq!(r.cmd(&["DBSIZE"]).int(), 101, "100 kept, and caught-up");
    assert_eq!(
        r.info("expired_keys"),
        0,
        "the replica deleted nothing itself"
    );
}

/// The master deletes a key for its time, then writes it anew: the replica
/// gets the deletion first, and ends with the master's key.
#[test]
fn a_replica_gets_the_deletion_before_the_write() {
    let master = Server::start(&[]);
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());

    // Deleted by the sweep, then written.
    m.ok(&["SET", "swept", "5", "PX", "100"]);
    wait_for("the sweep", || m.cmd(&["EXISTS", "swept"]).int() == 0);
    assert_eq!(m.cmd(&["INCR", "swept"]).int(), 1);
    // Found past its time by the writes themselves.
    let t = now_ms() + 100;
    let at = t.to_string();
    for i in 0..50 {
        m.ok(&["SET", &format!("found:{i}"), "5", "PXAT", &at]);
        assert_eq!(m.cmd(&["RPUSH", &format!("queue:{i}"), "old"]).int(), 1);
        assert_eq!(m.cmd(&["PEXPIREAT", &format!("queue:{i}"), &at]).int(), 1);
    }
    let keys: Vec<(String, String)> = (0..50)
        .map(|i| (format!("found:{i}"), format!("queue:{i}")))
        .collect();
    let mut writes = Vec::new();
    for (found, queue) in &keys {
        writes.push(vec!["INCR", found.as_str()]);
        writes.push(vec!["RPUSH", queue.as_str(), "new"]);
    }
    let replies = after_a_pause(&mut m, t, &writes);
    assert!(replies.iter().all(|r| *r == V::Int(1)), "{replies:?}");

    caught_up(&mut m, &mut r);
    assert_eq!(dataset(&mut r), dataset(&mut m));
    assert_eq!(r.get("swept").as_deref(), Some("1"));
    for (found, queue) in &keys {
        assert_eq!(r.get(found).as_deref(), Some("1"));
        assert_eq!(r.cmd(&["PTTL", found]).int(), -1);
        assert_eq!(
            r.cmd(&["LRANGE", queue, "0", "-1"]),
            V::Array(vec![V::Bulk(b"new".to_vec())])
        );
    }
    assert_eq!(r.info("expired_keys"), 0);
}

/// Clients writing keys while they expire, by the sweep and by the writes:
/// the replica, and a replay of the master's AOF, end with the master's
/// dataset.
#[test]
fn writes_racing_expiry_converge_on_the_replica_and_the_aof() {
    let mut master = Server::with_aof();
    let replica = Server::replica_of(&master);
    let port = master.port;
    let stop_at = Instant::now() + Duration::from_millis(1_500);
    let writers: Vec<_> = (0..4)
        .map(|w| {
            thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut i: u64 = w;
                while Instant::now() < stop_at {
                    i = i
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let key = format!("race:{}", (i >> 33) % 64);
                    match (i >> 20) % 4 {
                        0 => {
                            let px = (10 + (i >> 40) % 40).to_string();
                            c.ok(&["SET", &key, "0", "PX", &px]);
                        }
                        1 | 2 => {
                            let _ = c.cmd(&["INCR", &key]);
                        }
                        _ => {
                            let _ = c.cmd(&["GET", &key]);
                        }
                    }
                }
            })
        })
        .collect();
    for w in writers {
        w.join().unwrap();
    }
    let (mut m, mut r) = (master.conn(), replica.conn());
    // And every key written once more: over a live key, one past its time
    // the sweep has not got to, or one it has. Half of them only once every
    // time to live (50 ms at most) has run out, so that some keys stay: the
    // writers may have given all 64 a time to live in their last 50 ms, and
    // an INCR keeps it, so with every key written at once nothing need stay.
    for i in (0..64).step_by(2) {
        let _ = m.cmd(&["INCR", &format!("race:{i}")]);
    }
    thread::sleep(Duration::from_millis(60));
    for i in (1..64).step_by(2) {
        let _ = m.cmd(&["INCR", &format!("race:{i}")]);
    }
    // Until every time to live has run out, and the sweep has been.
    wait_for("the last keys with a time to live to go", || {
        dataset(&mut m).iter().all(|(_, _, at)| *at == -1)
    });
    caught_up(&mut m, &mut r);
    let expected = dataset(&mut m);
    assert!(!expected.is_empty());
    assert_eq!(dataset(&mut r), expected, "the replica");
    assert_eq!(r.info("expired_keys"), 0);

    let last = m.cmd(&["DBSIZE"]).int();
    m.ok(&["SET", "aof-mark", "1"]);
    aof_holds(&master, "SET", 1);
    wait_for("the AOF to have everything", || {
        master
            .aof()
            .iter()
            .any(|r| r.len() >= 2 && r[0] == "SET" && r[1] == "aof-mark")
    });
    master.restart();
    let mut m = master.conn();
    assert_eq!(m.cmd(&["DBSIZE"]).int(), last + 1);
    m.cmd(&["DEL", "aof-mark"]);
    assert_eq!(dataset(&mut m), expected, "the replay");
}

// ── What else a key that goes for its time does ──────────────────────────

/// A watched key that goes for its time, whether the sweep finds it or a
/// write does, fails the transaction.
#[test]
fn a_watched_key_that_expires_fails_exec() {
    let s = Server::start(&[]);
    let (mut a, mut b) = (s.conn(), s.conn());

    a.ok(&["SET", "swept", "v", "PX", "50"]);
    a.ok(&["WATCH", "swept"]);
    wait_for("the sweep", || b.cmd(&["EXISTS", "swept"]).int() == 0);
    a.ok(&["MULTI"]);
    assert_eq!(a.cmd(&["SET", "other", "x"]), V::Simple("QUEUED".into()));
    assert_eq!(a.cmd(&["EXEC"]), V::Nil);

    let t = now_ms() + 100;
    b.ok(&["SET", "written", "5", "PXAT", &t.to_string()]);
    a.ok(&["WATCH", "written"]);
    let replies = after_a_pause(&mut b, t, &[vec!["INCR", "written"]]);
    assert_eq!(replies, vec![V::Int(1)]);
    a.ok(&["MULTI"]);
    assert_eq!(a.cmd(&["SET", "other", "x"]), V::Simple("QUEUED".into()));
    assert_eq!(a.cmd(&["EXEC"]), V::Nil);

    // Written over in place (a list).
    let t = now_ms() + 100;
    assert_eq!(b.cmd(&["RPUSH", "queue", "old"]).int(), 1);
    assert_eq!(b.cmd(&["PEXPIREAT", "queue", &t.to_string()]).int(), 1);
    a.ok(&["WATCH", "queue"]);
    let replies = after_a_pause(&mut b, t, &[vec!["RPUSH", "queue", "new"]]);
    assert_eq!(replies, vec![V::Int(1)]);
    a.ok(&["MULTI"]);
    assert_eq!(a.cmd(&["SET", "other", "x"]), V::Simple("QUEUED".into()));
    assert_eq!(a.cmd(&["EXEC"]), V::Nil);
}

/// A client caching a key is told once when a write finds it past its time,
/// and once when the sweep deletes it.
#[test]
fn a_tracking_client_is_told_once() {
    let s = Server::start(&[]);
    let (mut sub, mut reader, mut writer) = (s.conn(), s.conn(), s.conn());
    let sub_id = sub.cmd(&["CLIENT", "ID"]).int().to_string();
    assert_eq!(
        sub.cmd(&["SUBSCRIBE", "__redis__:invalidate"]),
        V::Array(vec![
            V::Bulk(b"subscribe".to_vec()),
            V::Bulk(b"__redis__:invalidate".to_vec()),
            V::Int(1)
        ])
    );
    reader.ok(&["CLIENT", "TRACKING", "ON", "REDIRECT", &sub_id]);
    let invalidations = |sub: &mut Conn| {
        let mut keys = Vec::new();
        while let Some(msg) = sub.read_within(Duration::from_millis(300)) {
            if let V::Array(parts) = msg
                && let Some(V::Array(ks)) = parts.get(2)
            {
                keys.extend(ks.iter().map(|k| k.text().unwrap()));
            }
        }
        keys
    };

    let t = now_ms() + 100;
    writer.ok(&["SET", "written", "5", "PXAT", &t.to_string()]);
    assert_eq!(reader.get("written").as_deref(), Some("5"));
    let replies = after_a_pause(&mut writer, t, &[vec!["INCR", "written"]]);
    assert_eq!(replies, vec![V::Int(1)]);
    assert_eq!(invalidations(&mut sub), vec!["written".to_string()]);

    // Written over in place (a list).
    assert_eq!(writer.cmd(&["RPUSH", "queue", "old"]).int(), 1);
    let t = now_ms() + 100;
    assert_eq!(writer.cmd(&["PEXPIREAT", "queue", &t.to_string()]).int(), 1);
    assert_eq!(reader.cmd(&["LLEN", "queue"]).int(), 1);
    let replies = after_a_pause(&mut writer, t, &[vec!["RPUSH", "queue", "new"]]);
    assert_eq!(replies, vec![V::Int(1)]);
    assert_eq!(invalidations(&mut sub), vec!["queue".to_string()]);

    writer.ok(&["SET", "swept", "5", "PX", "2000"]);
    assert_eq!(reader.get("swept").as_deref(), Some("5"));
    wait_for("the sweep", || writer.cmd(&["EXISTS", "swept"]).int() == 0);
    assert_eq!(invalidations(&mut sub), vec!["swept".to_string()]);
}

/// A document that goes for its time leaves its index, whether the sweep
/// finds it or a write of another type does.
#[test]
fn an_expired_document_leaves_its_index() {
    let s = Server::start(&[]);
    let mut c = s.conn();
    c.ok(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "tag",
        "TAG",
    ]);
    let found = |c: &mut Conn| match c.cmd(&["FT.SEARCH", "idx", "@tag:{a}", "NOCONTENT"]) {
        V::Array(parts) => parts[0].int(),
        other => panic!("FT.SEARCH: {other:?}"),
    };
    assert_eq!(c.cmd(&["HSET", "doc:swept", "tag", "a"]).int(), 1);
    assert_eq!(c.cmd(&["PEXPIRE", "doc:swept", "50"]).int(), 1);
    let t = now_ms() + 100;
    assert_eq!(c.cmd(&["HSET", "doc:written", "tag", "a"]).int(), 1);
    assert_eq!(
        c.cmd(&["PEXPIREAT", "doc:written", &t.to_string()]).int(),
        1
    );
    assert_eq!(found(&mut c), 2);
    wait_for("the sweep", || c.cmd(&["EXISTS", "doc:swept"]).int() == 0);
    // A list where the document was: nothing for the index to hold.
    let replies = after_a_pause(&mut c, t, &[vec!["RPUSH", "doc:written", "x"]]);
    assert_eq!(replies, vec![V::Int(1)]);
    assert_eq!(found(&mut c), 0);
}

/// A key a write puts a new value over, past its time, is a new key to
/// `allkeys-lfu`: it starts at a new key's count, not the one of the value
/// that went. (A list: `RPUSH` writes over the old entry where `SET` deletes
/// it first.)
#[test]
fn a_key_written_over_past_its_time_starts_a_new_count() {
    let s = Server::start(&[]);
    let mut c = s.conn();
    c.ok(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lfu"]);
    assert_eq!(c.cmd(&["RPUSH", "fresh", "a"]).int(), 1);
    let fresh = c.cmd(&["OBJECT", "FREQ", "fresh"]).int();
    let t = now_ms() + 3_000;
    assert_eq!(c.cmd(&["RPUSH", "hot", "a"]).int(), 1);
    assert_eq!(c.cmd(&["PEXPIREAT", "hot", &t.to_string()]).int(), 1);
    assert_eq!(c.cmd(&["RPUSH", "live", "a"]).int(), 1);
    for _ in 0..1_000 {
        c.cmd(&["LLEN", "hot"]);
        c.cmd(&["LLEN", "live"]);
    }
    assert!(now_ms() < t);
    let hot = c.cmd(&["OBJECT", "FREQ", "hot"]).int();
    assert!(hot > fresh + 5, "{hot} against {fresh}");
    let replies = after_a_pause(
        &mut c,
        t,
        &[vec!["RPUSH", "hot", "b"], vec!["RPUSH", "live", "b"]],
    );
    assert_eq!(replies, vec![V::Int(1), V::Int(2)]);
    assert_eq!(c.cmd(&["OBJECT", "FREQ", "hot"]).int(), fresh);
    assert!(
        c.cmd(&["OBJECT", "FREQ", "live"]).int() > fresh + 5,
        "a live key keeps its count"
    );
}

/// Keys that go for their time, raced by reads, writes and the sweep: one
/// `expired` event, one count and one deletion in the AOF, each.
#[test]
fn each_expiry_is_announced_counted_and_logged_once() {
    let s = Server::with_aof();
    let mut c = s.conn();
    c.ok(&["CONFIG", "SET", "notify-keyspace-events", "Ex"]);
    let mut sub = s.conn();
    assert!(matches!(
        sub.cmd(&["PSUBSCRIBE", "__keyevent@0__:expired"]),
        V::Array(_)
    ));
    let expired_before = c.info("expired_keys");
    let t = now_ms() + 200;
    let at = t.to_string();
    let keys: Vec<String> = (0..60).map(|i| format!("once:{i}")).collect();
    for key in &keys {
        c.ok(&["SET", key, "5", "PXAT", &at]);
    }
    let port = s.port;
    let readers: Vec<_> = (0..3)
        .map(|_| {
            let keys = keys.clone();
            thread::spawn(move || {
                let mut c = Conn::connect(port);
                until(t);
                for _ in 0..3 {
                    for key in &keys {
                        c.get(key);
                    }
                }
            })
        })
        .collect();
    // Half of them written over as they go.
    let writes: Vec<Vec<&str>> = keys
        .iter()
        .step_by(2)
        .map(|k| vec!["INCR", k.as_str()])
        .collect();
    let replies = after_a_pause(&mut c, t, &writes);
    for r in readers {
        r.join().unwrap();
    }
    assert!(replies.iter().all(|r| *r == V::Int(1)), "{replies:?}");
    wait_for("the sweep", || {
        c.cmd(&["DBSIZE"]).int() == writes.len() as i64
    });

    let mut events = std::collections::BTreeMap::<String, usize>::new();
    while let Some(msg) = sub.read_within(Duration::from_millis(300)) {
        if let V::Array(parts) = msg {
            *events.entry(parts[3].text().unwrap()).or_default() += 1;
        }
    }
    for key in &keys {
        assert_eq!(events.get(key), Some(&1), "{key}: one expired event");
    }
    assert_eq!(c.info("expired_keys") - expired_before, keys.len() as i64);
    aof_holds(&s, "UNLINK", keys.len());
    let aof = s.aof();
    for key in &keys {
        assert_eq!(
            positions(&aof, "UNLINK", key).len(),
            1,
            "{key}: one deletion"
        );
    }
}

// ── A write that finds its key past its time and changes nothing (#628) ──

/// A key, the commands that make it, a write that will find it past its
/// time, and the master's reply to that (`None`: not looked at).
struct Case {
    key: String,
    make: Vec<Vec<String>>,
    write: Vec<String>,
    reply: Option<V>,
}

/// Every command that can find its key past its time and do nothing to it.
fn writes_that_find_their_key_gone(far: &str, far_ms: &str) -> Vec<Case> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let string = |key: &str| vec![s(&["SET", key, "old", "PX", "100"])];
    let hash = |key: &str| vec![s(&["HSET", key, "f", "old"]), s(&["PEXPIRE", key, "100"])];
    let set = |key: &str| vec![s(&["SADD", key, "a", "b"]), s(&["PEXPIRE", key, "100"])];
    let zero = Some(V::Int(0));
    let mut cases = vec![
        (
            "persist",
            string("persist"),
            s(&["PERSIST", "persist"]),
            zero.clone(),
        ),
        (
            "expire",
            string("expire"),
            s(&["EXPIRE", "expire", "1000"]),
            zero.clone(),
        ),
        (
            "pexpire",
            string("pexpire"),
            s(&["PEXPIRE", "pexpire", "1000000"]),
            zero.clone(),
        ),
        (
            "expireat",
            string("expireat"),
            s(&["EXPIREAT", "expireat", far]),
            zero.clone(),
        ),
        (
            "pexpireat",
            string("pexpireat"),
            s(&["PEXPIREAT", "pexpireat", far_ms]),
            zero.clone(),
        ),
        (
            "getex-persist",
            string("getex-persist"),
            s(&["GETEX", "getex-persist", "PERSIST"]),
            Some(V::Nil),
        ),
        (
            "getex-ex",
            string("getex-ex"),
            s(&["GETEX", "getex-ex", "EX", "1000"]),
            Some(V::Nil),
        ),
        (
            "set-xx",
            string("set-xx"),
            s(&["SET", "set-xx", "new", "XX"]),
            Some(V::Nil),
        ),
        (
            "set-xx-keepttl",
            string("set-xx-keepttl"),
            s(&["SET", "set-xx-keepttl", "new", "XX", "KEEPTTL"]),
            Some(V::Nil),
        ),
        (
            "set-ifeq",
            string("set-ifeq"),
            s(&["SET", "set-ifeq", "new", "IFEQ", "old"]),
            Some(V::Nil),
        ),
        ("del", string("del"), s(&["DEL", "del"]), zero.clone()),
        (
            "hpersist",
            hash("hpersist"),
            s(&["HPERSIST", "hpersist", "FIELDS", "1", "f"]),
            None,
        ),
        (
            "hexpire",
            hash("hexpire"),
            s(&["HEXPIRE", "hexpire", "1000", "FIELDS", "1", "f"]),
            None,
        ),
        (
            "hdel",
            hash("hdel"),
            s(&["HDEL", "hdel", "f"]),
            zero.clone(),
        ),
        ("srem", set("srem"), s(&["SREM", "srem", "a"]), zero.clone()),
    ];
    for cond in ["NX", "XX", "GT", "LT"] {
        let key = format!("expire-{}", cond.to_ascii_lowercase());
        cases.push((
            "",
            string(&key),
            s(&["EXPIRE", &key, "1000", cond]),
            zero.clone(),
        ));
    }
    cases
        .into_iter()
        .map(|(name, make, write, reply)| Case {
            key: if name.is_empty() {
                write[1].clone()
            } else {
                name.to_string()
            },
            make,
            write,
            reply,
        })
        .collect()
}

/// After a write that found `key` past its time: the AOF holds the key's
/// deletion after the commands that made it, and nothing of the key after
/// them comes before the deletion.
fn deleted_before_anything_else(aof: &[Vec<String>], key: &str, made_by: usize) {
    let records: Vec<&Vec<String>> = aof.iter().filter(|r| r.len() >= 2 && r[1] == key).collect();
    assert!(records.len() >= made_by, "{key}: {records:?}");
    let after = &records[made_by..];
    assert!(
        after.first().is_some_and(
            |r| r[0].eq_ignore_ascii_case("UNLINK") || r[0].eq_ignore_ascii_case("DEL")
        ),
        "{key}: deleted first, then nothing that needs the key: {after:?}"
    );
    assert_eq!(
        after
            .iter()
            .filter(|r| r[0].eq_ignore_ascii_case("UNLINK"))
            .count(),
        1,
        "{key}: one deletion: {after:?}"
    );
}

/// The master's sweep held off, each write finds its key past its time
/// itself, and takes it as gone. The replica, which has applied nothing but
/// what the master sent, does not end with the key: `PERSIST` answered 0 and
/// was sent on, with no `UNLINK` before it, and the replica, which still had
/// the key, took its time away; `SET … XX` gave it a new value with no time
/// to live (#628). The AOF holds the key's deletion ahead of anything else
/// of it, and a replay has none of the keys.
#[test]
fn a_write_that_finds_its_key_past_its_time_reaches_no_replica_as_a_change() {
    let mut master = Server::start(&["--aof", "--enable-debug-command", "yes"]);
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());
    m.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    let far = (now_ms() / 1000 + 100_000).to_string();
    let far_ms = (now_ms() + 100_000_000).to_string();
    let cases = writes_that_find_their_key_gone(&far, &far_ms);
    for case in &cases {
        for c in &case.make {
            let args: Vec<&str> = c.iter().map(String::as_str).collect();
            assert!(!matches!(m.cmd(&args), V::Error(_)), "{args:?}");
        }
    }
    caught_up(&mut m, &mut r);
    thread::sleep(Duration::from_millis(300));
    for case in &cases {
        let args: Vec<&str> = case.write.iter().map(String::as_str).collect();
        let got = m.cmd(&args);
        assert!(!matches!(got, V::Error(_)), "{args:?}: {got:?}");
        if let Some(reply) = &case.reply {
            assert_eq!(&got, reply, "{args:?}");
        }
    }
    // The replica first: a read of the key on the master would delete it,
    // and send its `UNLINK`, and the replica would then agree whatever the
    // write had done there.
    caught_up(&mut m, &mut r);
    for case in &cases {
        let key = &case.key;
        assert_eq!(r.cmd(&["EXISTS", key]).int(), 0, "{key} on the replica");
        assert_eq!(r.cmd(&["PTTL", key]).int(), -2, "{key} on the replica");
        assert_eq!(m.cmd(&["EXISTS", key]).int(), 0, "{key} on the master");
    }
    // Nothing but `caught-up` on either, the keys past their time deleted
    // by the writes, not left for a sweep.
    assert_eq!(m.cmd(&["DBSIZE"]).int(), 1);
    assert_eq!(r.cmd(&["DBSIZE"]).int(), 1);
    assert_eq!(dataset(&mut r), dataset(&mut m));

    aof_holds(&master, "UNLINK", cases.len());
    let aof = master.aof();
    for case in &cases {
        deleted_before_anything_else(&aof, &case.key, case.make.len());
    }
    master.restart();
    let mut m = master.conn();
    assert_eq!(m.cmd(&["DBSIZE"]).int(), 1, "the replay");
}

/// The same from a transaction and, with Lua, from a script.
#[test]
fn a_write_in_a_transaction_or_a_script_that_finds_its_key_past_its_time() {
    let master = Server::start(&["--aof", "--enable-debug-command", "yes"]);
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());
    m.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    for key in ["in-multi", "in-script", "undeclared", "set-in-multi"] {
        m.ok(&["SET", key, "old", "PX", "100"]);
    }
    caught_up(&mut m, &mut r);
    thread::sleep(Duration::from_millis(300));
    m.ok(&["MULTI"]);
    assert_eq!(m.cmd(&["PERSIST", "in-multi"]), V::Simple("QUEUED".into()));
    assert_eq!(
        m.cmd(&["SET", "set-in-multi", "new", "XX"]),
        V::Simple("QUEUED".into())
    );
    assert_eq!(m.cmd(&["EXEC"]), V::Array(vec![V::Int(0), V::Nil]));
    let keys: Vec<&str> = ["in-multi", "set-in-multi"]
        .into_iter()
        .chain(cfg!(feature = "lua").then_some("in-script"))
        .chain(cfg!(feature = "lua").then_some("undeclared"))
        .collect();
    #[cfg(feature = "lua")]
    {
        assert_eq!(
            m.cmd(&[
                "EVAL",
                "return redis.call('PERSIST', KEYS[1])",
                "1",
                "in-script"
            ]),
            V::Int(0)
        );
        // A key the script does not declare is found so too.
        assert_eq!(
            m.cmd(&[
                "EVAL",
                "return redis.call('SET', 'undeclared', 'new', 'XX')",
                "0"
            ]),
            V::Nil
        );
    }
    caught_up(&mut m, &mut r);
    let aof = master.aof();
    for key in keys {
        assert_eq!(r.cmd(&["EXISTS", key]).int(), 0, "{key} on the replica");
        assert_eq!(r.cmd(&["PTTL", key]).int(), -2, "{key} on the replica");
        deleted_before_anything_else(&aof, key, 1);
    }
}

/// A write whose reply says it changed nothing is not sent on, as in Redis:
/// `PERSIST` of a key with no time to live, `SET … NX` of one that is there,
/// `SET … IFEQ` that does not match, `EXPIRE … NX` of one with a time, and
/// every other reply `changed_nothing` lists (with Lua, `MOVE` and `COPY`
/// from a script too). Nor is it counted as a change since the last save. A
/// `SET … NX GET` of a missing key answers nil and writes, and is sent, and
/// fails a `WATCH` on its key; it was taken as a write that changed nothing.
#[test]
fn a_write_that_changed_nothing_is_not_sent_on() {
    let master = Server::with_aof();
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());
    m.ok(&["SET", "k", "v"]);
    m.ok(&["SET", "t", "v", "EX", "1000"]);
    assert_eq!(m.cmd(&["PERSIST", "k"]), V::Int(0));
    assert_eq!(m.cmd(&["SET", "k", "w", "NX"]), V::Nil);
    assert_eq!(m.cmd(&["SET", "k", "w", "IFEQ", "nope"]), V::Nil);
    assert_eq!(m.cmd(&["SET", "missing", "w", "XX", "GET"]), V::Nil);
    assert_eq!(m.cmd(&["EXPIRE", "t", "5000", "NX"]), V::Int(0));
    assert_eq!(m.cmd(&["SADD", "s", "a"]), V::Int(1));
    assert_eq!(m.cmd(&["SADD", "s", "a"]), V::Int(0));
    assert_eq!(m.cmd(&["DEL", "missing"]), V::Int(0));
    assert_eq!(m.cmd(&["HSET", "h", "f", "v"]), V::Int(1));
    assert_eq!(m.cmd(&["ZADD", "z", "1", "a"]), V::Int(1));
    assert_eq!(m.cmd(&["RPUSH", "l", "a"]), V::Int(1));
    let changes = m.info("rdb_changes_since_last_save");
    let nothing: &[&[&str]] = &[
        &["SETNX", "k", "w"],
        &["MSETNX", "k", "w", "fresh", "w"],
        &["HSETNX", "h", "f", "w"],
        &["RENAMENX", "t", "k"],
        &["ZREM", "z", "b"],
        &["LREM", "l", "0", "b"],
        &["UNLINK", "missing"],
        &["HDEL", "h", "nope"],
        &["SMOVE", "s", "s2", "nope"],
        &["SMOVE", "missing", "s2", "a"],
        &["LPUSHX", "missing", "a"],
        &["RPUSHX", "missing", "a"],
        &["SREM", "s", "nope"],
    ];
    for args in nothing {
        assert_eq!(m.cmd(args), V::Int(0), "{args:?}");
    }
    assert_eq!(m.cmd(&["LINSERT", "l", "BEFORE", "nope", "x"]), V::Int(-1));
    assert_eq!(
        m.cmd(&["LINSERT", "missing", "BEFORE", "a", "x"]),
        V::Int(0)
    );
    assert_eq!(
        m.info("rdb_changes_since_last_save"),
        changes,
        "nothing changed since the last save"
    );
    #[cfg(feature = "lua")]
    for script in [
        "return redis.call('MOVE', 'missing', '1')",
        "return redis.call('COPY', 's', 'k')",
        "return redis.call('COPY', 'missing', 'elsewhere')",
    ] {
        assert_eq!(m.cmd(&["EVAL", script, "0"]), V::Int(0), "{script}");
    }

    let mut watcher = master.conn();
    watcher.ok(&["WATCH", "nx-get"]);
    assert_eq!(m.cmd(&["SET", "nx-get", "new", "NX", "GET"]), V::Nil);
    watcher.ok(&["MULTI"]);
    assert_eq!(watcher.cmd(&["PING"]), V::Simple("QUEUED".into()));
    assert_eq!(watcher.cmd(&["EXEC"]), V::Nil, "SET … NX GET wrote nx-get");

    caught_up(&mut m, &mut r);
    assert_eq!(r.get("nx-get").as_deref(), Some("new"));
    assert_eq!(dataset(&mut r), dataset(&mut m));
    let aof = master.aof();
    assert_eq!(positions(&aof, "SET", "k").len(), 1, "{aof:?}");
    assert!(positions(&aof, "PERSIST", "k").is_empty(), "{aof:?}");
    assert!(positions(&aof, "SET", "missing").is_empty(), "{aof:?}");
    assert!(positions(&aof, "DEL", "missing").is_empty(), "{aof:?}");
    assert!(positions(&aof, "EXPIRE", "t").is_empty(), "{aof:?}");
    assert!(positions(&aof, "PEXPIREAT", "t").is_empty(), "{aof:?}");
    assert_eq!(positions(&aof, "SADD", "s").len(), 1, "{aof:?}");
    assert_eq!(positions(&aof, "SET", "nx-get").len(), 1, "{aof:?}");
    for args in nothing {
        let record: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        assert!(!aof.contains(&record), "{args:?} in the AOF: {aof:?}");
    }
    for command in ["LINSERT", "MOVE", "COPY", "MSETNX", "SMOVE"] {
        assert!(
            !aof.iter().any(|record| record[0] == command),
            "{command} in the AOF: {aof:?}"
        );
    }
}

/// SETs over strings at their length, which write each one's block in place
/// (#240): 20 KB strings in slabs, 40 KB ones in the system allocator's
/// blocks. The replica, and a replay of the AOF, hold what the master does.
#[test]
fn strings_written_in_place_converge_on_the_replica_and_the_aof() {
    let mut master = Server::with_aof();
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());
    let value = |len: usize, round: usize, k: usize| -> String {
        (0..len)
            .map(|i| (b'a' + ((i * 7 + round * 13 + k) % 26) as u8) as char)
            .collect()
    };
    let keys = 40;
    for round in 0..10 {
        for k in 0..keys {
            let len = if k % 2 == 0 { 20_000 } else { 40_000 };
            m.ok(&["SET", &format!("big:{k}"), &value(len, round, k)]);
        }
    }
    caught_up(&mut m, &mut r);
    let want = dataset(&mut m);
    assert_eq!(want.len(), keys);
    assert_eq!(dataset(&mut r), want, "the replica");
    for k in 0..keys {
        let key = format!("big:{k}");
        assert_eq!(m.cmd(&["DIGEST", &key]), r.cmd(&["DIGEST", &key]), "{key}");
    }
    aof_holds(&master, "SET", keys * 10 + 1);
    master.restart();
    let mut m = master.conn();
    assert_eq!(dataset(&mut m), want, "the AOF replayed");
}

// ── FT.SEARCH counts beside keys with a time to live ─────────────────────────
//
// `FT.SEARCH` without a KNN clause counts and pages its matches from the
// postings (`page_from_postings`). The keys past their time that nothing
// has deleted yet are found in the expiry lists, gone through only as far
// as a key may be due (`ShardMap::due_looks`): after a sweep, the near list
// alone, until its horizon; before the first one, all of them. Where that is
// more keys than there are matches, the documents are read instead. Either
// way the count is exact. No counter says which way a search went: these
// tests check what it answers.

/// An index `idx` of the hashes `doc:*`, with a TAG field `t`.
fn tag_index(c: &mut Conn) {
    c.ok(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "t",
        "TAG",
    ]);
}

/// `@t:{a}`: the count of `LIMIT 0 0`, and the keys of a page that holds
/// every match, sorted.
fn tagged(c: &mut Conn) -> (i64, Vec<String>) {
    let count = match c.cmd(&["FT.SEARCH", "idx", "@t:{a}", "LIMIT", "0", "0"]) {
        V::Array(parts) => parts[0].int(),
        other => panic!("FT.SEARCH: {other:?}"),
    };
    let page = c.cmd(&[
        "FT.SEARCH",
        "idx",
        "@t:{a}",
        "NOCONTENT",
        "LIMIT",
        "0",
        "100000",
    ]);
    let parts = match page {
        V::Array(parts) => parts,
        other => panic!("FT.SEARCH: {other:?}"),
    };
    assert_eq!(parts[0].int(), count, "the count of the page");
    let mut keys: Vec<String> = parts[1..].iter().map(|k| k.text().unwrap()).collect();
    keys.sort();
    (count, keys)
}

/// `doc:{i}` for each `i`, sorted as [`tagged`] sorts them.
fn doc_keys(ids: impl Iterator<Item = usize>) -> Vec<String> {
    let mut keys: Vec<String> = ids.map(|i| format!("doc:{i}")).collect();
    keys.sort();
    keys
}

/// Every command of `commands`, in pipelines, none of them refused.
fn write_all(c: &mut Conn, commands: &[Vec<String>]) {
    for chunk in commands.chunks(500) {
        let args: Vec<Vec<&str>> = chunk
            .iter()
            .map(|command| command.iter().map(String::as_str).collect())
            .collect();
        for (reply, args) in c.pipeline(&args).iter().zip(&args) {
            assert!(!matches!(reply, V::Error(_)), "{args:?}: {reply:?}");
        }
    }
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

/// `count` keys `pad:*` (not documents) set to live an hour.
fn hour_pads(count: usize) -> Vec<Vec<String>> {
    (0..count)
        .map(|i| owned(&["SET", &format!("pad:{i}"), "x", "EX", "3600"]))
        .collect()
}

/// More keys set to live an hour than the search has matches, every
/// document among them. Past the first sweep none of them may come due
/// before the horizon, so the lists are not gone through and the count and
/// the page come from the postings; they are exact. A matching document
/// past its time (active expiry off, so nothing deletes it) is neither
/// counted nor shown.
#[test]
fn a_search_counts_its_matches_among_keys_set_to_live_an_hour() {
    let s = Server::start(&["--enable-debug-command", "yes"]);
    let mut c = s.conn();
    tag_index(&mut c);
    let mut writes = Vec::new();
    for i in 0..150 {
        let key = format!("doc:{i}");
        let tag = if i % 3 == 2 { "b" } else { "a" };
        writes.push(owned(&["HSET", &key, "t", tag]));
        writes.push(owned(&["EXPIRE", &key, "3600"]));
    }
    writes.extend(hour_pads(3_000));
    write_all(&mut c, &writes);
    let want = doc_keys((0..150).filter(|i| i % 3 != 2));
    assert_eq!(want.len(), 100);
    // The expiry cycle runs ten times a second, and sweeps each shard's
    // lists on its first pass over keys with a time to live.
    thread::sleep(Duration::from_millis(1_500));
    assert_eq!(tagged(&mut c), (100, want.clone()));

    c.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    assert_eq!(c.cmd(&["HSET", "doc:gone", "t", "a"]).int(), 1);
    assert_eq!(c.cmd(&["PEXPIRE", "doc:gone", "50"]).int(), 1);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(tagged(&mut c), (100, want.clone()));
    // A document set to live an hour that matches comes in.
    assert_eq!(c.cmd(&["HSET", "doc:new", "t", "a"]).int(), 1);
    assert_eq!(c.cmd(&["EXPIRE", "doc:new", "3600"]).int(), 1);
    let mut with_new = want;
    with_new.push("doc:new".into());
    with_new.sort();
    assert_eq!(tagged(&mut c), (101, with_new));
    c.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "1"]);
}

/// On a replica, which deletes nothing for its time and sweeps no lists: a
/// matching document past its time is neither counted nor shown, with fewer
/// keys with a time to live than there are matches (the lists gone through)
/// and with more (the documents read). Then on the master, whose sweep is
/// off: the replica is asked first, as a read of the document on the master
/// would delete it and send the deletion on.
#[test]
fn a_replica_counts_no_match_past_its_time() {
    let master = Server::start(&["--enable-debug-command", "yes"]);
    let replica = Server::replica_of(&master);
    let (mut m, mut r) = (master.conn(), replica.conn());
    m.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    tag_index(&mut m);
    let mut writes: Vec<Vec<String>> = (0..60)
        .map(|i| owned(&["HSET", &format!("doc:{i}"), "t", "a"]))
        .collect();
    writes.push(owned(&["HSET", "doc:gone", "t", "a"]));
    writes.push(owned(&["PEXPIRE", "doc:gone", "200"]));
    write_all(&mut m, &writes);
    caught_up(&mut m, &mut r);
    thread::sleep(Duration::from_millis(400));
    let want = doc_keys(0..60);
    assert_eq!(tagged(&mut r), (60, want.clone()), "the replica");

    write_all(&mut m, &hour_pads(2_000));
    caught_up(&mut m, &mut r);
    assert_eq!(tagged(&mut r), (60, want.clone()), "the replica, many keys");
    assert_eq!(tagged(&mut m), (60, want), "the master");
}

/// Right after a start, before any sweep has sorted the keys with a time to
/// live (active expiry off from the first command, before any key has one),
/// and right after a restart that loads them: the count is exact, with
/// fewer keys with a time to live than there are matches and with more.
#[test]
fn a_search_right_after_start_counts_exactly() {
    let mut s = Server::start(&["--aof", "--enable-debug-command", "yes"]);
    let mut c = s.conn();
    c.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    tag_index(&mut c);
    let mut writes: Vec<Vec<String>> = (0..60)
        .map(|i| owned(&["HSET", &format!("doc:{i}"), "t", "a"]))
        .collect();
    writes.push(owned(&["HSET", "doc:gone", "t", "a"]));
    writes.push(owned(&["PEXPIRE", "doc:gone", "100"]));
    write_all(&mut c, &writes);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        tagged(&mut c),
        (60, doc_keys(0..60)),
        "few keys with a time"
    );

    let mut writes = Vec::new();
    for i in 60..120 {
        let key = format!("doc:{i}");
        writes.push(owned(&["HSET", &key, "t", "a"]));
        writes.push(owned(&["EXPIRE", &key, "3600"]));
    }
    writes.extend(hour_pads(2_000));
    write_all(&mut c, &writes);
    let want = doc_keys(0..120);
    assert_eq!(tagged(&mut c), (120, want.clone()), "many keys with a time");

    s.restart();
    let mut c = s.conn();
    assert_eq!(tagged(&mut c), (120, want), "after a restart");
}

/// `SORT ... STORE` by keys its patterns name, one of them past its time: a
/// replica and a replay of the AOF have the list the master stored.
#[test]
fn a_sort_stored_by_keys_past_their_time_is_the_same_everywhere() {
    let mut master = Server::start(&["--aof", "--enable-debug-command", "yes"]);
    let replica = Server::replica_of(&master);
    let mut m = master.conn();
    let mut r = replica.conn();
    // Nothing but a command that names the key deletes it.
    m.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    for db in ["0", "1"] {
        m.ok(&["SELECT", db]);
        m.cmd(&["RPUSH", "ids", "1", "2", "3"]);
        m.cmd(&["RPUSH", "own", "1", "2", "3"]);
        m.ok(&[
            "MSET", "w_1", "9", "w_2", "2", "w_3", "3", "n_2", "two", "n_3", "three",
        ]);
        m.ok(&["SET", "n_1", "one"]);
        for id in ["1", "2", "3"] {
            m.cmd(&["HSET", &format!("h_{id}"), "f", &format!("f{id}")]);
        }
        m.ok(&["SET", "was_string", "x"]);
        m.cmd(&["RPUSH", "emptied", "x"]);
        for key in ["w_1", "n_1", "h_1"] {
            assert_eq!(m.cmd(&["PEXPIRE", key, "50"]), V::Int(1));
        }
    }
    thread::sleep(Duration::from_millis(100));

    let mut stored = vec![
        "by",
        "get",
        "field",
        "was_string",
        "own",
        "emptied",
        "queued",
    ];
    for db in ["0", "1"] {
        m.ok(&["SELECT", db]);
        for (sort, count) in [
            (vec!["SORT", "ids", "BY", "w_*", "STORE", "by"], 3),
            (
                vec!["SORT", "ids", "GET", "#", "GET", "n_*", "STORE", "get"],
                6,
            ),
            (vec!["SORT", "ids", "GET", "h_*->f", "STORE", "field"], 3),
            (
                vec!["sort", "ids", "by", "w_*", "desc", "store", "was_string"],
                3,
            ),
            (vec!["SORT", "own", "BY", "w_*", "STORE", "own"], 3),
            (
                vec![
                    "SORT", "ids", "BY", "w_*", "LIMIT", "9", "9", "STORE", "emptied",
                ],
                0,
            ),
        ] {
            assert_eq!(m.cmd(&sort), V::Int(count), "{sort:?}");
        }
        m.ok(&["MULTI"]);
        m.cmd(&["INCR", "with"]);
        m.cmd(&["SORT", "ids", "BY", "w_*", "GET", "n_*", "STORE", "queued"]);
        assert_eq!(m.cmd(&["EXEC"]), V::Array(vec![V::Int(1), V::Int(3)]));
        if cfg!(feature = "lua") {
            let script = "return redis.call('SORT', 'ids', 'BY', 'w_*', 'STORE', KEYS[1])";
            assert_eq!(m.cmd(&["EVAL", script, "1", "scripted"]), V::Int(3));
        }
    }
    if cfg!(feature = "lua") {
        stored.push("scripted");
    }

    let texts = |c: &mut Conn, key: &str| -> Vec<String> {
        match c.cmd(&["LRANGE", key, "0", "-1"]) {
            V::Array(items) => items.iter().map(|v| v.text().unwrap()).collect(),
            other => panic!("{key}: {other:?}"),
        }
    };
    let lists = |c: &mut Conn| -> Vec<(String, Vec<String>)> {
        let mut all = Vec::new();
        for db in ["0", "1"] {
            c.ok(&["SELECT", db]);
            for key in &stored {
                all.push((format!("{db}:{key}"), texts(c, key)));
            }
        }
        all
    };
    let on_master = lists(&mut m);
    assert_eq!(on_master[0].1, ["1", "2", "3"], "sorted without `w_1`");
    assert_eq!(on_master[1].1, ["1", "", "2", "two", "3", "three"]);
    assert_eq!(on_master[2].1, ["", "f2", "f3"]);
    r.ok(&["SELECT", "1"]);
    caught_up(&mut m, &mut r);
    assert_eq!(lists(&mut r), on_master, "the replica");

    // One step: what is deleted and what is pushed are not to be parted.
    aof_holds(&master, "RPUSH", 2);
    let mut aof = master.aof();
    aof.retain(|command| command[0] != "SELECT");
    for at in positions(&aof, "RPUSH", "by") {
        let around: Vec<&str> = [at - 2, at - 1, at + 1]
            .iter()
            .map(|&i| aof[i][0].as_str())
            .collect();
        assert_eq!(around, ["MULTI", "DEL", "EXEC"]);
    }
    drop(m);
    master.restart();
    assert_eq!(lists(&mut master.conn()), on_master, "a replay of the AOF");
}

/// What a `SORT ... STORE` stores, on the master, its replica and the master
/// after a replay of its AOF: the first of a set in the order it is kept in
/// (`BY nosort`), and members that are the same number, which sort alike.
#[test]
fn a_sort_stored_in_a_sets_own_order_is_the_same_everywhere() {
    let mut master = Server::with_aof();
    let replica = Server::replica_of(&master);
    let mut m = master.conn();
    let mut r = replica.conn();

    let words: Vec<String> = (0..1000).map(|i| format!("member-{i}")).collect();
    let ties: Vec<String> = (0..600)
        .flat_map(|i| [format!("{i}"), format!("{i}.0"), format!("0{i}")])
        .collect();
    for (key, members) in [("words", &words), ("ties", &ties)] {
        let mut add = vec!["SADD", key];
        add.extend(members.iter().map(String::as_str));
        assert_eq!(m.cmd(&add), V::Int(members.len() as i64));
    }
    // From a list, a sorted set and a set of integers as well: every
    // `STORE` is sent alike.
    m.cmd(&["RPUSH", "list", "3", "1", "2"]);
    m.cmd(&["ZADD", "scores", "3", "a", "1", "b", "2", "c"]);
    m.cmd(&["SADD", "numbers", "3", "1", "2"]);
    let mut stored = Vec::new();
    for (i, sort) in [
        &["SORT", "words", "BY", "nosort", "LIMIT", "0", "10"][..],
        &["SORT", "words", "BY", "nosort"],
        &["SORT", "ties"],
        &["SORT", "ties", "DESC", "LIMIT", "5", "100"],
        &[
            "SORT", "ties", "BY", "nosort", "GET", "#", "LIMIT", "0", "7",
        ],
        &["SORT", "words", "ALPHA"],
        &["SORT", "list"],
        &["SORT", "scores", "BY", "nosort", "DESC"],
        &["SORT", "numbers", "DESC"],
        &["SORT", "absent"],
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("stored-{i}");
        let mut sort = sort.to_vec();
        sort.extend(["STORE", &key]);
        assert!(m.cmd(&sort).int() >= 0, "{sort:?}");
        stored.push(key);
    }
    let lists = |c: &mut Conn| -> Vec<(String, V)> {
        stored
            .iter()
            .map(|key| (key.clone(), c.cmd(&["LRANGE", key, "0", "-1"])))
            .collect()
    };
    let on_master = lists(&mut m);
    assert!(matches!(&on_master[0].1, V::Array(items) if items.len() == 10));
    caught_up(&mut m, &mut r);
    assert!(lists(&mut r) == on_master, "the replica stored other lists");
    aof_holds(&master, "RPUSH", stored.len() - 1);
    assert!(positions(&master.aof(), "SORT", "words").is_empty());
    drop(m);
    master.restart();
    assert!(
        lists(&mut master.conn()) == on_master,
        "a replay of the AOF stored other lists"
    );
}
