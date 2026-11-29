#![allow(clippy::disallowed_methods)]
// tests/hash_field_expiry.rs
//
// A hash field's expiry, as the readers of the write stream see it: a
// replica that lags behind a delaying proxy, one that syncs while deadlines
// pass, and the AOF replayed after a kill. Only the master removes a field
// for its deadline, and its `HDEL` (or the `DEL` of a hash it emptied) is in
// the stream before any write that found the field gone.
//
// The I/O model is the platform's own unless `KIVIDB_TEST_IO_MODEL` says.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

mod common;
use common::{free_port, restart_verified, start_verified};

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

fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

// ── Delaying proxy ────────────────────────────────────────────────────────────

/// Between a replica and its master: what the master sends reaches the
/// replica `delay` later, in order; what the replica sends goes straight
/// through. [`Proxy::cut`] drops every connection it carries.
struct Proxy {
    port: u16,
    stop: Arc<AtomicBool>,
    sockets: Arc<Mutex<Vec<TcpStream>>>,
}

impl Proxy {
    fn to(master: u16, delay: Duration) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let sockets: Arc<Mutex<Vec<TcpStream>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let (stop, sockets) = (Arc::clone(&stop), Arc::clone(&sockets));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let Ok((down, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    };
                    down.set_nonblocking(false).unwrap();
                    let Ok(up) = TcpStream::connect(("127.0.0.1", master)) else {
                        continue;
                    };
                    sockets
                        .lock()
                        .unwrap()
                        .extend([down.try_clone().unwrap(), up.try_clone().unwrap()]);
                    pipe(up.try_clone().unwrap(), down.try_clone().unwrap(), delay);
                    pipe(down, up, Duration::ZERO);
                }
            });
        }
        Proxy {
            port,
            stop,
            sockets,
        }
    }

    /// Every connection it carries closed, as a network that fails.
    fn cut(&self) {
        for socket in self.sockets.lock().unwrap().drain(..) {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.cut();
    }
}

/// Pieces read and when, waiting to be written.
type Held = Arc<(Mutex<VecDeque<(Instant, Vec<u8>)>>, Condvar)>;

/// Copy `from` to `to`, each piece held back `delay` from when it was read.
fn pipe(mut from: TcpStream, mut to: TcpStream, delay: Duration) {
    let queue: Held = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
    let done = Arc::new(AtomicBool::new(false));
    {
        let (queue, done) = (Arc::clone(&queue), Arc::clone(&done));
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match from.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let (lock, ready) = &*queue;
                        lock.lock()
                            .unwrap()
                            .push_back((Instant::now() + delay, buf[..n].to_vec()));
                        ready.notify_one();
                    }
                }
            }
            done.store(true, Ordering::Relaxed);
            queue.1.notify_one();
        });
    }
    std::thread::spawn(move || {
        loop {
            let next = {
                let (lock, ready) = &*queue;
                let mut pending = lock.lock().unwrap();
                while pending.is_empty() && !done.load(Ordering::Relaxed) {
                    pending = ready
                        .wait_timeout(pending, Duration::from_millis(50))
                        .unwrap()
                        .0;
                }
                pending.pop_front()
            };
            let Some((at, bytes)) = next else {
                let _ = to.shutdown(Shutdown::Both);
                return;
            };
            if let Some(wait) = at.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
            if to.write_all(&bytes).is_err() {
                return;
            }
        }
    });
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// What `key` holds, as a reader sees it: its type and contents, fields in
/// order of name.
fn value(c: &mut Conn, key: &str) -> String {
    match c.cmd(&["TYPE", key]).s() {
        "hash" => {
            let flat = c.cmd(&["HGETALL", key]);
            let flat = flat.arr();
            let mut pairs: Vec<String> = flat
                .chunks(2)
                .map(|p| format!("{}={}", p[0].s(), p[1].s()))
                .collect();
            pairs.sort();
            format!("hash{pairs:?}")
        }
        "list" => format!("list{:?}", c.cmd(&["LRANGE", key, "0", "-1"])),
        "none" => "none".to_string(),
        other => other.to_string(),
    }
}

/// Master and replica agree on every key of `keys`, once the replica has
/// caught up and the master's sweep has had time to send what came due.
fn assert_same_keys(master: &mut Conn, replica: &mut Conn, keys: &[String]) {
    std::thread::sleep(Duration::from_millis(400));
    wait_caught_up(master, replica);
    let mut differ = Vec::new();
    for key in keys {
        let (m, r) = (value(master, key), value(replica, key));
        if m != r {
            differ.push(format!("{key}: master {m}, replica {r}"));
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {} keys differ:\n{}",
        differ.len(),
        keys.len(),
        differ.join("\n")
    );
}

/// A replica of `master` behind a proxy that holds back the master's stream
/// `lag`.
fn replica_behind(master: &Server, lag: Duration) -> (Server, Proxy) {
    let proxy = Proxy::to(master.port, lag);
    let replica = Server::start(&[]);
    let mut r = replica.conn();
    assert_eq!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &proxy.port.to_string()])
            .s(),
        "OK"
    );
    wait_link_up(&mut r);
    (replica, proxy)
}

/// The writes of the issue's reproduction, each made just before, at, or
/// just after a field's deadline: `HINCRBY`, `HINCRBYFLOAT`, `HSETNX`,
/// `HPEXPIRE … XX` and `… GT`, `HPERSIST`. Each key is `{f: 5, keep: 1}`,
/// `f` due 40 to 100 ms on. Returns the keys.
fn writes_near_deadlines(c: &mut Conn, prefix: &str, n: usize) -> Vec<String> {
    let start = unix_ms_now() + 40;
    let mut plan = Vec::with_capacity(n);
    for i in 0..n {
        let key = format!("{prefix}:{i}");
        let at = start + (i as u64 % 60);
        c.cmd(&["HSET", &key, "f", "5", "keep", "1"]);
        c.cmd(&["HPEXPIREAT", &key, &at.to_string(), "FIELDS", "1", "f"]);
        // From 2 ms before the deadline to 2 ms after it.
        plan.push((at + (i as u64 % 5)).saturating_sub(2));
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| plan[i]);
    for i in order {
        let key = format!("{prefix}:{i}");
        let wait = plan[i].saturating_sub(unix_ms_now());
        std::thread::sleep(Duration::from_millis(wait));
        match i % 7 {
            0 => c.cmd(&["HINCRBY", &key, "f", "1"]),
            1 => c.cmd(&["HINCRBYFLOAT", &key, "f", "0.5"]),
            2 => c.cmd(&["HSETNX", &key, "f", "new"]),
            3 => c.cmd(&["HPEXPIRE", &key, "60000", "XX", "FIELDS", "1", "f"]),
            4 => c.cmd(&["HPEXPIRE", &key, "60000", "GT", "FIELDS", "1", "f"]),
            5 => c.cmd(&["HPERSIST", &key, "FIELDS", "1", "f"]),
            _ => c.cmd(&["HGETEX", &key, "PERSIST", "FIELDS", "1", "f"]),
        };
    }
    (0..n).map(|i| format!("{prefix}:{i}")).collect()
}

// ── Replication ───────────────────────────────────────────────────────────────

#[test]
fn the_master_says_it_sends_the_deletion_of_the_fields_it_expires() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let info = c.cmd(&["INFO", "server"]);
    assert!(
        info.s()
            .lines()
            .any(|l| l.trim() == "kividb_expired_fields_propagated:1"),
        "{info:?}"
    );
}

#[test]
fn a_lagging_replica_agrees_with_writes_near_field_deadlines() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::from_millis(20));
    let (mut m, mut r) = (master.conn(), replica.conn());
    let keys = writes_near_deadlines(&mut m, "lag", 140);
    assert_same_keys(&mut m, &mut r, &keys);
}

/// `HPERSIST` reaches a lagging replica after the field's deadline has
/// passed there: it is applied all the same, and the field lives on both.
#[test]
fn hpersist_that_arrives_after_the_deadline_is_applied() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::from_millis(60));
    let (mut m, mut r) = (master.conn(), replica.conn());
    let mut keys = Vec::new();
    for i in 0..20 {
        let key = format!("persist:{i}");
        m.cmd(&["HSET", &key, "f", "5"]);
        m.cmd(&["HPEXPIRE", &key, "30", "FIELDS", "1", "f"]);
        assert_eq!(
            m.cmd(&["HPERSIST", &key, "FIELDS", "1", "f"]),
            V::Arr(vec![V::Int(1)])
        );
        keys.push(key);
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_same_keys(&mut m, &mut r, &keys);
    for key in &keys {
        assert_eq!(r.cmd(&["HGET", key, "f"]).s(), "5", "{key}");
        assert_eq!(
            r.cmd(&["HPTTL", key, "FIELDS", "1", "f"]),
            V::Arr(vec![V::Int(-1)])
        );
    }
}

/// The hash's last field expires, and the key is then written as a list:
/// the replica has the hash's deletion before the `LPUSH`.
#[test]
fn a_hash_emptied_by_its_deadlines_can_become_another_type_on_the_replica() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::from_millis(20));
    let (mut m, mut r) = (master.conn(), replica.conn());
    let keys: Vec<String> = (0..30).map(|i| format!("type:{i}")).collect();
    for key in &keys {
        m.cmd(&["HSET", key, "f", "5"]);
        m.cmd(&["HPEXPIRE", key, "20", "FIELDS", "1", "f"]);
    }
    std::thread::sleep(Duration::from_millis(60));
    for key in &keys {
        // Whether the sweep has come to it yet or not, a read takes it.
        assert_eq!(m.cmd(&["HGET", key, "f"]), V::Nil);
        assert_eq!(m.cmd(&["LPUSH", key, "x"]).i(), 1);
    }
    assert_same_keys(&mut m, &mut r, &keys);
    for key in &keys {
        assert_eq!(r.cmd(&["TYPE", key]).s(), "list");
    }
}

/// A replica that waits for its master's `HDEL` hides the field from its
/// readers meanwhile, and does not remove it itself.
#[test]
fn a_replica_hides_a_due_field_until_the_master_sends_its_deletion() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::ZERO);
    let (mut m, mut r) = (master.conn(), replica.conn());
    m.cmd(&["HSET", "h", "f", "5", "keep", "1"]);
    m.cmd(&["HPEXPIRE", "h", "300", "FIELDS", "1", "f"]);
    wait_caught_up(&mut m, &mut r);
    // The master stopped: no `HDEL` can come.
    master.signal(libc::SIGSTOP);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(r.cmd(&["HGET", "h", "f"]), V::Nil);
    assert_eq!(r.cmd(&["HLEN", "h"]).i(), 1);
    assert_eq!(r.cmd(&["HKEYS", "h"]), V::Arr(vec![V::Str("keep".into())]));
    master.signal(libc::SIGCONT);
    std::thread::sleep(Duration::from_millis(300));
    assert_same_keys(&mut m, &mut r, &["h".to_string()]);
}

/// Deadlines that pass while a replica syncs: the master's writes made just
/// before them are applied to the fields as the master had them.
#[test]
fn a_full_sync_across_field_deadlines_agrees_with_the_master() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    // Enough for the sync to take a while.
    for i in 0..20_000 {
        m.cmd(&["SET", &format!("filler:{i}"), "x"]);
    }
    let keys: Vec<String> = (0..100).map(|i| format!("sync:{i}")).collect();
    let at = unix_ms_now() + 400;
    for key in &keys {
        m.cmd(&["HSET", key, "f", "5", "keep", "1"]);
        m.cmd(&["HPEXPIREAT", key, &at.to_string(), "FIELDS", "1", "f"]);
    }
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let env = vec![(
        "KIVIDB_TEST_FULL_SYNC_LOAD_DELAY_MS".to_string(),
        "600".to_string(),
    )];
    let child = kividb(&dir, port, &[], &env);
    let replica = Server {
        port,
        dir,
        child,
        args: Vec::new(),
        env,
    };
    let mut r = replica.conn();
    r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]);
    // Just before the deadline, while the replica is in its sync.
    std::thread::sleep(Duration::from_millis(
        at.saturating_sub(unix_ms_now()).saturating_sub(5),
    ));
    for key in &keys {
        m.cmd(&["HINCRBY", key, "f", "1"]);
    }
    wait_link_up(&mut r);
    assert_same_keys(&mut m, &mut r, &keys);
}

/// A replica cut off while fields expire continues by a partial resync and
/// ends where its master is.
#[test]
fn a_partial_resync_across_field_deadlines_agrees_with_the_master() {
    let master = Server::start(&[]);
    let (replica, proxy) = replica_behind(&master, Duration::ZERO);
    let (mut m, mut r) = (master.conn(), replica.conn());
    let keys: Vec<String> = (0..50).map(|i| format!("psync:{i}")).collect();
    for key in &keys {
        m.cmd(&["HSET", key, "f", "5", "keep", "1"]);
        m.cmd(&["HPEXPIRE", key, "150", "FIELDS", "1", "f"]);
    }
    wait_caught_up(&mut m, &mut r);
    proxy.cut();
    std::thread::sleep(Duration::from_millis(100));
    for key in &keys {
        m.cmd(&["HINCRBY", key, "f", "1"]);
    }
    std::thread::sleep(Duration::from_millis(200));
    for key in &keys {
        m.cmd(&["HINCRBY", key, "f", "1"]);
    }
    wait_link_up(&mut r);
    assert_same_keys(&mut m, &mut r, &keys);
    assert!(
        replica.log().contains("Partial resync"),
        "not a partial resync: {}",
        replica.log()
    );
}

/// A transaction and a script that find a field due: its `HDEL` goes with
/// their writes, before the write that found it gone.
#[test]
fn a_transaction_and_a_script_that_find_a_field_due_agree_on_the_replica() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::from_millis(10));
    let (mut m, mut r) = (master.conn(), replica.conn());
    for key in ["tx", "lua"] {
        m.cmd(&["HSET", key, "f", "5", "keep", "1"]);
        m.cmd(&["HPEXPIRE", key, "20", "FIELDS", "1", "f"]);
    }
    std::thread::sleep(Duration::from_millis(60));
    m.cmd(&["MULTI"]);
    m.cmd(&["HGET", "tx", "f"]);
    m.cmd(&["HINCRBY", "tx", "f", "1"]);
    assert_eq!(m.cmd(&["EXEC"]), V::Arr(vec![V::Nil, V::Int(1)]));
    let script = "redis.call('HINCRBY', KEYS[1], 'f', 1) return redis.call('HGET', KEYS[1], 'f')";
    if let V::Str(out) = m.cmd(&["EVAL", script, "1", "lua"]) {
        assert_eq!(out, "1");
    }
    assert_same_keys(&mut m, &mut r, &["tx".to_string(), "lua".to_string()]);
}

/// A field that expires on the master breaks a `WATCH` of its hash, is
/// announced as `hexpired`, and the emptied hash as `del`.
#[test]
fn an_expired_field_breaks_a_watch_and_is_announced() {
    let master = Server::start(&[]);
    let mut c = master.conn();
    c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "Ehg"]);
    let mut sub = master.conn();
    assert_eq!(
        sub.cmd(&["SUBSCRIBE", "__keyevent@0__:hexpired", "__keyevent@0__:del"])
            .arr()
            .len(),
        3
    );
    sub.read();
    c.cmd(&["HSET", "w", "f", "5"]);
    c.cmd(&["HPEXPIRE", "w", "50", "FIELDS", "1", "f"]);
    let mut watcher = master.conn();
    watcher.cmd(&["WATCH", "w"]);
    std::thread::sleep(Duration::from_millis(300));
    watcher.cmd(&["MULTI"]);
    watcher.cmd(&["SET", "other", "1"]);
    assert_eq!(watcher.cmd(&["EXEC"]), V::Nil, "the watch held");
    let first = sub.read();
    assert_eq!(first.arr()[1].s(), "__keyevent@0__:hexpired");
    assert_eq!(first.arr()[2].s(), "w");
    let second = sub.read();
    assert_eq!(second.arr()[1].s(), "__keyevent@0__:del");
}

/// A document whose indexed field expires leaves the index's answers, on
/// the master and on its replica.
#[test]
fn an_expired_indexed_field_leaves_the_index_on_master_and_replica() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::from_millis(10));
    let (mut m, mut r) = (master.conn(), replica.conn());
    let created = m.cmd(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "n",
        "NUMERIC",
    ]);
    assert_eq!(created.s(), "OK");
    m.cmd(&["HSET", "doc:1", "n", "7", "other", "x"]);
    m.cmd(&["HPEXPIRE", "doc:1", "50", "FIELDS", "1", "n"]);
    std::thread::sleep(Duration::from_millis(400));
    wait_caught_up(&mut m, &mut r);
    for c in [&mut m, &mut r] {
        let found = c.cmd(&["FT.SEARCH", "idx", "@n:[0 10]", "NOCONTENT"]);
        assert_eq!(found.arr()[0], V::Int(0), "{found:?}");
    }
}

/// A master that does not say it sends the deletion of the fields it
/// expires is followed as before: the replica expires fields itself.
#[test]
fn a_replica_of_a_master_that_does_not_say_so_expires_fields_itself() {
    let mut master = Server::start(&[]);
    master.env = vec![(
        "KIVIDB_TEST_NO_FIELD_EXPIRY_CAPABILITY".to_string(),
        "1".to_string(),
    )];
    master.kill();
    master.restart();
    let (replica, _proxy) = replica_behind(&master, Duration::ZERO);
    let (mut m, mut r) = (master.conn(), replica.conn());
    m.cmd(&["HSET", "h", "f", "5", "keep", "1"]);
    m.cmd(&["HPEXPIRE", "h", "200", "FIELDS", "1", "f"]);
    wait_caught_up(&mut m, &mut r);
    assert!(
        replica
            .log()
            .contains("this replica expires hash fields itself"),
        "{}",
        replica.log()
    );
    master.signal(libc::SIGSTOP);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(r.cmd(&["HGETALL", "h"]).arr().len(), 2);
    master.signal(libc::SIGCONT);
    assert_same_keys(&mut m, &mut r, &["h".to_string()]);
}

// ── AOF ───────────────────────────────────────────────────────────────────────

/// What each key holds on `c`.
fn snapshot_of(c: &mut Conn, keys: &[String]) -> Vec<String> {
    keys.iter()
        .map(|k| format!("{k}: {}", value(c, k)))
        .collect()
}

/// Writes after field deadlines, and a type change after the last field
/// went: each comes back after a kill as the master had it.
fn writes_after_deadlines(c: &mut Conn) -> Vec<String> {
    let mut keys = Vec::new();
    for i in 0..5 {
        let key = format!("aof:{i}");
        c.cmd(&["HSET", &key, "f", "5", "keep", "1"]);
        c.cmd(&["HPEXPIRE", &key, "20", "FIELDS", "1", "f"]);
        keys.push(key);
    }
    c.cmd(&["HSET", "aof:type", "f", "5"]);
    c.cmd(&["HPEXPIRE", "aof:type", "20", "FIELDS", "1", "f"]);
    keys.push("aof:type".to_string());
    // Past every deadline, before the sweep could come to all of them.
    std::thread::sleep(Duration::from_millis(30));
    let writes: [&[&str]; 5] = [
        &["HINCRBY", "aof:0", "f", "1"],
        &["HINCRBYFLOAT", "aof:1", "f", "1.5"],
        &["HSETNX", "aof:2", "f", "new"],
        &["HPERSIST", "aof:3", "FIELDS", "1", "f"],
        &["HPEXPIRE", "aof:4", "60000", "XX", "FIELDS", "1", "f"],
    ];
    for write in writes {
        c.cmd(write);
    }
    c.cmd(&["HGET", "aof:type", "f"]);
    assert_eq!(c.cmd(&["LPUSH", "aof:type", "x"]).i(), 1);
    keys
}

#[test]
fn writes_after_field_deadlines_come_back_after_a_kill() {
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    c.cmd(&["CONFIG", "SET", "appendfsync", "always"]);
    let keys = writes_after_deadlines(&mut c);
    let before = snapshot_of(&mut c, &keys);
    wait_until("the HDELs to reach the AOF", 10, || {
        count(&server.aof(), b"HDEL") >= 1
    });
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_eq!(snapshot_of(&mut c, &keys), before);
    // The no-ops are not logged.
    let aof = server.aof();
    assert_eq!(count(&aof, b"HPERSIST"), 0, "a no-op HPERSIST was logged");
}

#[test]
fn writes_after_field_deadlines_come_back_after_a_rewrite_and_a_kill() {
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    c.cmd(&["CONFIG", "SET", "appendfsync", "always"]);
    let keys = writes_after_deadlines(&mut c);
    let before = snapshot_of(&mut c, &keys);
    assert!(!matches!(c.cmd(&["BGREWRITEAOF"]), V::Err(_)));
    wait_until("the rewrite to end", 30, || {
        c.info("persistence", "aof_rewrite_in_progress") == "0"
    });
    // And writes after the rewrite.
    c.cmd(&["HSET", "after", "f", "5"]);
    c.cmd(&["HPEXPIRE", "after", "20", "FIELDS", "1", "f"]);
    std::thread::sleep(Duration::from_millis(30));
    c.cmd(&["HINCRBY", "after", "f", "1"]);
    let mut keys = keys;
    keys.push("after".to_string());
    let before: Vec<String> = before
        .into_iter()
        .chain(snapshot_of(&mut c, &["after".to_string()]))
        .collect();
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_eq!(snapshot_of(&mut c, &keys), before);
}

// ── Search over fields past their deadline, not yet removed ──────────────────
//
// A field past its deadline that has not been removed yet (the master's
// sweep paused, or a replica waiting for the master's HDEL) is hidden from
// HGET. A query leaves it out the same way, and removes nothing.

fn ft_create(c: &mut Conn, spec: &str) {
    let mut args = vec!["FT.CREATE"];
    args.extend(spec.split_whitespace());
    assert_eq!(c.cmd(&args).s(), "OK", "FT.CREATE {spec}");
}

fn search_hits(c: &mut Conn, index: &str, query: &str) -> i64 {
    c.cmd(&["FT.SEARCH", index, query, "NOCONTENT"]).arr()[0].i()
}

fn shows(reply: &V, field: &str) -> bool {
    let field = V::Str(field.into());
    reply.arr()[1..]
        .iter()
        .any(|v| matches!(v, V::Arr(a) if a.contains(&field)))
}

const DOCS: &str = "idx ON HASH PREFIX 1 d: SCHEMA n NUMERIC SORTABLE t TAG o NUMERIC";

/// Paused expiry, and `d:1` whose `n` and `t` are due and still stored. No
/// hash command reads `d:1` afterwards: on a master it would remove them.
fn master_with_due_indexed_fields(extra: &[&str]) -> (Server, Conn) {
    let master = Server::start(extra);
    let mut m = master.conn();
    assert_eq!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).s(), "OK");
    ft_create(&mut m, DOCS);
    m.cmd(&["HSET", "d:1", "n", "7", "t", "red", "o", "1"]);
    m.cmd(&["HPEXPIRE", "d:1", "50", "FIELDS", "2", "n", "t"]);
    std::thread::sleep(Duration::from_millis(300));
    (master, m)
}

#[test]
fn ft_queries_leave_out_a_due_field_on_a_master() {
    let (_master, mut m) = master_with_due_indexed_fields(&[]);
    assert_eq!(search_hits(&mut m, "idx", "@n:[0 10]"), 0, "numeric");
    assert_eq!(search_hits(&mut m, "idx", "@t:{red}"), 0, "tag");
    assert_eq!(search_hits(&mut m, "idx", "@o:[0 5]"), 1, "a live field");
    let found = m.cmd(&["FT.SEARCH", "idx", "@o:[0 5]", "RETURN", "1", "n"]);
    assert!(!shows(&found, "n"), "RETURN: {found:?}");
    let rows = m.cmd(&["FT.AGGREGATE", "idx", "@o:[0 5]", "LOAD", "1", "@n"]);
    assert!(!shows(&rows, "n"), "LOAD: {rows:?}");
    ft_create(&mut m, "idx2 ON HASH PREFIX 1 d: SCHEMA n NUMERIC");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(search_hits(&mut m, "idx2", "@n:[0 10]"), 0, "backfill");
    assert_eq!(m.cmd(&["FT.DEBUG", "POSTINGS", "idx", "OFF"]).s(), "OK");
    assert_eq!(search_hits(&mut m, "idx", "@n:[0 10]"), 0, "scan");
}

/// Control: the hash read removes the fields, and the index follows.
#[test]
fn hash_reads_hide_a_due_field_on_a_master_with_expiry_paused() {
    let (_master, mut m) = master_with_due_indexed_fields(&[]);
    assert_eq!(m.cmd(&["HGET", "d:1", "n"]), V::Nil);
    assert_eq!(
        search_hits(&mut m, "idx", "@n:[0 10]"),
        0,
        "after a hash read"
    );
}

/// Queries remove nothing and log nothing: the removal stays the master's,
/// and reaches the AOF as an HDEL when a hash read makes it.
#[test]
fn ft_queries_leave_a_due_field_for_the_master_to_remove() {
    let (server, mut m) = master_with_due_indexed_fields(&["--aof"]);
    m.cmd(&["CONFIG", "SET", "appendfsync", "always"]);
    for _ in 0..3 {
        assert_eq!(search_hits(&mut m, "idx", "@n:[0 10]"), 0);
        m.cmd(&["FT.SEARCH", "idx", "@o:[0 5]", "RETURN", "1", "n"]);
        m.cmd(&["FT.AGGREGATE", "idx", "@o:[0 5]", "LOAD", "1", "@n"]);
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        count(&server.aof(), b"HDEL"),
        0,
        "a query removed the field"
    );
    assert_eq!(m.cmd(&["HGET", "d:1", "n"]), V::Nil);
    wait_until("the read's HDEL to reach the AOF", 10, || {
        count(&server.aof(), b"HDEL") == 1
    });
}

/// Twenty documents, `d:0` every field due and `d:1` only `n`.
fn twenty_docs_one_wholly_due(m: &mut Conn) {
    assert_eq!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).s(), "OK");
    ft_create(m, DOCS);
    for i in 0..20 {
        m.cmd(&["HSET", &format!("d:{i}"), "n", "1", "t", "a", "o", "1"]);
    }
    m.cmd(&["HPEXPIRE", "d:0", "50", "FIELDS", "3", "n", "t", "o"]);
    m.cmd(&["HPEXPIRE", "d:1", "50", "FIELDS", "1", "n"]);
    std::thread::sleep(Duration::from_millis(300));
}

/// The keys `query` finds: FT.SEARCH's total and keys, with and without
/// content, FT.AGGREGATE's keys, and its count.
fn found_by(c: &mut Conn, query: &str) -> (i64, Vec<String>, Vec<String>, Vec<String>, String) {
    let bare = c.cmd(&["FT.SEARCH", "idx", query, "NOCONTENT", "LIMIT", "0", "100"]);
    let bare_keys = bare.arr()[1..].iter().map(|k| k.s().to_string()).collect();
    let full = c.cmd(&["FT.SEARCH", "idx", query, "LIMIT", "0", "100"]);
    let full_keys = full.arr()[1..]
        .iter()
        .step_by(2)
        .map(|k| k.s().to_string())
        .collect();
    let rows = c.cmd(&[
        "FT.AGGREGATE",
        "idx",
        query,
        "LOAD",
        "1",
        "@__key",
        "LIMIT",
        "0",
        "100",
    ]);
    let agg_keys = rows.arr()[1..]
        .iter()
        .filter_map(|row| {
            row.arr()
                .chunks(2)
                .find(|kv| kv[0].s() == "__key")
                .map(|kv| kv[1].s().to_string())
        })
        .collect();
    let count = c.cmd(&[
        "FT.AGGREGATE",
        "idx",
        query,
        "GROUPBY",
        "0",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "c",
    ]);
    let count = count.arr()[1].arr()[1].s().to_string();
    (bare.arr()[0].i(), bare_keys, full_keys, agg_keys, count)
}

fn assert_wholly_due_left_out(c: &mut Conn, what: &str) {
    let d0 = "d:0".to_string();
    for query in ["*", "@o:[0 5]"] {
        let (total, bare, full, agg, count) = found_by(c, query);
        assert_eq!(total, 19, "{what} {query}: FT.SEARCH total");
        assert_eq!(count, "19", "{what} {query}: FT.AGGREGATE count");
        for keys in [&bare, &full, &agg] {
            assert_eq!(keys.len(), 19, "{what} {query}: {keys:?}");
            assert!(!keys.contains(&d0), "{what} {query}: d:0 in {keys:?}");
            assert!(
                keys.contains(&"d:1".to_string()),
                "{what} {query}: partly due d:1"
            );
        }
    }
    // d:1: its live `t` still matches, its due `n` does not.
    let (_, tagged, ..) = found_by(c, "@t:{a}");
    assert!(
        tagged.contains(&"d:1".to_string()) && !tagged.contains(&d0),
        "{what}: {tagged:?}"
    );
    let (_, numbered, ..) = found_by(c, "@n:[0 5]");
    assert_eq!(numbered.len(), 18, "{what}: {numbered:?}");
    assert!(
        !numbered.contains(&"d:1".to_string()) && !numbered.contains(&d0),
        "{what}"
    );
}

/// A hash whose fields are all due is no document, as HGETALL shows it as
/// empty: `*` neither finds nor counts it. One with a field still live is.
#[test]
fn ft_queries_leave_out_a_hash_whose_fields_are_all_due() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    twenty_docs_one_wholly_due(&mut m);
    assert_wholly_due_left_out(&mut m, "postings");
    assert_eq!(m.cmd(&["FT.DEBUG", "POSTINGS", "idx", "OFF"]).s(), "OK");
    assert_wholly_due_left_out(&mut m, "scan");
    assert_eq!(m.cmd(&["DBSIZE"]).i(), 20, "a query removed a key");
    assert_eq!(m.cmd(&["HGETALL", "d:0"]).arr().len(), 0);
    assert_wholly_due_left_out(&mut m, "after HGETALL");
}

#[test]
fn ft_queries_on_a_replica_leave_out_a_hash_whose_fields_are_all_due() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::ZERO);
    let (mut m, mut r) = (master.conn(), replica.conn());
    twenty_docs_one_wholly_due(&mut m);
    wait_caught_up(&mut m, &mut r);
    assert_wholly_due_left_out(&mut r, "replica");
    assert_eq!(r.cmd(&["DBSIZE"]).i(), 20, "the replica removed a key");
}

/// With the sweep running: just past the deadline and after the sweep.
#[test]
fn ft_search_does_not_match_a_due_field_on_a_master_with_expiry_running() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    ft_create(&mut m, DOCS);
    for i in 0..20 {
        let key = format!("d:{i}");
        m.cmd(&["HSET", &key, "n", "7", "o", "1"]);
        m.cmd(&["HPEXPIRE", &key, "50", "FIELDS", "1", "n"]);
    }
    std::thread::sleep(Duration::from_millis(55));
    assert_eq!(
        search_hits(&mut m, "idx", "@n:[0 10]"),
        0,
        "before the sweep"
    );
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(
        search_hits(&mut m, "idx", "@n:[0 10]"),
        0,
        "after the sweep"
    );
    assert_eq!(search_hits(&mut m, "idx", "@o:[0 5]"), 20);
}

/// A replica waiting for the master's HDEL hides the field from queries as
/// from HGET, and agrees with the master once the HDEL arrives.
#[test]
fn ft_queries_on_a_replica_leave_out_a_due_field_until_the_hdel() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::ZERO);
    let (mut m, mut r) = (master.conn(), replica.conn());
    assert_eq!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).s(), "OK");
    ft_create(&mut m, DOCS);
    m.cmd(&["HSET", "d:1", "n", "7", "o", "1"]);
    m.cmd(&["HPEXPIRE", "d:1", "50", "FIELDS", "1", "n"]);
    wait_caught_up(&mut m, &mut r);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(r.cmd(&["HGET", "d:1", "n"]), V::Nil);
    assert_eq!(
        search_hits(&mut r, "idx", "@n:[0 10]"),
        0,
        "hidden on the replica"
    );
    assert_eq!(search_hits(&mut r, "idx", "@o:[0 5]"), 1);
    let found = r.cmd(&["FT.SEARCH", "idx", "@o:[0 5]", "RETURN", "1", "n"]);
    assert!(!shows(&found, "n"), "RETURN on the replica: {found:?}");
    assert_eq!(
        r.cmd(&["HLEN", "d:1"]).i(),
        1,
        "the replica removed nothing"
    );
    assert_eq!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "1"]).s(), "OK");
    wait_until("the replica to apply the HDEL", 10, || {
        r.cmd(&["HLEN", "d:1"]).i() == 1 && m.cmd(&["HLEN", "d:1"]).i() == 1
    });
    wait_caught_up(&mut m, &mut r);
    for c in [&mut m, &mut r] {
        assert_eq!(search_hits(c, "idx", "@n:[0 10]"), 0);
        assert_eq!(search_hits(c, "idx", "@o:[0 5]"), 1);
    }
}

// ── Nearest neighbours and FT.HYBRID over fields past their deadline ─────────
//
// A vector index keeps a vector until the removal of its field reindexes the
// hash. A query leaves a due vector out, and the answers are those the same
// query gives once the field is gone.

/// A command with binary arguments (vectors).
fn cmd_bytes(c: &mut Conn, args: &[&[u8]]) -> V {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        buf.extend_from_slice(a);
        buf.extend_from_slice(b"\r\n");
    }
    c.writer.write_all(&buf).unwrap();
    c.read()
}

fn vec2(x: f32, y: f32) -> Vec<u8> {
    [x.to_le_bytes(), y.to_le_bytes()].concat()
}

/// The keys of a KNN `query` on `index` around the origin, nearest first.
fn knn(c: &mut Conn, index: &str, query: &str) -> Vec<String> {
    let origin = vec2(0.0, 0.0);
    let q: [&[u8]; 12] = [
        b"FT.SEARCH",
        index.as_bytes(),
        query.as_bytes(),
        b"PARAMS",
        b"2",
        b"q",
        &origin,
        b"NOCONTENT",
        b"LIMIT",
        b"0",
        b"100",
        b"DIALECT",
    ];
    let mut args = q.to_vec();
    args.push(b"2");
    cmd_bytes(c, &args).arr()[1..]
        .iter()
        .map(|k| k.s().to_string())
        .collect()
}

/// `count` documents `<prefix><i>` at `(i, 0)`, red, with a word and the
/// number `i`, in index `name` of `algo`. The vectors of the first `due`
/// are past their deadline, and so are `<prefix>1`'s tag and number when
/// `tag_too`. Stored still, or removed by the sweep when `active`.
#[allow(clippy::too_many_arguments)]
fn vectors(
    c: &mut Conn,
    name: &str,
    algo: &str,
    count: usize,
    due: usize,
    tag_too: bool,
    active: bool,
) {
    let paused = if active { "1" } else { "0" };
    assert_eq!(c.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", paused]).s(), "OK");
    ft_create(
        c,
        &format!(
            "{name} ON HASH PREFIX 1 {name}: SCHEMA vec VECTOR {algo} 6 TYPE FLOAT32 DIM 2 \
             DISTANCE_METRIC L2 t TAG n NUMERIC body TEXT"
        ),
    );
    for i in 0..count {
        let (key, n) = (format!("{name}:{i}"), i.to_string());
        let v = vec2(i as f32, 0.0);
        let hset: [&[u8]; 10] = [
            b"HSET",
            key.as_bytes(),
            b"vec",
            &v,
            b"t",
            b"red",
            b"n",
            n.as_bytes(),
            b"body",
            b"hello",
        ];
        cmd_bytes(c, &hset);
    }
    for i in 0..due {
        c.cmd(&[
            "HPEXPIRE",
            &format!("{name}:{i}"),
            "50",
            "FIELDS",
            "1",
            "vec",
        ]);
    }
    if tag_too {
        c.cmd(&[
            "HPEXPIRE",
            &format!("{name}:1"),
            "50",
            "FIELDS",
            "2",
            "t",
            "n",
        ]);
    }
    std::thread::sleep(Duration::from_millis(400));
}

fn keys(name: &str, range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|i| format!("{name}:{i}")).collect()
}

const KNN_QUERIES: [&str; 4] = [
    "*=>[KNN 2 @vec $q]",
    "(@t:{red})=>[KNN 2 @vec $q]",
    "(@n:[0 10])=>[KNN 2 @vec $q]",
    "@vec:[VECTOR_RANGE 1.5 $q]",
];

#[test]
fn ft_knn_leaves_out_a_due_vector_as_its_removal_would() {
    for algo in ["FLAT", "HNSW"] {
        let removed = Server::start(&[]);
        let mut r = removed.conn();
        vectors(&mut r, "v", algo, 4, 1, true, true);
        wait_until("the sweep to remove the fields", 10, || {
            r.cmd(&["HLEN", "v:0"]).i() == 3 && r.cmd(&["HLEN", "v:1"]).i() == 2
        });
        let want: Vec<_> = KNN_QUERIES.iter().map(|q| knn(&mut r, "v", q)).collect();
        assert_eq!(want[0], ["v:1", "v:2"], "{algo}: after removal");

        let paused = Server::start(&[]);
        let mut p = paused.conn();
        vectors(&mut p, "v", algo, 4, 1, true, false);
        let got: Vec<_> = KNN_QUERIES.iter().map(|q| knn(&mut p, "v", q)).collect();
        assert_eq!(got, want, "{algo}: due and still stored");
    }
}

/// The `n` of each row of an FT.AGGREGATE with a KNN `query` on `index` around
/// the origin, nearest first.
fn aggregate_knn(c: &mut Conn, index: &str, query: &str) -> Vec<String> {
    let origin = vec2(0.0, 0.0);
    let args: [&[u8]; 12] = [
        b"FT.AGGREGATE",
        index.as_bytes(),
        query.as_bytes(),
        b"PARAMS",
        b"2",
        b"q",
        &origin,
        b"LOAD",
        b"1",
        b"@n",
        b"DIALECT",
        b"2",
    ];
    let reply = cmd_bytes(c, &args);
    reply.arr()[1..]
        .iter()
        .map(|row| {
            let row = row.arr();
            let at = row
                .iter()
                .position(|v| v.s() == "n")
                .unwrap_or_else(|| panic!("a row with n: {reply:?}"));
            row[at + 1].s().to_string()
        })
        .collect()
}

/// FT.AGGREGATE reads each hash once, and the KNN leaves out a due vector as
/// its removal would: with the vector due and stored, as after the sweep.
#[test]
fn ft_aggregate_knn_leaves_out_a_due_vector_as_its_removal_would() {
    let queries = [
        "*=>[KNN 2 @vec $q AS d]",
        "(@t:{red})=>[KNN 2 @vec $q AS d]",
        "(@n:[0 10])=>[KNN 2 @vec $q AS d]",
    ];
    let removed = Server::start(&[]);
    let mut r = removed.conn();
    vectors(&mut r, "v", "FLAT", 4, 1, false, true);
    wait_until("the sweep to remove the fields", 10, || {
        r.cmd(&["HLEN", "v:0"]).i() == 3 && r.cmd(&["HLEN", "v:1"]).i() == 4
    });
    let want: Vec<_> = queries
        .iter()
        .map(|q| aggregate_knn(&mut r, "v", q))
        .collect();
    assert_eq!(want[0], ["1", "2"], "after removal");

    let paused = Server::start(&[]);
    let mut p = paused.conn();
    vectors(&mut p, "v", "FLAT", 4, 1, false, false);
    let got: Vec<_> = queries
        .iter()
        .map(|q| aggregate_knn(&mut p, "v", q))
        .collect();
    assert_eq!(got, want, "due and still stored");
}

#[test]
fn ft_knn_on_a_replica_leaves_out_a_due_vector() {
    let master = Server::start(&[]);
    let (replica, _proxy) = replica_behind(&master, Duration::ZERO);
    let (mut m, mut r) = (master.conn(), replica.conn());
    vectors(&mut m, "v", "HNSW", 4, 1, true, false);
    wait_caught_up(&mut m, &mut r);
    assert_eq!(knn(&mut r, "v", KNN_QUERIES[0]), ["v:1", "v:2"]);
    assert_eq!(knn(&mut r, "v", KNN_QUERIES[1]), ["v:2", "v:3"]);
}

/// The hundred nearest vectors due: the search asks for more until it has
/// `k` it may show, from a 3,000-node graph as from a FLAT index,
/// unfiltered, filtered by postings and filtered by a scan.
#[test]
fn ft_knn_refills_past_many_due_nearest_vectors() {
    for algo in ["FLAT", "HNSW"] {
        let server = Server::start(&[]);
        let mut c = server.conn();
        vectors(&mut c, "e", algo, 3000, 100, false, false);
        let want = keys("e", 100..110);
        assert_eq!(knn(&mut c, "e", "*=>[KNN 10 @vec $q]"), want, "{algo}");
        let filtered = "(@t:{red})=>[KNN 10 @vec $q]";
        assert_eq!(knn(&mut c, "e", filtered), want, "{algo}: postings");
        assert_eq!(c.cmd(&["FT.DEBUG", "POSTINGS", "e", "OFF"]).s(), "OK");
        assert_eq!(knn(&mut c, "e", filtered), want, "{algo}: scan");
    }
}

/// Every vector due: nothing to show, and the search ends. More asked for
/// than there are to show: each of them once.
#[test]
fn ft_knn_with_few_or_no_vectors_to_show() {
    for algo in ["FLAT", "HNSW"] {
        let server = Server::start(&[]);
        let mut c = server.conn();
        vectors(&mut c, "a", algo, 5, 5, false, false);
        vectors(&mut c, "s", algo, 5, 2, false, false);
        for query in ["*=>[KNN 10 @vec $q]", "(@t:{red})=>[KNN 10 @vec $q]"] {
            assert!(knn(&mut c, "a", query).is_empty(), "{algo} {query}");
            assert_eq!(knn(&mut c, "s", query), keys("s", 2..5), "{algo} {query}");
        }
    }
}

/// The keys an FT.HYBRID over `index` ranks by its vector side alone (a
/// SEARCH no document matches), `k` nearest the origin, in order.
fn hybrid_nearest(c: &mut Conn, index: &str, k: usize) -> Vec<String> {
    let (origin, k) = (vec2(0.0, 0.0), k.to_string());
    let args: [&[u8]; 18] = [
        b"FT.HYBRID",
        index.as_bytes(),
        b"SEARCH",
        b"nothingmatchesthis",
        b"VSIM",
        b"@vec",
        b"$q",
        b"KNN",
        b"2",
        b"K",
        k.as_bytes(),
        b"PARAMS",
        b"2",
        b"q",
        &origin,
        b"LOAD",
        b"1",
        b"@__key",
    ];
    cmd_bytes(c, &args).arr()[3]
        .arr()
        .iter()
        .map(|row| {
            let kv = row.arr();
            let at = kv.chunks(2).position(|kv| kv[0].s() == "__key").unwrap();
            kv[2 * at + 1].s().to_string()
        })
        .collect()
}

/// The thousand nearest vectors due, of 3,000: the index search stops
/// asking for more (on HNSW at a 16th of the index, on FLAT after its first
/// search) and every vector is measured. FT.SEARCH and FT.HYBRID's vector
/// side both get the ten nearest the query sees. (With a hundred due the
/// searches alone find them: `ft_knn_refills_past_many_due_nearest_vectors`.)
#[test]
fn ft_knn_past_most_due_nearest_vectors() {
    for algo in ["FLAT", "HNSW"] {
        let server = Server::start(&[]);
        let mut c = server.conn();
        vectors(&mut c, "e", algo, 3000, 1000, false, false);
        let want = keys("e", 1000..1010);
        assert_eq!(
            knn(&mut c, "e", "*=>[KNN 10 @vec $q]"),
            want,
            "{algo}: FT.SEARCH"
        );
        assert_eq!(hybrid_nearest(&mut c, "e", 10), want, "{algo}: FT.HYBRID");
        // Nothing due: the index, as before.
        vectors(&mut c, "f", algo, 3000, 0, false, false);
        assert_eq!(hybrid_nearest(&mut c, "f", 10), keys("f", 0..10), "{algo}");
    }
}

/// The ten nearest of index `index` around the origin, nearest first, each
/// key with its distance.
fn knn_scored(c: &mut Conn, index: &str) -> Vec<(String, String)> {
    let origin = vec2(0.0, 0.0);
    let args: [&[u8]; 12] = [
        b"FT.SEARCH",
        index.as_bytes(),
        b"*=>[KNN 10 @vec $q]",
        b"PARAMS",
        b"2",
        b"q",
        &origin,
        b"RETURN",
        b"1",
        b"__vec_score",
        b"DIALECT",
        b"2",
    ];
    let reply = cmd_bytes(c, &args);
    reply.arr()[1..]
        .chunks(2)
        .map(|row| {
            let score = row[1].arr().get(1).map_or("?", |s| s.s()).to_string();
            (row[0].s().to_string(), score)
        })
        .collect()
}

/// Queries that measure every vector of an HNSW graph while writers add,
/// overwrite and delete documents in it: the server keeps answering (a
/// measured pass that took the graph's locks in the other order than an
/// insert hung it). Several writers, each on its own connection, so that
/// inserts, overwrites and deletes run at once beside the queries; every
/// connection gives up after 10 s without a reply, so a hang fails the test
/// instead of holding it. Each query gets ten: `w:2900` to `w:2999` are
/// written over but never deleted, and a fresh key (the nearest the query
/// sees) deleted while the query measured it gives its place to the next
/// nearest; queries came back one or two short.
#[test]
fn ft_knn_measuring_every_vector_beside_writers() {
    let server = Server::start(&[]);
    let conn = || {
        let c = server.conn();
        c.reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        c
    };
    let mut c = conn();
    vectors(&mut c, "w", "HNSW", 3000, 2900, false, false);
    let stop = AtomicBool::new(false);
    // How many fresh keys the inserting writer has written.
    let inserted = std::sync::atomic::AtomicUsize::new(0);
    let hset = |w: &mut Conn, key: &str, x: f32| {
        let v = vec2(x, 1.0);
        let args: [&[u8]; 6] = [b"HSET", key.as_bytes(), b"vec", &v, b"t", b"red"];
        cmd_bytes(w, &args);
    };
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                let mut q = conn();
                while !stop.load(Ordering::Relaxed) {
                    let got = knn_scored(&mut q, "w");
                    assert_eq!(got.len(), 10, "{got:?}");
                }
            });
        }
        // Inserts fresh keys and writes over existing ones.
        scope.spawn(|| {
            let mut w = conn();
            let mut i = 0usize;
            while !stop.load(Ordering::Relaxed) {
                hset(&mut w, &format!("w:new{i}"), 5000.0 + i as f32);
                hset(&mut w, &format!("w:{}", 2900 + i % 100), 7000.0 + i as f32);
                i += 1;
                inserted.store(i, Ordering::Relaxed);
            }
        });
        // Deletes the fresh keys as they come.
        scope.spawn(|| {
            let mut w = conn();
            let mut j = 0usize;
            while !stop.load(Ordering::Relaxed) {
                if j + 1 < inserted.load(Ordering::Relaxed) {
                    w.cmd(&["DEL", &format!("w:new{j}")]);
                    j += 1;
                } else {
                    w.cmd(&["PING"]);
                }
            }
        });
        // Writes over the old keys from the other end, and adds and deletes
        // keys of its own.
        scope.spawn(|| {
            let mut w = conn();
            let mut i = 0usize;
            while !stop.load(Ordering::Relaxed) {
                hset(&mut w, &format!("w:{}", 2999 - i % 100), 9000.0 + i as f32);
                let own = format!("w:third{i}");
                hset(&mut w, &own, 11000.0 + i as f32);
                w.cmd(&["DEL", &own]);
                i += 1;
            }
        });
        std::thread::sleep(Duration::from_secs(5));
        stop.store(true, Ordering::Relaxed);
    });
    assert_eq!(c.cmd(&["PING"]).s(), "PONG");
}

/// Each result of an FT.HYBRID over index `v`, by key, with its fields.
fn hybrid(c: &mut Conn, search: &str) -> Vec<(String, Vec<(String, String)>)> {
    let origin = vec2(0.0, 0.0);
    let args: [&[u8]; 22] = [
        b"FT.HYBRID",
        b"v",
        b"SEARCH",
        search.as_bytes(),
        b"YIELD_SCORE_AS",
        b"text_score",
        b"VSIM",
        b"@vec",
        b"$q",
        b"KNN",
        b"2",
        b"K",
        b"3",
        b"PARAMS",
        b"2",
        b"q",
        &origin,
        b"LOAD",
        b"3",
        b"@__key",
        b"@t",
        b"@n",
    ];
    // `total_results N results [row ...] ...`, a row naming its key.
    let reply = cmd_bytes(c, &args);
    reply.arr()[3]
        .arr()
        .iter()
        .map(|row| {
            let fields: Vec<(String, String)> = row
                .arr()
                .chunks(2)
                .map(|kv| (kv[0].s().to_string(), kv[1].s().to_string()))
                .collect();
            let key = fields.iter().find(|(k, _)| k == "__key").unwrap().1.clone();
            (key, fields)
        })
        .collect()
}

fn field<'a>(row: &'a (String, Vec<(String, String)>), name: &str) -> Option<&'a str> {
    row.1
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn ft_hybrid_leaves_out_due_numeric_tag_and_vector_fields() {
    let removed = Server::start(&[]);
    let mut r = removed.conn();
    vectors(&mut r, "v", "HNSW", 4, 1, true, true);
    wait_until("the sweep to remove the fields", 10, || {
        r.cmd(&["HLEN", "v:0"]).i() == 3 && r.cmd(&["HLEN", "v:1"]).i() == 2
    });
    let paused = Server::start(&[]);
    let mut p = paused.conn();
    vectors(&mut p, "v", "HNSW", 4, 1, true, false);

    for search in ["hello", "@t:{red}", "@n:[0 10]"] {
        let (want, got) = (hybrid(&mut r, search), hybrid(&mut p, search));
        // The vector side does not rank v:0, whose vector is due: on the
        // word every document has, the nearest vector it ranks comes first.
        if search == "hello" {
            assert_eq!(got[0].0, "v:1", "{search}: {got:?}");
        }
        assert_eq!(got.len(), want.len(), "{search}");
        for row in &got {
            let other = want.iter().find(|w| w.0 == row.0).expect("same documents");
            // LOAD and the text side see what is left after the removal.
            assert_eq!(field(row, "n"), field(other, "n"), "{search} {}: n", row.0);
            assert_eq!(field(row, "t"), field(other, "t"), "{search} {}: t", row.0);
        }
        // v:1 has lost the fields these match on: the text side leaves it
        // out, and the row has no text score.
        let v1 = got.iter().find(|row| row.0 == "v:1").unwrap();
        if search != "hello" {
            assert_eq!(field(v1, "text_score"), None, "{search}: {v1:?}");
        }
    }
}

#[test]
fn hash_times_and_field_counts_use_redis_integer_form() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd(&["HSET", "h", "f", "v", "g", "w"]);

    let numfields = "ERR Parameter `numFields` should be greater than 0";
    let positive = "ERR Number of fields must be a positive integer";
    let rows: &[(&[&str], &str)] = &[
        (
            &["HEXPIRE", "h", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HPEXPIRE", "h", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HEXPIREAT", "h", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HPEXPIREAT", "h", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (&["HEXPIRE", "h", "100", "FIELDS", "{}", "f"], numfields),
        (&["HPEXPIRE", "h", "100000", "FIELDS", "{}", "f"], numfields),
        (
            &["HEXPIREAT", "h", "4000000000", "FIELDS", "{}", "f"],
            numfields,
        ),
        (
            &["HPEXPIREAT", "h", "4000000000000", "FIELDS", "{}", "f"],
            numfields,
        ),
        (&["HTTL", "h", "FIELDS", "{}", "f"], positive),
        (&["HPTTL", "h", "FIELDS", "{}", "f"], positive),
        (&["HEXPIRETIME", "h", "FIELDS", "{}", "f"], positive),
        (&["HPEXPIRETIME", "h", "FIELDS", "{}", "f"], positive),
        (&["HPERSIST", "h", "FIELDS", "{}", "f"], positive),
        (&["HGETDEL", "h", "FIELDS", "{}", "f"], positive),
        (
            &["HGETEX", "h", "EX", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HGETEX", "h", "PX", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HGETEX", "h", "EXAT", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HGETEX", "h", "PXAT", "{}", "FIELDS", "1", "f"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HGETEX", "h", "FIELDS", "{}", "f"],
            "ERR invalid number of fields",
        ),
        (
            &["HSETEX", "h", "EX", "{}", "FIELDS", "1", "f", "x"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HSETEX", "h", "PX", "{}", "FIELDS", "1", "f", "x"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HSETEX", "h", "EXAT", "{}", "FIELDS", "1", "f", "x"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HSETEX", "h", "PXAT", "{}", "FIELDS", "1", "f", "x"],
            "ERR value is not an integer or out of range",
        ),
        (
            &["HSETEX", "h", "FIELDS", "{}", "f", "x"],
            "ERR invalid number of fields",
        ),
    ];
    for (template, error) in rows {
        for form in ["+1", "01", "-0"] {
            let args: Vec<String> = template.iter().map(|a| a.replace("{}", form)).collect();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            assert_eq!(c.cmd(&args), V::Err((*error).into()), "{args:?}");
        }
    }
    // The fields are as they were: their values, and no time on either.
    assert_eq!(c.cmd(&["HGET", "h", "f"]).s(), "v");
    assert_eq!(c.cmd(&["HGET", "h", "g"]).s(), "w");
    assert_eq!(
        c.cmd(&["HTTL", "h", "FIELDS", "2", "f", "g"]),
        V::Arr(vec![V::Int(-1), V::Int(-1)])
    );
}
