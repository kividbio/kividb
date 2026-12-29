#![allow(clippy::disallowed_methods)]
// tests/resync.rs
//
// Partial resynchronisation, and how a full one is loaded. Real `kividb`
// processes: the points of interest are a replica losing its connection and a
// replica being restarted, and neither can be done to a server running inside
// the test process.
//
// Problems found by orchestration tooling restarting and moving replicas.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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

    fn stat(&mut self, field: &str) -> i64 {
        self.info("stats", field).parse().unwrap()
    }
}

// ── Server fixture ────────────────────────────────────────────────────────────

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
    args: Vec<String>,
    /// Environment of its own, for the test hooks.
    env: Vec<(String, String)>,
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

/// The process id of the server `c` is connected to, if it says (`INFO`
/// may be refused, as before `AUTH`).
fn answering_pid(c: &mut Conn) -> Option<u32> {
    match c.cmd(&["INFO", "server"]) {
        V::Str(info) => info
            .lines()
            .find_map(|l| l.strip_prefix("process_id:"))
            .and_then(|pid| pid.trim().parse().ok()),
        _ => None,
    }
}

/// Start a server with `spawn` on `port`, or on another free port if that
/// one is taken, and connect to it, and to no other process (a server that
/// does not say who it is, as before `AUTH`, is taken for the one started).
/// Returns the port it ended up on. A port is free
/// between a server's exit and its restart, and another test's server can be
/// started on it then (under `cargo nextest` many start at once): the
/// restarted one cannot listen, and a client that only connected read the
/// other's empty dataset as what the restart had loaded.
fn start_verified(mut spawn: impl FnMut(u16) -> Child, port: u16) -> (Child, Conn, u16) {
    let mut port = port;
    for _ in 0..10 {
        let mut child = spawn(port);
        let deadline = Instant::now() + Duration::from_secs(60);
        let answered = loop {
            if child.try_wait().unwrap().is_some() {
                // It could not take the port.
                break None;
            }
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                let mut c = Conn::connect(port);
                break Some((answering_pid(&mut c), c));
            }
            assert!(Instant::now() < deadline, "no server came up on {port}");
            std::thread::sleep(Duration::from_millis(50));
        };
        match answered {
            Some((pid, c)) if pid.is_none_or(|pid| pid == child.id()) => return (child, c, port),
            Some((pid, _)) => {
                eprintln!("port {port} is answered by {pid:?}, not by the server started on it")
            }
            None => eprintln!("the server could not take port {port}"),
        }
        let _ = child.kill();
        let _ = child.wait();
        port = free_port();
    }
    panic!("no port could be had for the server");
}

fn kividb(dir: &Path, port: u16, extra: &[String]) -> Child {
    kividb_with(dir, port, extra, &[])
}

fn kividb_with(dir: &Path, port: u16, extra: &[String], env: &[(String, String)]) -> Child {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("server.log"))
        .unwrap();
    Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir)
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
        // The tokio loop unless a test asks for another.
        .args(
            (!extra.iter().any(|arg| arg == "--io-model"))
                .then_some(["--io-model", "tokio"])
                .into_iter()
                .flatten(),
        )
        .args(extra)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        Self::start_with_env(extra, &[])
    }

    fn start_with_env(extra: &[&str], env: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        // Verified to be the process started: the port was free a moment ago,
        // and another test's server may have taken it since.
        let (child, mut c, port) =
            start_verified(|port| kividb_with(&dir, port, &args, &env), free_port());
        assert_eq!(c.cmd(&["PING"]).s(), "PONG");
        Server {
            port,
            dir,
            child,
            args,
            env,
        }
    }

    /// [`Self::start_with_env`] with a config file (empty) for `CONFIG
    /// REWRITE` to write.
    fn start_with_conf(extra: &[&str], env: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        std::fs::write(dir.join("kividb.conf"), "").unwrap();
        let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let (child, mut c, port) =
            start_verified(|port| kividb_with(&dir, port, &args, &env), free_port());
        assert_eq!(c.cmd(&["PING"]).s(), "PONG");
        Server {
            port,
            dir,
            child,
            args,
            env,
        }
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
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
            assert!(Instant::now() < deadline, "server did not shut down");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// `SIGKILL`, and the port given up. A killed io_uring server's
    /// listening socket outlives the process by a moment (the kernel
    /// releases the ring's files after it has gone), and takes a connection
    /// in that moment, which it then resets: a restart's first `connect`
    /// reached it, not the restarted server, and read a reset.
    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !port_is_free(self.port) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Start the server again on its data directory. The data directory is
    /// what matters, not the port: if another test's server has taken the
    /// port while this one was down (it is free between the exit and the
    /// restart, and under `cargo nextest` many servers start at once), the
    /// server is started on another free port, and `self.port` is that one.
    /// Returns whether the port changed: whatever was pointed at the old one
    /// (replicas, a relay) has to be pointed at the new one, as
    /// `restart_master` does.
    fn restart(&mut self) -> bool {
        let before = self.port;
        let (dir, args, env) = (self.dir.clone(), self.args.clone(), self.env.clone());
        let (child, _, port) = start_verified(|port| kividb_with(&dir, port, &args, &env), before);
        self.child = child;
        self.port = port;
        port != before
    }

    /// `restart` of a master, and its replicas follow it if it had to move.
    fn restart_master(&mut self, replicas: &mut [&mut Server]) {
        if self.restart() {
            for replica in replicas {
                replica.follow(self.port);
            }
        }
    }

    /// Replicate from a master now on `port`: the arguments of its next
    /// start, and the running server, if there is one.
    fn follow(&mut self, port: u16) {
        if let Some(at) = self.args.iter().position(|a| a == "--replicaof") {
            self.args[at + 2] = port.to_string();
        }
        if self.child.try_wait().unwrap().is_none() {
            assert!(
                self.conn()
                    .cmd(&["REPLICAOF", "127.0.0.1", &port.to_string()])
                    .ok()
            );
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ── A link that can be cut ────────────────────────────────────────────────────

/// A TCP relay in front of a master. A replica pointed at the relay has a
/// replication link the test can cut — and keep cut — without touching
/// either server.
struct Relay {
    port: u16,
    open: Arc<AtomicBool>,
    live: Arc<Mutex<Vec<TcpStream>>>,
    /// How many bytes a connection may carry from the master before it is
    /// cut. `u64::MAX`: as many as it likes.
    budget: Arc<std::sync::atomic::AtomicU64>,
    /// While set, nothing is carried from the master, and the connections
    /// stay open: the replica is connected, and receives nothing.
    paused: Arc<AtomicBool>,
    /// A connection that has carried this many bytes from the master
    /// pauses the relay. `u64::MAX`: none does.
    pause_at: Arc<std::sync::atomic::AtomicU64>,
    /// The port of the master it carries to: it moves when the master has to
    /// be restarted on another one.
    target: Arc<std::sync::atomic::AtomicU16>,
}

impl Relay {
    fn to(target: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let open = Arc::new(AtomicBool::new(true));
        let live: Arc<Mutex<Vec<TcpStream>>> = Arc::new(Mutex::new(Vec::new()));
        let budget = Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX));
        let paused = Arc::new(AtomicBool::new(false));
        let pause_at = Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX));
        let target = Arc::new(std::sync::atomic::AtomicU16::new(target));
        let target_bg = Arc::clone(&target);
        let (open_bg, live_bg, budget_bg, paused_bg, pause_at_bg) = (
            Arc::clone(&open),
            Arc::clone(&live),
            Arc::clone(&budget),
            Arc::clone(&paused),
            Arc::clone(&pause_at),
        );
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                if !open_bg.load(Ordering::SeqCst) {
                    let _ = client.shutdown(Shutdown::Both);
                    continue;
                }
                let Ok(upstream) =
                    TcpStream::connect(("127.0.0.1", target_bg.load(Ordering::SeqCst)))
                else {
                    continue;
                };
                let mut live = live_bg.lock().unwrap();
                // To the master: everything.
                {
                    let (mut from, mut to) =
                        (client.try_clone().unwrap(), upstream.try_clone().unwrap());
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut from, &mut to);
                        let _ = to.shutdown(Shutdown::Both);
                        let _ = from.shutdown(Shutdown::Both);
                    });
                }
                // From the master: until this connection's budget is spent.
                {
                    let (mut from, mut to) =
                        (upstream.try_clone().unwrap(), client.try_clone().unwrap());
                    let budget = budget_bg.load(Ordering::SeqCst);
                    let paused = Arc::clone(&paused_bg);
                    let pause_at = Arc::clone(&pause_at_bg);
                    std::thread::spawn(move || {
                        let mut carried = 0u64;
                        let mut buf = [0u8; 16 * 1024];
                        loop {
                            while paused.load(Ordering::SeqCst) {
                                std::thread::sleep(Duration::from_millis(10));
                            }
                            let n = match from.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => n,
                            };
                            let allowed = (budget - carried).min(n as u64) as usize;
                            if to.write_all(&buf[..allowed]).is_err() {
                                break;
                            }
                            carried += allowed as u64;
                            if carried >= budget {
                                break;
                            }
                            if carried >= pause_at.load(Ordering::SeqCst) {
                                paused.store(true, Ordering::SeqCst);
                            }
                        }
                        let _ = to.shutdown(Shutdown::Both);
                        let _ = from.shutdown(Shutdown::Both);
                    });
                }
                live.push(client);
                live.push(upstream);
            }
        });
        Relay {
            port,
            open,
            live,
            budget,
            paused,
            pause_at,
            target,
        }
    }

    /// Carry the connections made from now on to a master on `port`.
    fn retarget(&self, port: u16) {
        self.target.store(port, Ordering::SeqCst);
    }

    /// Pause, as [`Self::pause`] does, once a connection has carried this
    /// many bytes from the master: in the middle of a full sync's payload,
    /// for one larger than that.
    fn pause_after(&self, bytes: u64) {
        self.pause_at.store(bytes, Ordering::SeqCst);
    }

    /// Carry nothing more from the master until [`Self::resume`], with the
    /// connections left open.
    fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    fn resume(&self) {
        self.pause_at.store(u64::MAX, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }

    /// From now on, cut each new connection once it has carried this many
    /// bytes from the master.
    fn cut_after(&self, bytes: u64) {
        self.budget.store(bytes, Ordering::SeqCst);
    }

    /// Drop every connection through the relay, and refuse new ones.
    fn cut(&self) {
        self.open.store(false, Ordering::SeqCst);
        for stream in self.live.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn restore(&self) {
        self.open.store(true, Ordering::SeqCst);
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_link_up(replica: &mut Conn) {
    wait_until("the replica's link to come up", || {
        replica.info("replication", "master_link_status") == "up"
    });
}

fn wait_link_down(replica: &mut Conn) {
    wait_until("the replica's link to go down", || {
        replica.info("replication", "master_link_status") == "down"
    });
}

/// Writes whose result differs if any of them is applied twice or not at all.
fn write_batch(master: &mut Conn, round: usize, count: usize) {
    for i in 0..count {
        assert!(master.cmd(&["INCR", "counter"]).i() > 0);
        assert!(master.cmd(&["RPUSH", "list", &format!("{round}-{i}")]).i() > 0);
        assert!(
            master
                .cmd(&["SET", &format!("key:{round}:{i}"), "value"])
                .ok()
        );
    }
}

/// The same data on both sides — compared through commands whose answers
/// depend on every write having been applied exactly once.
fn assert_same_dataset(master: &mut Conn, replica: &mut Conn) {
    // At least as far as the master was: its heartbeats go on adding to its
    // offset, and the replica can step past this one between two looks.
    let offset: u64 = master
        .info("replication", "master_repl_offset")
        .parse()
        .unwrap();
    wait_until("the replica to catch up", || {
        replica
            .info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|applied| applied >= offset)
    });
    // Of the same stream: an offset counts in the stream a replica
    // follows, and one still on an old stream could be far enough along it
    // to satisfy the wait above while holding another stream's data.
    assert_eq!(
        master.info("replication", "master_replid"),
        replica.info("replication", "master_replid"),
    );
    for probe in [
        &["GET", "counter"][..],
        &["LLEN", "list"],
        &["LRANGE", "list", "0", "-1"],
        &["DBSIZE"],
    ] {
        assert_eq!(master.cmd(probe), replica.cmd(probe), "{probe:?}");
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// Writes on a connection of their own until `stop`: `INCR counter`,
/// `RPUSH list`, `SET key:<tag>:<n>`, 64 of each a write, until told to stop
/// or the server goes (a `SHUTDOWN` under them). Returns how many rounds of
/// the three were answered.
fn writer(port: u16, tag: String, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<usize> {
    paced_writer(port, tag, stop, Duration::ZERO)
}

/// [`writer`], with `pause` after each 64 writes answered.
fn paced_writer(
    port: u16,
    tag: String,
    stop: Arc<AtomicBool>,
    pause: Duration,
) -> std::thread::JoinHandle<usize> {
    std::thread::spawn(move || {
        let mut c = Conn::connect(port);
        let mut done = 0;
        while !stop.load(Ordering::Relaxed) {
            if !pause.is_zero() && done > 0 {
                std::thread::sleep(pause);
            }
            let mut buf = Vec::new();
            for i in done..done + 64 {
                let item = format!("{tag}-{i}");
                let key = format!("key:{tag}:{i}");
                for args in [
                    &["INCR", "counter"][..],
                    &["RPUSH", "list", &item],
                    &["SET", &key, "value"],
                ] {
                    buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
                    for a in args {
                        buf.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
                    }
                }
            }
            if c.writer.write_all(&buf).is_err() {
                break;
            }
            let mut answered = 0;
            for _ in 0..64 * 3 {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c.read())) {
                    Ok(V::Err(_)) | Err(_) => break,
                    Ok(_) => answered += 1,
                }
            }
            if answered < 64 * 3 {
                break;
            }
            done += 64;
        }
        done
    })
}

/// [`assert_same_dataset`], and every key's value digest
/// (`DEBUG DIGEST-VALUE`) equal on both sides.
fn assert_same_values(master: &mut Conn, replica: &mut Conn) {
    assert_same_dataset(master, replica);
    let keys: Vec<String> = master
        .cmd(&["KEYS", "*"])
        .arr()
        .iter()
        .map(|k| k.s().to_string())
        .collect();
    for chunk in keys.chunks(500) {
        let mut args = vec!["DEBUG", "DIGEST-VALUE"];
        args.extend(chunk.iter().map(String::as_str));
        assert_eq!(master.cmd(&args), replica.cmd(&args));
    }
}

/// How many times a test of attaches or restarts goes round: a few here,
/// more when `KIVIDB_TEST_ROUNDS` says so (the #894 runs used 50 and 10).
fn rounds(default: usize) -> usize {
    std::env::var("KIVIDB_TEST_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// A master that keeps its backlog with no replica attached (it started
/// with data) hands the backlog its writes about once a millisecond, not
/// one by one (#894). Replicas attached to it at random moments of a write
/// load are each sent the dataset and then every write after it: none is
/// lost or applied twice between the cut and the stream.
///
/// The load is paced (a millisecond after each 64 writes): unpaced, each
/// round wrote while the replica synced, and the longer the sync the more
/// it wrote, so the dataset grew by a quarter a round, to 37M keys at round
/// 25 of an optimized build, whose sync then took longer than the 30 s wait
/// for the link.
#[test]
fn replicas_attached_under_writes_to_a_master_keeping_its_backlog_miss_nothing() {
    let mut master = Server::start(&[]);
    write_batch(&mut master.conn(), 0, 50);
    master.shutdown();
    master.restart();
    let mut m = master.conn();
    assert_eq!(m.info("replication", "repl_backlog_active"), "1");
    assert_eq!(m.info("replication", "connected_slaves"), "0");
    for round in 0..rounds(3) {
        let stop = Arc::new(AtomicBool::new(false));
        let load = paced_writer(
            master.port,
            format!("a{round}"),
            Arc::clone(&stop),
            Duration::from_millis(1),
        );
        std::thread::sleep(Duration::from_millis(rand::random::<u64>() % 200));
        let replica = Server::start(&["--replicaof", "127.0.0.1", &master.port.to_string()]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        std::thread::sleep(Duration::from_millis(rand::random::<u64>() % 200));
        stop.store(true, Ordering::Relaxed);
        assert!(
            load.join().unwrap() > 0,
            "round {round}: no write was answered"
        );
        assert_same_values(&mut m, &mut r);
        drop((r, replica));
        wait_until("the master to see its replica go", || {
            m.info("replication", "connected_slaves") == "0"
        });
    }
}

/// A master shut down while it is being written to, and started again,
/// continues its replica from where the replica is, by a partial resync, with
/// the backlog it keeps from then on: the same data on both sides, and never
/// the dataset sent again.
#[test]
fn a_master_shut_down_under_writes_continues_its_replica_every_time() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--aof"]);
    let mut r = replica.conn();
    write_batch(&mut master.conn(), 0, 20);
    wait_link_up(&mut r);
    for round in 0..rounds(2) {
        let stop = Arc::new(AtomicBool::new(false));
        let load = writer(master.port, format!("b{round}"), Arc::clone(&stop));
        std::thread::sleep(Duration::from_millis(100 + rand::random::<u64>() % 200));
        master.shutdown();
        stop.store(true, Ordering::Relaxed);
        load.join().unwrap();
        master.restart_master(&mut [&mut replica]);
        let mut m = master.conn();
        assert_eq!(m.info("replication", "repl_backlog_active"), "1");
        let stop = Arc::new(AtomicBool::new(false));
        let load = writer(master.port, format!("c{round}"), Arc::clone(&stop));
        std::thread::sleep(Duration::from_millis(rand::random::<u64>() % 200));
        stop.store(true, Ordering::Relaxed);
        load.join().unwrap();
        wait_link_up(&mut r);
        assert_same_values(&mut m, &mut r);
        assert_eq!(
            m.stat("sync_full"),
            0,
            "round {round}: the replica was sent the dataset again:\n{}\n{}",
            master.log(),
            replica.log()
        );
        assert_eq!(m.stat("sync_partial_ok"), 1, "round {round}");
    }
}

/// A replica that loses its connection and gets it back is sent what it
/// missed, not the dataset. It used to be sent the dataset every time.
#[test]
fn a_dropped_link_is_resumed_with_a_partial_resync() {
    let master = Server::start(&[]);
    let relay = Relay::to(master.port);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    let (mut m, mut r) = (master.conn(), replica.conn());

    write_batch(&mut m, 0, 50);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 1);
    assert_eq!(m.info("replication", "repl_backlog_active"), "1");
    assert!(
        m.info("replication", "slave0").contains("state=online"),
        "{}",
        m.info("replication", "slave0")
    );

    // Three outages, with writes during each.
    for round in 1..=3 {
        relay.cut();
        wait_link_down(&mut r);
        write_batch(&mut m, round, 40);
        // Across databases too: the stream's current database is part of
        // where the replica is.
        assert!(m.cmd(&["SELECT", "3"]).ok());
        assert!(m.cmd(&["SET", &format!("in-db-3:{round}"), "v"]).ok());
        assert!(m.cmd(&["SELECT", "0"]).ok());
        relay.restore();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_partial_ok"), round as i64);
    }
    assert_eq!(m.stat("sync_full"), 1, "no dataset was transferred again");
    assert_eq!(m.stat("sync_partial_err"), 0);
    assert!(r.cmd(&["SELECT", "3"]).ok());
    assert_eq!(r.cmd(&["DBSIZE"]).i(), 3);
    assert!(
        replica.log().contains("Partial resync"),
        "{}",
        replica.log()
    );
}

/// More was written during the outage than the backlog holds: a full resync,
/// and still the right data.
#[test]
fn an_outage_longer_than_the_backlog_ends_in_a_full_resync() {
    // 16 KiB is the smallest backlog there is.
    let master = Server::start(&["--repl-backlog-size", "16384"]);
    let relay = Relay::to(master.port);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    let (mut m, mut r) = (master.conn(), replica.conn());

    write_batch(&mut m, 0, 20);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);

    relay.cut();
    wait_link_down(&mut r);
    write_batch(&mut m, 1, 400); // ~40 KiB of stream
    relay.restore();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 2);
    assert_eq!(m.stat("sync_partial_ok"), 0);
    assert_eq!(m.stat("sync_partial_err"), 1);
}

/// A replica shut down cleanly and started again asks to continue from the
/// dataset it saved — with or without an append-only file.
#[test]
fn a_cleanly_restarted_replica_continues_instead_of_resyncing() {
    for aof in [false, true] {
        let master = Server::start(&[]);
        let port = master.port.to_string();
        let mut args = vec!["--replicaof", "127.0.0.1", &port];
        if aof {
            args.push("--aof");
        }
        let mut replica = Server::start(&args);
        let mut m = master.conn();
        let mut r = replica.conn();

        write_batch(&mut m, 0, 60);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        drop(r);

        replica.shutdown();
        assert!(replica.dir.join("dump.kdb.repl").exists(), "aof={aof}");
        write_batch(&mut m, 1, 60);
        replica.restart();

        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1, "aof={aof}: {}", replica.log());
        assert_eq!(m.stat("sync_partial_ok"), 1, "aof={aof}");

        // And once more, to show the restarted replica saved a usable point
        // of its own.
        drop(r);
        replica.shutdown();
        write_batch(&mut m, 2, 10);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1, "aof={aof}");
        assert_eq!(m.stat("sync_partial_ok"), 2, "aof={aof}");
    }
}

/// A master and its replica both stopped cleanly and started again, as in a
/// planned restart of a whole cluster: the master carries on the stream it
/// left, and the replica is continued from where it was, not sent the data
/// it already has. A master stopped with kill -9 starts a new stream.
#[test]
fn a_cleanly_restarted_master_continues_its_replicas() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--aof"]);
    let mut m = master.conn();
    let mut r = replica.conn();
    write_batch(&mut m, 0, 60);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    let replid = m.info("replication", "master_replid");
    drop((m, r));

    replica.shutdown();
    master.shutdown();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    // Under a new id, with the old one as its second up to where the dump
    // stood: the replica, stopped there, is continued under it.
    assert_ne!(m.info("replication", "master_replid"), replid);
    assert_eq!(
        m.info("replication", "master_replid2"),
        replid,
        "{}",
        master.log()
    );
    write_batch(&mut m, 1, 20);
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 0, "{}", replica.log());
    assert_eq!(m.stat("sync_partial_ok"), 1);

    // Killed, it cannot vouch for where its old stream stood, and starts a
    // new one; the replica, holding the same data, is continued on that
    // (see `a_killed_master_continues_a_replica_that_holds_the_same_data`).
    drop((m, r));
    std::thread::sleep(Duration::from_millis(1500));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    assert_ne!(m.info("replication", "master_replid"), replid);
    let mut r = replica.conn();
    write_batch(&mut m, 2, 5);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 0);
}

/// `SET <prefix>:<nnnn> <value>` for each of `count`: with the same prefix
/// and value lengths, every one the same number of bytes of the stream.
fn set_uniform(c: &mut Conn, prefix: &str, value: &str, count: usize) {
    for i in 0..count {
        assert!(c.cmd(&["SET", &format!("{prefix}:{i:04}"), value]).ok());
    }
}

/// Wait for the replica to have applied the master's stream as far as the
/// master's offset now, whichever stream it is on.
fn wait_offset_reached(master: &mut Conn, replica: &mut Conn) {
    let offset = master_offset(master);
    wait_until("the replica to reach the master's offset", || {
        replica
            .info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|applied| applied >= offset)
    });
}

/// Every key either side holds whose value digest (`DEBUG DIGEST-VALUE`)
/// differs between them, a key missing on one side included.
fn differing_keys(master: &mut Conn, replica: &mut Conn) -> Vec<String> {
    let mut keys = std::collections::BTreeSet::new();
    for c in [&mut *master, &mut *replica] {
        for k in c.cmd(&["KEYS", "*"]).arr() {
            keys.insert(k.s().to_string());
        }
    }
    keys.into_iter()
        .filter(|k| {
            master.cmd(&["DEBUG", "DIGEST-VALUE", k]) != replica.cmd(&["DEBUG", "DIGEST-VALUE", k])
        })
        .collect()
}

/// After the replica reconnected: how it was synced, and what differs.
fn report_resync(what: &str, m: &mut Conn, r: &mut Conn) -> Vec<String> {
    wait_offset_reached(m, r);
    let differing = differing_keys(m, r);
    eprintln!(
        "{what}: master master_replid={} master_replid2={} master_repl_offset={} \
         sync_full={} sync_partial_ok={} sync_partial_err={}; replica master_replid={} \
         slave_repl_offset={} dbsize={}/{} differing_keys={}",
        m.info("replication", "master_replid"),
        m.info("replication", "master_replid2"),
        master_offset(m),
        m.stat("sync_full"),
        m.stat("sync_partial_ok"),
        m.stat("sync_partial_err"),
        r.info("replication", "master_replid"),
        r.info("replication", "slave_repl_offset"),
        m.cmd(&["DBSIZE"]).i(),
        r.cmd(&["DBSIZE"]).i(),
        differing.len(),
    );
    differing
}

/// A master stopped cleanly with its AOF, started again without it, and
/// then killed: the dump on disk is still the one the point beside it was
/// saved for, but the stream went on past it, and the replica with it. The
/// next start does not take the replica, further along that stream than
/// the dump, for one that holds what the master holds.
#[test]
fn a_master_killed_after_resuming_without_its_aof_does_not_continue_a_replica_past_its_dump() {
    let quiet = ["--repl-ping-replica-period", "3600"];
    let mut master = Server::start(&["--aof", quiet[0], quiet[1]]);
    let relay = Relay::to(master.port);
    let rport = relay.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &rport, quiet[0], quiet[1]]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    set_uniform(&mut m, "base", "v0", 50);
    wait_link_up(&mut r);
    wait_offset_reached(&mut m, &mut r);
    assert!(differing_keys(&mut m, &mut r).is_empty());
    drop(m);

    // Stopped cleanly with the AOF on: the dump, and the point beside it.
    master.shutdown();
    assert!(master.dir.join("dump.kdb.repl").exists());
    // Started without the AOF; the replica is continued, and follows it.
    master.args.retain(|a| a != "--aof");
    master.restart();
    relay.retarget(master.port);
    let mut m = master.conn();
    wait_link_up(&mut r);
    set_uniform(&mut m, "same", "aa", 40);
    assert!(report_resync("after the restart without the AOF", &mut m, &mut r).is_empty());
    let replica_at = r.info("replication", "slave_repl_offset");

    // The replica cut off, and the master killed: nothing saved.
    relay.cut();
    wait_link_down(&mut r);
    drop(m);
    master.kill();
    master.restart();
    relay.retarget(master.port);
    let mut m = master.conn();
    eprintln!(
        "after kill -9: master master_replid={} master_repl_offset={} (replica at {replica_at})",
        m.info("replication", "master_replid"),
        master_offset(&mut m)
    );
    // Other writes, as many bytes, and then some: the master's stream is
    // past where the replica stands when it comes back.
    set_uniform(&mut m, "same", "bb", 40);
    set_uniform(&mut m, "more", "cc", 5);
    relay.restore();
    wait_link_up(&mut r);
    let differing = report_resync("after kill -9 and restart", &mut m, &mut r);
    assert!(
        differing.is_empty(),
        "the replica holds other data than its master: {differing:?}\n{}\n{}",
        master.log(),
        replica.log()
    );
}

/// A copy of a master's dump and the point saved beside it (a `SAVE` with
/// the AOF on), restored after the master went on writing under the same
/// stream: the restored master does not take a replica that followed the
/// stream past the copy for one that holds what it holds, once its own
/// writes have taken it as far.
#[test]
fn a_master_restored_from_a_copy_of_its_dump_does_not_continue_a_replica_past_the_copy() {
    let quiet = ["--repl-ping-replica-period", "3600"];
    let mut master = Server::start(&["--aof", quiet[0], quiet[1]]);
    let relay = Relay::to(master.port);
    let rport = relay.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &rport, quiet[0], quiet[1]]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    set_uniform(&mut m, "base", "v0", 50);
    wait_link_up(&mut r);
    wait_offset_reached(&mut m, &mut r);

    // A backup: the dump and its point, copied.
    assert!(m.cmd(&["SAVE"]).ok());
    let saved_id = m.info("replication", "master_replid");
    let backup = tempfile::tempdir().unwrap();
    for name in ["dump.kdb", "dump.kdb.repl"] {
        std::fs::copy(master.dir.join(name), backup.path().join(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    eprintln!("backup at offset {} of {saved_id}", master_offset(&mut m));
    // The stream goes on, and the replica with it. The first write is 23
    // bytes longer than the others, the length of the `SELECT` the restored
    // master's stream starts with: the replica's position is then where a
    // command begins in that stream too, which a master checks before it
    // continues a replica.
    assert!(m.cmd(&["SET", "same:0000", &"a".repeat(24)]).ok());
    for i in 1..40 {
        assert!(m.cmd(&["SET", &format!("same:{i:04}"), "aa"]).ok());
    }
    wait_offset_reached(&mut m, &mut r);
    let replica_at = r.info("replication", "slave_repl_offset");

    // The master's directory replaced by the backup, in an empty directory.
    relay.cut();
    wait_link_down(&mut r);
    drop(m);
    master.kill();
    let restored = tempfile::tempdir().unwrap().keep();
    for name in ["dump.kdb", "dump.kdb.repl"] {
        std::fs::copy(backup.path().join(name), restored.join(name)).unwrap();
    }
    let old_dir = std::mem::replace(&mut master.dir, restored);
    let _ = std::fs::remove_dir_all(old_dir);
    master.restart();
    relay.retarget(master.port);
    let mut m = master.conn();
    eprintln!(
        "restored: master master_replid={} master_repl_offset={} (replica at {replica_at})",
        m.info("replication", "master_replid"),
        master_offset(&mut m)
    );
    set_uniform(&mut m, "same", "bb", 40);
    set_uniform(&mut m, "more", "cc", 5);
    relay.restore();
    wait_link_up(&mut r);
    let differing = report_resync("after the restore", &mut m, &mut r);
    assert!(
        differing.is_empty(),
        "the replica holds other data than its master: {differing:?}\n{}\n{}",
        master.log(),
        replica.log()
    );
}

/// `CLIENT PAUSE WRITE` lets `SELECT` run, and keeps it out of the
/// replication stream and the AOF (#411): neither the offset nor the AOF
/// moves. Nothing is lost by it, on a server that has used only database 0
/// before either: the writes made after the pause land in the database their
/// client selected, on the replica and after a restart from the AOF.
#[test]
fn a_select_while_writes_are_paused_moves_nothing_and_loses_nothing() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    // No PING of the replica to move the offset meanwhile.
    assert!(
        m.cmd(&["CONFIG", "SET", "repl-ping-replica-period", "3600"])
            .ok()
    );
    let mut a = master.conn();
    let mut b = master.conn();

    assert!(m.cmd(&["CLIENT", "PAUSE", "10000", "WRITE"]).ok());
    let offset = m.info("replication", "master_repl_offset");
    let aof = m.info("persistence", "aof_current_size");
    assert!(a.cmd(&["SELECT", "3"]).ok());
    assert!(b.cmd(&["SELECT", "0"]).ok());
    assert_eq!(m.info("replication", "master_repl_offset"), offset);
    assert_eq!(m.info("persistence", "aof_current_size"), aof);
    assert!(m.cmd(&["CLIENT", "UNPAUSE"]).ok());

    for i in 0..20 {
        assert!(a.cmd(&["SET", &format!("k{i}"), "a"]).ok());
        assert!(b.cmd(&["SET", &format!("j{i}"), "b"]).ok());
    }
    let named = |prefix: &str| -> Vec<String> {
        let mut keys: Vec<String> = (0..20).map(|i| format!("{prefix}{i}")).collect();
        keys.sort();
        keys
    };
    let keys_in = |c: &mut Conn, db: &str| -> Vec<String> {
        assert!(c.cmd(&["SELECT", db]).ok());
        let mut keys: Vec<String> = c
            .cmd(&["KEYS", "*"])
            .arr()
            .iter()
            .map(|key| key.s().to_string())
            .collect();
        keys.sort();
        keys
    };
    let offset: u64 = m.info("replication", "master_repl_offset").parse().unwrap();
    wait_until("the replica to catch up", || {
        r.info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|applied| applied >= offset)
    });
    assert_eq!(keys_in(&mut r, "3"), named("k"), "{}", replica.log());
    assert_eq!(keys_in(&mut r, "0"), named("j"));

    // From the AOF alone: every write on disk, then no final save.
    assert_eq!(b.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, a, b));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    assert_eq!(keys_in(&mut m, "3"), named("k"), "{}", master.log());
    assert_eq!(keys_in(&mut m, "0"), named("j"));
}

/// Writes up to the moment of the shutdown, keys and hash fields expiring
/// through it, and a replica `PING` every second: a master stopped cleanly
/// still continues its replica (#306). Its final save records the offset at
/// its cut, and the replica used to end a few bytes away from it: behind,
/// by writes and expiries not yet delivered when the process exited, or
/// ahead, by a `PING` or a `DEL` written after the cut. Either way the
/// restarted master sent it the whole dataset again.
#[test]
fn a_master_stopped_under_writes_with_keys_expiring_continues_its_replica() {
    let mut master = Server::start(&["--aof", "--repl-ping-replica-period", "1"]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--aof"]);
    let mut r = replica.conn();
    for round in 0..3 {
        let mut m = master.conn();
        write_batch(&mut m, round, 30);
        wait_link_up(&mut r);
        // Keys and fields that expire around the shutdown, and writes until
        // it starts: no time for the replica to have them all.
        for i in 0..200 {
            let ttl = (50 + 7 * i).to_string();
            assert!(
                m.cmd(&["SET", &format!("ttl:{round}:{i}"), "v", "PX", &ttl])
                    .ok()
            );
            let hash = format!("h:{round}:{}", i % 20);
            let field = format!("f{i}");
            m.cmd(&["HSET", &hash, &field, "v"]);
            m.cmd(&["HPEXPIRE", &hash, &ttl, "FIELDS", "1", &field]);
            m.cmd(&["INCR", "counter"]);
        }
        drop(m);
        master.shutdown();
        let log = master.log();
        assert!(
            log.matches("has the whole stream").count() > round,
            "round {round}: the master did not see its replica take the whole stream:\n{log}"
        );
        master.restart_master(&mut [&mut replica]);
        let mut m = master.conn();
        wait_link_up(&mut r);
        assert_eq!(
            m.stat("sync_full"),
            0,
            "round {round}: the replica was sent the dataset again:\n{}\n{}",
            master.log(),
            replica.log()
        );
        assert_eq!(m.stat("sync_partial_ok"), 1, "round {round}");
        // Every key and field with a TTL has gone by now, on both sides.
        std::thread::sleep(Duration::from_millis(2000));
        assert_same_dataset(&mut m, &mut r);
    }
}

/// The shutdown's wait for its replicas lasts at most `shutdown-timeout`,
/// and `SHUTDOWN NOW` does not wait at all.
#[test]
fn a_shutdown_waits_for_a_silent_replica_no_longer_than_shutdown_timeout() {
    let mut master = Server::start(&["--aof"]);
    let relay = Relay::to(master.port);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    assert_eq!(
        m.cmd(&["CONFIG", "GET", "shutdown-timeout"]).arr()[1].s(),
        "10"
    );
    write_batch(&mut m, 0, 20);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);

    // Connected, and receiving nothing: it never acknowledges what follows.
    relay.pause();
    write_batch(&mut m, 1, 20);
    let started = Instant::now();
    let _ = m.writer.write_all(b"*2\r\n$8\r\nSHUTDOWN\r\n$3\r\nNOW\r\n");
    while master.child.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < Duration::from_secs(20), "no exit");
        std::thread::sleep(Duration::from_millis(20));
    }
    let now_took = started.elapsed();
    assert!(
        now_took < Duration::from_secs(5),
        "SHUTDOWN NOW waited {now_took:?}"
    );
    assert!(!master.log().contains("did not acknowledge"));

    relay.resume();
    if master.restart() {
        relay.retarget(master.port);
    }
    let mut m = master.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert!(m.cmd(&["CONFIG", "SET", "shutdown-timeout", "2"]).ok());
    assert_eq!(
        m.cmd(&["CONFIG", "GET", "shutdown-timeout"]).arr()[1].s(),
        "2"
    );
    relay.pause();
    write_batch(&mut m, 2, 20);
    drop(m);
    let started = Instant::now();
    master.shutdown();
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_secs(10),
        "the shutdown took {took:?}"
    );
    assert!(
        master
            .log()
            .contains("did not acknowledge the end of the stream"),
        "{}",
        master.log()
    );
    relay.resume();
}

/// `queued=` of the master's `slave0` line, or `None` while it has none.
fn queued(master: &mut Conn) -> Option<u64> {
    let info = master.cmd(&["INFO", "replication"]);
    let row = info
        .s()
        .lines()
        .find(|l| l.starts_with("slave0:"))?
        .to_string();
    row.split(',')
        .find_map(|kv| kv.strip_prefix("queued="))
        .map(|n| n.trim().parse().unwrap())
}

/// A master whose replica's full sync is held up by `pause_after`, with
/// 20 MB in its dataset and `repl-replica-max-backlog-bytes` 1 MB; and 4 MB
/// written while the replica can read nothing.
fn full_sync_with_writes_queued(sync_limit: &str) -> (Server, Relay, Server) {
    // A backlog smaller than the queue the sync is allowed: it is the larger
    // of the two that applies, and a replica dropped from its sync is then
    // sent the dataset again.
    let master = Server::start(&[
        "--repl-replica-max-backlog-bytes",
        "1048576",
        "--repl-backlog-size",
        "1048576",
    ]);
    let mut m = master.conn();
    assert!(
        m.cmd(&[
            "CONFIG",
            "SET",
            "repl-replica-sync-max-backlog-bytes",
            sync_limit
        ])
        .ok()
    );
    let value = "v".repeat(1000);
    for i in 0..20_000 {
        assert!(m.cmd(&["SET", &format!("base:{i}"), &value]).ok());
    }
    let relay = Relay::to(master.port);
    // The handshake goes through, and the payload stops part-way.
    relay.pause_after(64 * 1024);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    wait_until("the master to register its replica", || {
        queued(&mut m).is_some()
    });
    for i in 0..4_000 {
        assert!(m.cmd(&["SET", &format!("during:{i}"), &value]).ok());
    }
    assert!(m.cmd(&["INCR", "counter"]).i() > 0);
    (master, relay, replica)
}

/// A full sync completes even though what is written while the replica
/// receives and loads the dataset is more than `repl-replica-max-backlog-bytes`
/// (#305): the replica reads nothing of the stream until it has loaded, and
/// the sync has an allowance of its own, `repl-replica-sync-max-backlog-bytes`.
/// It used to be dropped at the streaming limit and start again, for as long
/// as the writes lasted. Both limits can be changed at runtime, and `INFO`
/// shows what is queued for each replica.
#[test]
fn a_full_sync_has_room_for_the_writes_made_while_it_loads() {
    let (master, relay, replica) = full_sync_with_writes_queued("64mb");
    let mut m = master.conn();
    assert_eq!(
        m.cmd(&["CONFIG", "GET", "repl-replica-sync-max-backlog-bytes"])
            .arr()[1]
            .s(),
        "67108864"
    );
    assert_eq!(
        m.cmd(&["CONFIG", "GET", "repl-replica-max-backlog-bytes"])
            .arr()[1]
            .s(),
        "1048576"
    );
    let waiting = queued(&mut m).unwrap();
    assert!(waiting > 1024 * 1024, "queued={waiting}");

    relay.resume();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 1, "{}", master.log());
    // The queue's peak is logged once the replica streams, at the next write.
    assert!(m.cmd(&["INCR", "counter"]).i() > 0);
    wait_until("the master to log the sync's queue peak", || {
        master.log().contains("is streaming: its queue peaked at")
    });
    assert!(!master.log().contains("exceeded backlog limit"));
    assert!(
        m.cmd(&["CONFIG", "SET", "repl-replica-max-backlog-bytes", "2mb"])
            .ok()
    );
    assert_eq!(
        m.cmd(&["CONFIG", "GET", "repl-replica-max-backlog-bytes"])
            .arr()[1]
            .s(),
        "2097152"
    );
}

/// The sync's allowance is a bound: past it the replica is dropped, as a
/// streaming one is past its own, and the master's memory stays bounded.
#[test]
fn a_full_sync_past_its_own_queue_limit_is_dropped_and_tried_again() {
    let (master, relay, replica) = full_sync_with_writes_queued("1mb");
    let mut m = master.conn();
    wait_until("the master to drop the replica", || {
        master.log().contains("during its full sync) — evicting")
    });
    relay.resume();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert!(m.stat("sync_full") >= 2, "{}", master.log());
}

/// A replica stopped in the middle of a full sync, with its dataset dropped
/// and the master's not yet loaded, does not save that over its last good
/// dump: `dump.kdb` and its resync point stay as they were, and the next
/// start syncs again. It used to write a dump of what it held then, empty
/// or in part, and a restart loaded that.
#[cfg(unix)]
#[test]
fn a_replica_stopped_during_a_full_sync_keeps_its_last_good_dump() {
    // 16 KiB of backlog: the replica's restart cannot be continued.
    let master = Server::start(&["--repl-backlog-size", "16384"]);
    let port = master.port.to_string();
    let mut replica = Server::start_with_env(
        &["--replicaof", "127.0.0.1", &port],
        &[("KIVIDB_TEST_FULL_SYNC_LOAD_DELAY_MS", "4000")],
    );
    let mut m = master.conn();
    write_batch(&mut m, 0, 200);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    drop(r);
    replica.shutdown();
    let good = std::fs::read(replica.dir.join("dump.kdb")).unwrap();
    let point = std::fs::read(replica.dir.join("dump.kdb.repl")).unwrap();

    write_batch(&mut m, 1, 400); // more than the backlog holds
    replica.restart();
    let mut r = replica.conn();
    wait_until("the replica to be loading the full sync", || {
        r.info("replication", "master_sync_in_progress") == "1"
    });
    let pid = replica.child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while replica.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the replica did not exit");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        replica.log().contains("the final save is skipped"),
        "{}",
        replica.log()
    );
    assert!(std::fs::read(replica.dir.join("dump.kdb")).unwrap() == good);
    assert!(std::fs::read(replica.dir.join("dump.kdb.repl")).unwrap() == point);

    // Started again, it syncs again.
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
}

/// A master killed outright and started from its AOF knows nothing of where
/// its old stream stood. Its replica, if it holds the same data, is still
/// continued rather than sent everything: the master fingerprints its
/// dataset as it starts and the replica compares. Holding something else,
/// the replica is sent everything, as before.
#[test]
fn a_killed_master_continues_a_replica_that_holds_the_same_data() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--aof"]);
    let mut m = master.conn();
    let mut r = replica.conn();
    write_batch(&mut m, 0, 200);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    drop((m, r));
    // Let the AOF reach the disk, then kill: no save, no saved position.
    std::thread::sleep(Duration::from_millis(1500));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    write_batch(&mut m, 1, 20);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(
        m.stat("sync_full"),
        0,
        "{}\n{}",
        master.log(),
        replica.log()
    );
    assert_eq!(m.stat("sync_partial_ok"), 1);

    // Both killed and started again: the same.
    drop((m, r));
    std::thread::sleep(Duration::from_millis(1500));
    replica.kill();
    master.kill();
    master.restart_master(&mut [&mut replica]);
    replica.restart();
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 0, "{}", replica.log());

    // The replica down while the master took writes: it holds less, and is
    // sent everything.
    drop((m, r));
    replica.kill();
    let mut m = master.conn();
    write_batch(&mut m, 2, 20);
    drop(m);
    std::thread::sleep(Duration::from_millis(1500));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    replica.restart();
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 1);
}

/// A master's fingerprint describes its dataset at the start of its own
/// stream. Once it has followed another master, synced in full from it, and
/// been promoted, that is no longer anything it can continue a replica
/// from: a replica that holds the dataset it started with is sent the
/// dataset it holds now. With the other master at offset 0 when the full
/// sync was cut (it had just been started from its AOF), nothing else stops
/// such a replica being continued from offset 1 with its old data.
#[test]
fn a_promoted_node_offers_no_fingerprint_of_the_dataset_it_replaced() {
    a_fingerprint_does_not_outlive_a_full_sync(true);
}

/// The same with the other master past offset 0: the replica is sent the
/// dataset, and the log says nothing of a `VADD` there is none of.
#[test]
fn a_promoted_node_sends_a_replica_its_dataset_without_blaming_a_vadd() {
    a_fingerprint_does_not_outlive_a_full_sync(false);
}

fn a_fingerprint_does_not_outlive_a_full_sync(other_master_at_zero: bool) {
    // A: the master B will sync from.
    let mut a = Server::start(&["--aof"]);
    write_batch(&mut a.conn(), 0, 30);
    if other_master_at_zero {
        // Killed and started from its AOF: its stream starts again at 0.
        std::thread::sleep(Duration::from_millis(1500));
        a.kill();
        a.restart();
    }
    // B: other data, fingerprinted as it starts.
    let mut b = Server::start(&["--aof"]);
    write_batch(&mut b.conn(), 1, 30);
    std::thread::sleep(Duration::from_millis(1500));
    b.kill();
    b.restart();
    // C: the data B started with.
    let c = Server::start(&[]);
    write_batch(&mut c.conn(), 1, 30);

    let (mut ca, mut cb) = (a.conn(), b.conn());
    assert!(
        cb.cmd(&["REPLICAOF", "127.0.0.1", &a.port.to_string()])
            .ok()
    );
    wait_link_up(&mut cb);
    assert_same_dataset(&mut ca, &mut cb);
    assert!(cb.cmd(&["REPLICAOF", "NO", "ONE"]).ok());

    let mut cc = c.conn();
    assert!(
        cc.cmd(&["REPLICAOF", "127.0.0.1", &b.port.to_string()])
            .ok()
    );
    wait_link_up(&mut cc);
    assert_same_dataset(&mut cb, &mut cc);
    assert_eq!(cb.stat("sync_full"), 1, "{}", b.log());
    assert_eq!(cb.stat("sync_partial_ok"), 0, "{}", b.log());
    assert!(!b.log().contains("VADD"), "{}", b.log());
}

/// A replica that was killed has an append-only file with more in it than
/// its last save: the saved position is not where its dataset is, and it
/// must not be used.
#[test]
fn a_killed_replica_with_an_aof_resyncs_in_full() {
    let master = Server::start(&[]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--aof"]);
    let mut m = master.conn();
    let mut r = replica.conn();

    write_batch(&mut m, 0, 30);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    // These reach the replica's AOF, after the save made at the first sync.
    write_batch(&mut m, 1, 30);
    assert_same_dataset(&mut m, &mut r);
    drop(r);
    std::thread::sleep(Duration::from_millis(1500));

    replica.kill();
    write_batch(&mut m, 2, 30);
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 2);
    assert_eq!(m.stat("sync_partial_ok"), 0);
}

/// A node that took writes of its own is no longer a position in its old
/// master's stream.
#[test]
fn a_replica_that_was_written_to_resyncs_in_full() {
    let master = Server::start(&[]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());

    write_batch(&mut m, 0, 20);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);

    assert!(r.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
    assert!(r.cmd(&["SET", "written-while-master", "x"]).ok());
    assert!(r.cmd(&["INCR", "counter"]).i() > 0);
    // The old master never empties here, so the dataset guard has no say.
    assert!(r.cmd(&["REPLICAOF", "127.0.0.1", &port]).ok());
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(r.cmd(&["EXISTS", "written-while-master"]).i(), 0);
    assert_eq!(m.stat("sync_full"), 2);
    assert_eq!(m.stat("sync_partial_ok"), 0);
}

/// A `SELECT` changes no data: a client that selects a database on a
/// replica leaves it where it is in its master's stream, and a dropped link
/// is resumed with a partial resync (#424). The `SELECT` counted as a write
/// of the replica's own, and the replica resynced in full: every client
/// configured with a database other than 0 did that to it.
#[test]
fn a_select_on_a_replica_keeps_its_partial_resync() {
    let master = Server::start(&[]);
    let relay = Relay::to(master.port);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    let (mut m, mut r) = (master.conn(), replica.conn());

    write_batch(&mut m, 0, 20);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);

    relay.cut();
    wait_link_down(&mut r);
    assert!(r.cmd(&["SELECT", "3"]).ok());
    assert!(r.cmd(&["SELECT", "0"]).ok());
    write_batch(&mut m, 1, 20);
    relay.restore();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 1, "{}", replica.log());
    assert_eq!(m.stat("sync_partial_ok"), 1);
}

/// `repl-diskless-load`: by default the local dataset is dropped before the
/// master's is loaded, so a full resync needs memory for one dataset; with
/// `swapdb` the old one is kept until the new one is in. Either way the
/// replica ends up with the master's data and nothing else — and either way
/// the guard against an empty master is asked first.
#[test]
fn a_full_resync_replaces_the_local_dataset_in_either_load_mode() {
    for mode in ["disabled", "swapdb"] {
        let master = Server::start(&[]);
        let port = master.port.to_string();
        let replica = Server::start(&["--repl-diskless-load", mode]);
        let (mut m, mut r) = (master.conn(), replica.conn());

        for i in 0..200 {
            assert!(r.cmd(&["SET", &format!("local:{i}"), "x"]).ok());
        }
        write_batch(&mut m, 0, 30);
        assert!(r.cmd(&["REPLICAOF", "127.0.0.1", &port]).ok());
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(r.cmd(&["EXISTS", "local:0", "local:199"]).i(), 0, "{mode}");
        assert_eq!(r.info("persistence", "loading"), "0");
        assert_eq!(
            replica.log().contains("Dropped the 200 local keys"),
            mode == "disabled",
            "{mode}: {}",
            replica.log()
        );
        assert_eq!(
            r.cmd(&["CONFIG", "GET", "repl-diskless-load"]).arr()[1].s(),
            mode
        );
    }

    // An empty master is refused before anything is dropped.
    let master = Server::start(&[]);
    let port = master.port.to_string();
    let replica = Server::start(&[]);
    let mut r = replica.conn();
    for i in 0..50 {
        assert!(r.cmd(&["SET", &format!("local:{i}"), "x"]).ok());
    }
    assert!(r.cmd(&["REPLICAOF", "127.0.0.1", &port]).ok());
    wait_until("the refusal", || {
        r.info("replication", "replica_full_syncs_refused") != "0"
    });
    assert_eq!(r.cmd(&["DBSIZE"]).i(), 50);
    assert!(!replica.log().contains("Dropped the"), "{}", replica.log());
}

/// The same, with clients writing all the while and the master's heartbeat
/// going into the stream every second: the position a replica continues from
/// has to be exact whatever was in flight when the link was cut.
#[test]
fn partial_resyncs_under_load_lose_and_repeat_nothing() {
    // A backlog the writers cannot outrun. What is tested here is that the
    // replica continues from exactly where it was, not how much the master
    // keeps: with the default megabyte, four writers on a slow machine write
    // more than that while the link is down, and the master — rightly —
    // answers the next PSYNC with a full resync.
    let master = Server::start(&[
        "--repl-ping-replica-period",
        "1",
        "--repl-backlog-size",
        "268435456",
    ]);
    let relay = Relay::to(master.port);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_link_up(&mut r);

    let stop = Arc::new(AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|w| {
            let stop = Arc::clone(&stop);
            let mut c = master.conn();
            std::thread::spawn(move || {
                let mut n = 0usize;
                while !stop.load(Ordering::Relaxed) {
                    assert!(c.cmd(&["INCR", "counter"]).i() > 0);
                    assert!(c.cmd(&["RPUSH", "list", &format!("{w}-{n}")]).i() > 0);
                    assert!(c.cmd(&["APPEND", &format!("log:{w}"), "x"]).i() > 0);
                    n += 1;
                    if n.is_multiple_of(50) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            })
        })
        .collect();

    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(300));
        relay.cut();
        wait_link_down(&mut r);
        std::thread::sleep(Duration::from_millis(200));
        relay.restore();
        wait_link_up(&mut r);
    }
    // Long enough for a heartbeat or two to go by.
    std::thread::sleep(Duration::from_millis(2500));
    stop.store(true, Ordering::Relaxed);
    for w in writers {
        w.join().unwrap();
    }

    assert_same_dataset(&mut m, &mut r);
    for w in 0..4 {
        let key = format!("log:{w}");
        assert_eq!(m.cmd(&["STRLEN", &key]), r.cmd(&["STRLEN", &key]));
    }
    assert_eq!(m.stat("sync_full"), 1, "{}", replica.log());
    assert_eq!(m.stat("sync_partial_ok"), 6);
}

/// A replica promoted while clients are already writing to it, as after a
/// `CLUSTER FAILOVER`: the replication session it ran as a replica noticed
/// the promotion up to 200 ms later, and then wrote its own last position
/// over the new master's offset. The writes of that moment stayed in the
/// backlog and reached the replicas continued from it, but the master's
/// offset no longer counted them. The next full sync restarted the backlog
/// at the shorter offset ("Backlog restarted at offset X (it ended at X+N)"),
/// and a replica that had been continued before it, asking after a restart
/// to continue from its own position, was sent the stream from N bytes too
/// far on: from the middle of a command. It parsed nothing of it, ever, and
/// went on acknowledging the position it was stuck at — online, lag 0, and
/// no write applied after its partial resync.
#[test]
fn a_replica_continued_by_a_promoted_master_gets_every_write_after_its_next_resync() {
    let master = Server::start(&[]);
    let master_port = master.port.to_string();
    let promoted = Server::start(&[
        "--replicaof",
        "127.0.0.1",
        &master_port,
        "--repl-backlog-size",
        "16777216",
    ]);
    let follower = Server::start(&["--replicaof", "127.0.0.1", &master_port]);
    let (mut m, mut p, mut f) = (master.conn(), promoted.conn(), follower.conn());
    write_batch(&mut m, 0, 50);
    wait_link_up(&mut p);
    wait_link_up(&mut f);
    assert_same_dataset(&mut m, &mut p);
    assert_same_dataset(&mut m, &mut f);

    // A client that writes to the replica until it is promoted, and goes on
    // writing to it afterwards, through the moment its old session notices.
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let stop = Arc::clone(&stop);
        let mut c = promoted.conn();
        std::thread::spawn(move || {
            let mut written = 0usize;
            while !stop.load(Ordering::Relaxed) {
                // Of different lengths, so that a position off by some
                // number of writes is not also a command boundary.
                let value = "v".repeat(written % 7 + 1);
                if c.cmd(&["SET", &format!("during:{written}"), &value]).ok() {
                    written += 1;
                }
            }
            written
        })
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(p.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
    std::thread::sleep(Duration::from_millis(600));
    stop.store(true, Ordering::Relaxed);
    assert!(
        writer.join().unwrap() > 0,
        "no write reached the promoted node"
    );

    // The master's other replica follows the promoted one, through a link
    // the test can cut, and is continued: same stream, carried on.
    let relay = Relay::to(promoted.port);
    assert!(
        f.cmd(&["REPLICAOF", "127.0.0.1", &relay.port.to_string()])
            .ok()
    );
    wait_until("the follower to have every write", || {
        f.cmd(&["DBSIZE"]) == p.cmd(&["DBSIZE"])
    });
    assert_eq!(p.stat("sync_partial_ok"), 1, "{}", promoted.log());
    assert_eq!(p.stat("sync_full"), 0);

    // A full sync on the promoted node: a new replica.
    let third = Server::start(&["--replicaof", "127.0.0.1", &promoted.port.to_string()]);
    let mut t = third.conn();
    wait_link_up(&mut t);
    assert_eq!(p.stat("sync_full"), 1);

    // The follower loses its link, as when it is restarted, while more is
    // written than the promoted node's writes of that moment came to; and
    // asks to continue from where it is.
    relay.cut();
    wait_link_down(&mut f);
    let big = "b".repeat(256 * 1024);
    for i in 0..8 {
        assert!(p.cmd(&["SET", &format!("big:{i}"), &big]).ok());
    }
    write_batch(&mut p, 1, 30);
    relay.restore();
    wait_link_up(&mut f);
    // And writes made after it was continued reach it.
    write_batch(&mut p, 2, 30);

    assert_same_dataset(&mut p, &mut f);
    assert_same_dataset(&mut p, &mut t);
    assert_eq!(p.stat("sync_partial_ok"), 2, "{}", follower.log());
    assert_eq!(p.stat("sync_full"), 1, "{}", follower.log());
    assert!(
        !promoted.log().contains("Backlog restarted"),
        "{}",
        promoted.log()
    );
}

/// A write a promoted node accepts the moment it takes writes, the rest of
/// the promotion still to come (held there by a failpoint), is in its
/// stream: the old master's other replica, continued from the point where
/// the two streams part, is sent it. On a node that was a replica from the
/// start, and on one that kept a backlog of its own as a master before.
#[test]
fn a_write_accepted_as_a_node_is_promoted_reaches_the_replicas_it_continues() {
    for io in io_models() {
        for was_master in [false, true] {
            let what = format!("{io}, a master before: {was_master}");
            let master = Server::start(&["--io-model", io]);
            let master_port = master.port.to_string();
            let promoted = Server::start_with_env(
                &["--io-model", io],
                &[("KIVIDB_TEST_FAILPOINTS", "promotion-takes-writes")],
            );
            let promoted_port = promoted.port.to_string();
            let follower = Server::start(&["--io-model", io]);
            let (mut m, mut p, mut f) = (master.conn(), promoted.conn(), follower.conn());
            if was_master {
                assert!(p.cmd(&["SET", "own", "1"]).ok(), "{what}");
                assert!(
                    f.cmd(&["REPLICAOF", "127.0.0.1", &promoted_port]).ok(),
                    "{what}"
                );
                wait_link_up(&mut f);
            }
            write_batch(&mut m, 0, 50);
            for c in [&mut p, &mut f] {
                assert!(
                    c.cmd(&["REPLICAOF", "127.0.0.1", &master_port]).ok(),
                    "{what}"
                );
            }
            // Both hold the master's dataset and are at its offset.
            for c in [&mut p, &mut f] {
                wait_link_up(c);
                wait_until("the master's dataset", || {
                    c.cmd(&["GET", "key:0:49"]) == V::Str("value".into())
                });
            }
            assert_same_dataset(&mut m, &mut p);
            assert_same_dataset(&mut m, &mut f);

            let held = promoted.dir.join("failpoint.promotion-takes-writes.1");
            let promotion = {
                let mut c = promoted.conn();
                std::thread::spawn(move || c.cmd(&["REPLICAOF", "NO", "ONE"]))
            };
            wait_until("the promotion to take writes", || held.exists());
            // On several connections: one served by the worker the promotion
            // is held on is answered only once it is let go.
            let written = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let writers: Vec<_> = (0..8)
                .map(|i| {
                    let written = Arc::clone(&written);
                    let port = promoted.port;
                    std::thread::spawn(move || {
                        let mut c = Conn::connect(port);
                        let reply = c.cmd(&["SET", &format!("held:{i}"), "1"]);
                        written.fetch_add(1, Ordering::SeqCst);
                        reply
                    })
                })
                .collect();
            wait_until("a write while the promotion is held", || {
                written.load(Ordering::SeqCst) > 0
            });
            assert!(held.exists(), "{what}");
            std::fs::remove_file(&held).unwrap();
            assert!(promotion.join().unwrap().ok(), "{what}");
            for writer in writers {
                let reply = writer.join().unwrap();
                assert!(reply.ok(), "{what}: {reply:?}");
            }

            assert!(
                f.cmd(&["REPLICAOF", "127.0.0.1", &promoted_port]).ok(),
                "{what}"
            );
            wait_until("the follower to be continued", || {
                p.stat("sync_partial_ok") + p.stat("sync_full") > i64::from(was_master)
            });
            wait_link_up(&mut f);
            assert!(p.cmd(&["SET", "after", "1"]).ok(), "{what}");
            wait_until("the write made after it was continued", || {
                f.cmd(&["GET", "after"]) == V::Str("1".into())
            });
            for i in 0..8 {
                assert_eq!(
                    f.cmd(&["GET", &format!("held:{i}")]),
                    V::Str("1".into()),
                    "{what}: held:{i} did not reach the follower"
                );
            }
            assert_same_dataset(&mut p, &mut f);
            assert_eq!(p.stat("sync_partial_ok"), 1, "{what}: {}", promoted.log());
        }
    }
}

/// A replica keeps what it records of its master's stream for as long as it
/// is a replica: `repl-backlog-ttl` counts from its promotion. Its timer
/// running while the promotion sets the stream up (held there by a
/// failpoint) leaves the backlog on, and a replica continued next is sent
/// every write made since.
#[test]
fn repl_backlog_ttl_does_not_release_the_backlog_of_a_replica_being_promoted() {
    let master = Server::start(&[]);
    let master_port = master.port.to_string();
    let promoted = Server::start_with_env(
        &[
            "--repl-backlog-ttl",
            "1",
            "--replicaof",
            "127.0.0.1",
            &master_port,
        ],
        &[("KIVIDB_TEST_FAILPOINTS", "promotion-stream")],
    );
    let follower = Server::start(&["--replicaof", "127.0.0.1", &master_port]);
    let (mut m, mut p, mut f) = (master.conn(), promoted.conn(), follower.conn());
    wait_link_up(&mut p);
    wait_link_up(&mut f);
    // Longer than the time to live, never a second without a write.
    let until = Instant::now() + Duration::from_secs(3);
    let mut round = 0;
    while Instant::now() < until {
        write_batch(&mut m, round, 1);
        round += 1;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_same_dataset(&mut m, &mut p);
    assert_same_dataset(&mut m, &mut f);
    assert!(
        !promoted.log().contains("backlog released"),
        "{}",
        promoted.log()
    );

    let held = promoted.dir.join("failpoint.promotion-stream.1");
    let promotion = {
        let mut c = promoted.conn();
        std::thread::spawn(move || c.cmd(&["REPLICAOF", "NO", "ONE"]))
    };
    wait_until("the promotion to set its stream up", || held.exists());
    // The timer runs once a second.
    std::thread::sleep(Duration::from_millis(2500));
    std::fs::remove_file(&held).unwrap();
    assert!(promotion.join().unwrap().ok());
    write_batch(&mut p, round, 10);

    let promoted_port = promoted.port.to_string();
    assert!(f.cmd(&["REPLICAOF", "127.0.0.1", &promoted_port]).ok());
    wait_until("the follower to be synced", || {
        p.stat("sync_partial_ok") + p.stat("sync_full") > 0
    });
    wait_link_up(&mut f);
    write_batch(&mut p, round + 1, 10);
    assert_same_dataset(&mut p, &mut f);
}

/// A master whose replica is away gives its backlog up, and goes on taking
/// writes that are in no stream. The replica comes back when another has
/// synced since: it is sent the dataset, not continued. Asked for under the
/// master's own id, under the id of the stream the master followed before it
/// was promoted, and with the fingerprint of the dataset it started with;
/// the AOF off (the offset stands still meanwhile), on, and switched off
/// once the backlog is gone.
#[test]
fn a_replica_away_since_before_the_backlog_was_released_is_sent_the_dataset() {
    for by in ["id", "second id", "fingerprint"] {
        for aof in ["off", "on", "on, then off"] {
            let what = format!("by {by}, AOF {aof}");
            let old = Server::start(&[]);
            let old_port = old.port.to_string();
            let mut master = Server::start_with_env(
                if aof == "off" {
                    &[]
                } else {
                    &["--appendonly", "yes"]
                },
                &[("KIVIDB_TEST_FAILPOINTS", "repl-backlog-ttl")],
            );
            let away = Server::start(&[]);
            let mut a = away.conn();
            let follow = |c: &mut Conn, port: &str| {
                assert!(c.cmd(&["REPLICAOF", "127.0.0.1", port]).ok(), "{what}");
                wait_link_up(c);
            };
            if by == "second id" {
                let mut o = old.conn();
                let mut m = master.conn();
                follow(&mut m, &old_port);
                follow(&mut a, &old_port);
                write_batch(&mut o, 0, 10);
                assert_same_dataset(&mut o, &mut m);
                assert_same_dataset(&mut o, &mut a);
                // Both cut off at one point of the stream: nothing is
                // written, and no heartbeat is due for ten seconds.
                assert!(a.cmd(&["REPLICAOF", "127.0.0.1", "1"]).ok(), "{what}");
                assert!(m.cmd(&["REPLICAOF", "NO", "ONE"]).ok(), "{what}");
            } else {
                let mut m = master.conn();
                write_batch(&mut m, 0, 10);
                follow(&mut a, &master.port.to_string());
                assert_same_dataset(&mut m, &mut a);
                assert!(a.cmd(&["REPLICAOF", "127.0.0.1", "1"]).ok(), "{what}");
                if by == "fingerprint" {
                    assert!(m.cmd(&["SAVE"]).ok(), "{what}");
                    let _ = std::fs::remove_file(master.dir.join("dump.kdb.repl"));
                    master.kill();
                    master.restart();
                }
            }
            let mut m = master.conn();
            let released = "replication backlog released";
            assert!(!master.log().contains(released), "{what}");
            let over = master.dir.join("inject.repl-backlog-ttl");
            std::fs::write(&over, "").unwrap();
            wait_until("the backlog to be released", || {
                master.log().contains(released)
            });
            std::fs::remove_file(&over).unwrap();
            if aof == "on, then off" {
                assert!(m.cmd(&["CONFIG", "SET", "appendonly", "no"]).ok(), "{what}");
            }
            write_batch(&mut m, 1, 10);

            let new = Server::start(&[]);
            let master_port = master.port.to_string();
            let mut n = new.conn();
            follow(&mut n, &master_port);
            let continued = m.stat("sync_partial_ok");
            follow(&mut a, &master_port);
            write_batch(&mut m, 2, 10);
            assert_eq!(m.stat("sync_partial_ok"), continued, "{what}: continued");
            assert_same_dataset(&mut m, &mut n);
            assert_same_dataset(&mut m, &mut a);
        }
    }
}

/// A master that releases its backlog moves its offset by one: a replica
/// that syncs afterwards is ahead of one that was away since before, though
/// the writes in between are in no stream. From that step on the offset is
/// one and the same everywhere: `INFO`, the full sync, the backlog, the
/// acknowledgements (`WAIT`), the saved point, and a promotion of the
/// replica that synced.
#[test]
fn a_replica_synced_after_the_backlog_was_released_is_ahead_of_one_away_since_before() {
    fn offset(c: &mut Conn, field: &str) -> u64 {
        c.info("replication", field).parse().unwrap()
    }
    for aof in [false, true] {
        let what = format!("AOF {aof}");
        let args: &[&str] = if aof { &["--appendonly", "yes"] } else { &[] };
        let master =
            Server::start_with_env(args, &[("KIVIDB_TEST_FAILPOINTS", "repl-backlog-ttl")]);
        let master_port = master.port.to_string();
        let away = Server::start(args);
        let (mut m, mut a) = (master.conn(), away.conn());
        write_batch(&mut m, 0, 10);
        assert!(a.cmd(&["REPLICAOF", "127.0.0.1", &master_port]).ok());
        wait_link_up(&mut a);
        write_batch(&mut m, 1, 10);
        assert_same_dataset(&mut m, &mut a);
        assert!(a.cmd(&["REPLICAOF", "127.0.0.1", "1"]).ok());
        wait_until("the master to have no replica", || {
            m.info("replication", "connected_slaves") == "0"
        });
        let before = offset(&mut m, "master_repl_offset");
        let away_at = offset(&mut a, "slave_repl_offset");
        assert!(away_at <= before, "{what}");

        let over = master.dir.join("inject.repl-backlog-ttl");
        std::fs::write(&over, "").unwrap();
        wait_until("the backlog to be released", || {
            master.log().contains("replication backlog released")
        });
        std::fs::remove_file(&over).unwrap();
        assert_eq!(offset(&mut m, "master_repl_offset"), before + 1, "{what}");
        write_batch(&mut m, 2, 10);
        let base = offset(&mut m, "master_repl_offset");
        assert_eq!(base > before + 1, aof, "{what}: counted for the AOF only");

        let new = Server::start(args);
        let mut n = new.conn();
        assert!(n.cmd(&["REPLICAOF", "127.0.0.1", &master_port]).ok());
        wait_link_up(&mut n);
        assert_eq!(offset(&mut a, "slave_repl_offset"), away_at, "{what}");
        assert!(offset(&mut n, "slave_repl_offset") > away_at, "{what}");
        // The backlog begins with the byte after the full sync.
        write_batch(&mut m, 3, 10);
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{what}");
        wait_until("the backlog to be reported", || {
            offset(&mut m, "repl_backlog_first_byte_offset") == base + 1
        });
        assert_same_dataset(&mut m, &mut n);
        let replica_at = offset(&mut n, "slave_repl_offset");
        assert!(
            replica_at <= offset(&mut m, "master_repl_offset"),
            "{what}: ahead of its master"
        );

        // What a save records, on the master (with the AOF on) and on the
        // replica: heartbeats may move the offset around it.
        for (c, server, field, saves) in [
            (&mut m, &master, "master_repl_offset", aof),
            (&mut n, &new, "slave_repl_offset", true),
        ] {
            let from = offset(c, field);
            assert!(c.cmd(&["SAVE"]).ok(), "{what}");
            let to = offset(c, field);
            let point = std::fs::read_to_string(server.dir.join("dump.kdb.repl"));
            assert_eq!(point.is_ok(), saves, "{what}: {field}");
            if let Ok(point) = point {
                let saved: u64 = point.lines().nth(2).unwrap().parse().unwrap();
                assert!((from..=to).contains(&saved), "{what}: {field}: {saved}");
            }
        }

        // The replica that synced is promoted, and goes on from there: the
        // one that was away is sent its dataset.
        assert!(n.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
        assert!(offset(&mut n, "master_repl_offset") >= replica_at);
        write_batch(&mut n, 4, 10);
        let new_port = new.port.to_string();
        assert!(a.cmd(&["REPLICAOF", "127.0.0.1", &new_port]).ok());
        wait_link_up(&mut a);
        write_batch(&mut n, 5, 10);
        assert_same_dataset(&mut n, &mut a);
        assert_eq!(n.stat("sync_full"), 1, "{what}");
        assert_eq!(n.stat("sync_partial_ok"), 0, "{what}");
    }
}

/// Several connections writing the same keys at once: the replica — and the
/// append-only file — must take those writes in the order the master did.
/// They did not; with six writers, hundreds of list elements were out of
/// place on the replica after every run, and appended strings differed.
#[cfg(feature = "lua")]
#[test]
fn concurrent_writes_to_one_key_are_replicated_in_the_order_they_were_applied() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_link_up(&mut r);

    let script = "redis.call('RPUSH', KEYS[1], ARGV[1]) \
                  redis.call('APPEND', 'str', ARGV[2]) \
                  return redis.call('INCR', 'counter')";
    let writers: Vec<_> = (0..6)
        .map(|w| {
            let mut c = master.conn();
            std::thread::spawn(move || {
                for n in 0..800 {
                    let tag = format!("{w}-{n}");
                    if w < 2 {
                        // Two of them through a script, whose writes are
                        // ordered against everybody else's as a unit — and
                        // which wait for each other, and are waited for,
                        // rather than anyone being told BUSY.
                        let reply = c.cmd(&["EVAL", script, "1", "list", &tag, "s"]);
                        assert!(matches!(reply, V::Int(_)), "{reply:?}");
                    } else {
                        assert!(c.cmd(&["RPUSH", "list", &tag]).i() > 0);
                        assert!(c.cmd(&["APPEND", "str", &w.to_string()]).i() > 0);
                        assert!(c.cmd(&["INCR", "counter"]).i() > 0);
                    }
                    assert!(c.cmd(&["SET", "last", &tag]).ok());
                    assert!(c.cmd(&["MSET", "pair:a", &tag, "pair:b", &tag]).ok());
                }
            })
        })
        .collect();
    for w in writers {
        w.join().unwrap();
    }

    let probes: [&[&str]; 7] = [
        &["GET", "counter"],
        &["LRANGE", "list", "0", "-1"],
        &["GET", "str"],
        &["GET", "last"],
        &["MGET", "pair:a", "pair:b"],
        &["LLEN", "list"],
        &["DBSIZE"],
    ];
    assert_same_dataset(&mut m, &mut r);
    let on_master: Vec<V> = probes.iter().map(|p| m.cmd(p)).collect();
    for (probe, expected) in probes.iter().zip(&on_master) {
        // Lengths first: a mismatch in a 4800-element list is not something
        // to print.
        let got = r.cmd(probe);
        if let (V::Arr(a), V::Arr(b)) = (expected, &got) {
            let wrong = a.iter().zip(b).filter(|(x, y)| x != y).count();
            assert_eq!(
                wrong, 0,
                "{probe:?}: {wrong} positions differ on the replica"
            );
        }
        assert!(*expected == got, "{probe:?} differs on the replica");
    }

    // The append-only file holds the same order: kill the master, so that
    // nothing is saved on the way out, and let it replay.
    drop(m);
    std::thread::sleep(Duration::from_millis(1500));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    for (probe, expected) in probes.iter().zip(&on_master) {
        assert!(
            *expected == m.cmd(probe),
            "{probe:?} differs after AOF replay"
        );
    }
}

/// A master that goes
/// away in the middle of sending a full sync used to leave the replica with
/// no keys at all — and, with a master restarting in a loop, every replica
/// at once. The replica keeps what it has until a whole payload has arrived
/// and been read through.
#[test]
fn a_full_sync_cut_off_part_way_costs_the_replica_nothing() {
    // Plain, and compressed (`rdbcompression yes`, #879).
    for compression in ["no", "yes"] {
        full_sync_cut_off_part_way(compression);
    }
}

fn full_sync_cut_off_part_way(compression: &str) {
    let master = Server::start(&["--rdbcompression", compression]);
    let relay = Relay::to(master.port);
    let replica = Server::start(&[]);
    let (mut m, mut r) = (master.conn(), replica.conn());

    // A few megabytes on the master, so that there is a middle to cut in:
    // values that do not compress to nothing, so that the payload is
    // megabytes compressed too (#879).
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    for i in 0..15_000 {
        let value: String = (0..25)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                format!("{x:016x}")
            })
            .collect();
        assert!(m.cmd(&["SET", &format!("big:{i}"), &value]).ok());
    }
    // And a dataset of its own on the replica.
    for i in 0..500 {
        assert!(r.cmd(&["SET", &format!("mine:{i}"), "kept"]).ok());
    }

    // Every attempt is cut after 300 KiB of a payload of several megabytes.
    relay.cut_after(300 * 1024);
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &relay.port.to_string()])
            .ok()
    );
    // The master counts each full sync it starts; the replica retries
    // every second.
    wait_until("a few failed attempts", || m.stat("sync_full") >= 3);
    assert_eq!(r.info("replication", "master_link_status"), "down");
    assert_eq!(r.cmd(&["DBSIZE"]).i(), 500, "{}", replica.log());
    assert_eq!(r.cmd(&["GET", "mine:0"]).s(), "kept");
    assert!(
        !replica.log().contains("Dropped the"),
        "the local dataset was dropped for a payload that never arrived: {}",
        replica.log()
    );

    // When a whole payload does arrive, it replaces the old dataset.
    relay.cut_after(u64::MAX);
    wait_link_up(&mut r);
    assert_eq!(r.cmd(&["DBSIZE"]).i(), 15_000);
    assert_eq!(r.cmd(&["EXISTS", "mine:0"]).i(), 0);
    assert!(replica.log().contains("Dropped the 500 local keys"));
}

/// On SIGTERM the
/// process must not exit before its final snapshot is on disk. It did, when
/// connections were arriving: each one let an accept worker notice the
/// shutdown flag, and once they all had, `main` returned.
#[cfg(unix)]
/// A second engine started in a running one's data directory waits for the
/// first to exit before it reads anything there (#303). It used to load the
/// dump the first was about to replace and could then carry on the first
/// one's replication stream with the older data. Now what it loads is the
/// first one's final save, everything that was acknowledged.
#[test]
fn a_second_engine_in_the_same_directory_waits_for_the_first() {
    let mut first = Server::start(&["--aof"]);
    let mut c = first.conn();
    write_batch(&mut c, 0, 100);
    assert!(c.cmd(&["SAVE"]).ok());

    let port = free_port();
    let mut second = kividb(&first.dir, port, &["--aof".to_string()]);
    wait_until("the second engine to wait for the directory", || {
        first.log().contains("is in use by another process")
    });
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_err(),
        "the second engine started while the first had the directory:\n{}",
        first.log()
    );

    // Written after the second engine started: in neither the dump nor the
    // log it would have read then.
    write_batch(&mut c, 1, 100);
    let keys = c.cmd(&["DBSIZE"]).i();
    let counter = c.cmd(&["GET", "counter"]);
    drop(c);
    first.shutdown();

    let mut c = Conn::connect(port);
    assert_eq!(c.cmd(&["DBSIZE"]).i(), keys, "{}", first.log());
    assert_eq!(c.cmd(&["GET", "counter"]), counter);
    assert!(first.log().contains("The data directory is free"));
    drop(c);
    let _ = second.kill();
    let _ = second.wait();
}

#[test]
fn sigterm_waits_for_the_final_snapshot() {
    // The default I/O model, which on Linux is the one this was seen with.
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let log = std::fs::File::create(dir.join("server.log")).unwrap();
    let spawn = |dir: &Path, port: u16| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(dir)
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
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log.try_clone().unwrap())
            .spawn()
            .expect("could not start kividb")
    };
    let (mut child, mut c, port) = start_verified(|port| spawn(&dir, port), port);

    // Enough that writing it out takes a moment.
    let value = "v".repeat(200);
    let mut pipeline = Vec::new();
    let total = 300_000;
    for i in 0..total {
        let key = format!("k{i}");
        pipeline.extend_from_slice(
            format!(
                "*3\r\n$3\r\nSET\r\n${}\r\n{key}\r\n${}\r\n{value}\r\n",
                key.len(),
                value.len()
            )
            .as_bytes(),
        );
        if pipeline.len() > 1 << 20 || i == total - 1 {
            c.writer.write_all(&pipeline).unwrap();
            pipeline.clear();
        }
    }
    for _ in 0..total {
        assert!(c.read().ok());
    }
    assert_eq!(c.cmd(&["DBSIZE"]).i(), total as i64);

    // Connections keep arriving while it shuts down — as probes and
    // reconnecting clients do.
    let stop = Arc::new(AtomicBool::new(false));
    let knockers: Vec<_> = (0..8)
        .map(|_| {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
                        let _ = s.write_all(b"*1\r\n$4\r\nPING\r\n");
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));

    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
    }
    let status = child.wait().unwrap();
    stop.store(true, Ordering::Relaxed);
    for k in knockers {
        k.join().unwrap();
    }
    let output = std::fs::read_to_string(dir.join("server.log")).unwrap();
    assert!(status.success(), "{output}");
    assert!(
        output.contains("Snapshot saved") && output.contains("Goodbye"),
        "the process ended before its snapshot was written:\n{output}"
    );

    // And what it saved is everything, as the restarted server says.
    let (mut child, mut c, _) = start_verified(|port| spawn(&dir, port), port);
    assert_eq!(
        c.cmd(&["DBSIZE"]).i(),
        total as i64,
        "{}",
        std::fs::read_to_string(dir.join("server.log")).unwrap()
    );
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A replica stopped with SIGTERM while its master writes to it, keys
/// expiring among the writes, exits with its final save (#308). Its shutdown
/// closed the command gate and then waited for the lock its applier holds
/// while it runs a command of the stream; the applier, holding it, waited at
/// the closed gate. A third of such stops under load never ended.
#[cfg(unix)]
#[test]
fn a_replica_stopped_under_writes_exits_with_its_final_save() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let master = Server::start(&[]);
    let port = master.port.to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|w| {
            let (stop, port) = (Arc::clone(&stop), master.port);
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    // A pipeline of 50: keys that expire in 20 ms, counters
                    // and hashes.
                    let mut buf = Vec::new();
                    for _ in 0..50 {
                        n += 1;
                        let (key, cmd): (String, Vec<String>) = match n % 3 {
                            0 => (
                                format!("x:{w}:{n}"),
                                vec![
                                    "SET".into(),
                                    String::new(),
                                    "v".into(),
                                    "PX".into(),
                                    "20".into(),
                                ],
                            ),
                            1 => (
                                format!("c:{w}:{}", n % 100),
                                vec!["INCR".into(), String::new()],
                            ),
                            _ => (
                                format!("h:{w}:{}", n % 100),
                                vec!["HSET".into(), String::new(), format!("f{n}"), "v".into()],
                            ),
                        };
                        buf.extend_from_slice(format!("*{}\r\n", cmd.len()).as_bytes());
                        for (i, arg) in cmd.iter().enumerate() {
                            let arg = if i == 1 { &key } else { arg };
                            buf.extend_from_slice(
                                format!("${}\r\n{arg}\r\n", arg.len()).as_bytes(),
                            );
                        }
                    }
                    if c.writer.write_all(&buf).is_err() {
                        return;
                    }
                    for _ in 0..50 {
                        c.read();
                    }
                }
            })
        })
        .collect();

    for round in 0..5 {
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        drop(r);
        std::thread::sleep(Duration::from_millis(500));
        unsafe {
            libc::kill(replica.child.id() as libc::pid_t, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        while replica.child.try_wait().unwrap().is_none() {
            assert!(
                Instant::now() < deadline,
                "round {round}: the replica did not exit after SIGTERM:\n{}",
                replica.log()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let log = replica.log();
        assert!(
            log.to_lowercase().contains("writing final snapshot") && log.contains("Goodbye."),
            "round {round}: no final save:\n{log}"
        );
        assert!(replica.dir.join("dump.kdb.repl").exists(), "round {round}");
    }
    stop.store(true, Ordering::Relaxed);
    for w in writers {
        w.join().unwrap();
    }
}

/// A library loaded with `FUNCTION LOAD` is part of the dataset, which Redis
/// keeps in its RDB file and AOF. KiviDB's snapshot had no place for one, so
/// each save dropped every library: `SAVE` and a restart, `SHUTDOWN` with the
/// AOF on (the log is rebased onto the final snapshot), and a replica's full
/// sync (#70).
#[cfg(feature = "lua")]
#[test]
fn function_libraries_survive_a_restart_and_reach_a_replica_in_a_full_sync() {
    const LIBRARY: &str = "#!lua name=mylib\n\
        redis.register_function{function_name='seven', \
        callback=function() return 7 end, flags={'no-writes'}}";

    for aof in [false, true] {
        let mut server = Server::start(if aof { &["--aof"] } else { &[] });
        let mut c = server.conn();
        assert_eq!(c.cmd(&["FUNCTION", "LOAD", LIBRARY]).s(), "mylib");
        if !aof {
            assert!(c.cmd(&["SAVE"]).ok());
        }
        drop(c);
        server.shutdown();
        server.restart();
        let mut c = server.conn();
        assert_eq!(
            c.cmd(&["FCALL_RO", "seven", "0"]),
            V::Int(7),
            "aof={aof}: {}",
            server.log()
        );
        if !aof {
            // And from the same snapshot given as `--preload-file`.
            let file = format!("rdb:{}", server.dir.join("dump.kdb").display());
            let preloaded = Server::start(&["--preload-file", &file]);
            assert_eq!(
                preloaded.conn().cmd(&["FCALL_RO", "seven", "0"]),
                V::Int(7),
                "{}",
                preloaded.log()
            );
        }
    }

    // A replica's libraries are its master's after a full sync: the ones it
    // had are gone, and a master without any leaves it none, as in Redis.
    let master = Server::start(&[]);
    let mut m = master.conn();
    assert_eq!(m.cmd(&["FUNCTION", "LOAD", LIBRARY]).s(), "mylib");
    let replica = Server::start(&[]);
    let mut r = replica.conn();
    let own = "#!lua name=own\n\
        redis.register_function{function_name='eight', \
        callback=function() return 8 end, flags={'no-writes'}}";
    assert_eq!(r.cmd(&["FUNCTION", "LOAD", own]).s(), "own");
    let port = master.port.to_string();
    assert!(r.cmd(&["REPLICAOF", "127.0.0.1", &port]).ok());
    wait_link_up(&mut r);
    assert_eq!(
        r.cmd(&["FCALL_RO", "seven", "0"]),
        V::Int(7),
        "{}",
        replica.log()
    );
    assert!(matches!(r.cmd(&["FCALL_RO", "eight", "0"]), V::Err(_)));

    let bare = Server::start(&[]);
    let port = bare.port.to_string();
    assert!(r.cmd(&["REPLICAOF", "127.0.0.1", &port]).ok());
    wait_until("the full sync from a master without libraries", || {
        r.cmd(&["FUNCTION", "LIST"]).arr().is_empty()
    });
}

/// A Redis `dump.rdb` with function libraries: they are loaded at startup
/// and from `--preload-file`, and the functions run (#71). The file comes
/// from Redis 8.10.2: library `seven` with a read-only `seven`, and
/// `counter` with `incr_by_two` and a read-only `peek`.
#[cfg(feature = "lua")]
#[test]
fn function_libraries_load_from_a_redis_dump_rdb() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/redis-8.10-functions.rdb"
    );

    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::copy(fixture, dir.join("dump.rdb")).unwrap();
    let port = free_port();
    let server = Server {
        port,
        child: kividb(&dir, port, &[]),
        dir,
        args: Vec::new(),
        env: Vec::new(),
    };
    let mut c = server.conn();
    assert_eq!(
        c.cmd(&["FCALL_RO", "seven", "0"]),
        V::Int(7),
        "{}",
        server.log()
    );
    assert_eq!(c.cmd(&["FCALL", "incr_by_two", "1", "n"]), V::Int(2));
    assert_eq!(c.cmd(&["FCALL_RO", "peek", "1", "s"]).s(), "hello");

    let preload = format!("rdb:{fixture}");
    let preloaded = Server::start(&["--preload-file", &preload]);
    assert_eq!(
        preloaded.conn().cmd(&["FCALL_RO", "seven", "0"]),
        V::Int(7),
        "{}",
        preloaded.log()
    );
}

/// Send a command and do not wait for its reply.
fn send_only(c: &mut Conn, args: &[&str]) {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        buf.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
    }
    c.writer.write_all(&buf).unwrap();
}

/// Whether a reply comes to `c` within `wait`. Nothing is read.
fn replied_within(c: &mut Conn, wait: Duration) -> bool {
    c.reader
        .get_ref()
        .set_read_timeout(Some(wait.max(Duration::from_millis(1))))
        .unwrap();
    let replied = c
        .reader
        .fill_buf()
        .is_ok_and(|buffered| !buffered.is_empty());
    c.reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    replied
}

fn master_offset(c: &mut Conn) -> u64 {
    c.info("replication", "master_repl_offset").parse().unwrap()
}

/// A master started with `extra` and `env` (its test hooks), and a replica
/// that follows it, its link up.
fn master_and_replica(extra: &[&str], env: &[(&str, &str)]) -> (Server, Server) {
    let master = Server::start_with_env(extra, env);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    wait_link_up(&mut replica.conn());
    (master, replica)
}

/// A connection to `server` that is answered now. On the io_uring loop a
/// test hook that holds a command up holds its whole worker thread, and
/// with it every connection the worker has: a connection that answers a
/// `PING` at once is on another.
fn answered_conn(server: &Server) -> Conn {
    for _ in 0..40 {
        let mut c = server.conn();
        send_only(&mut c, &["PING"]);
        if replied_within(&mut c, Duration::from_millis(150)) {
            assert_eq!(c.read().s(), "PONG");
            return c;
        }
    }
    panic!("no connection was answered");
}

/// The replica's offset reaches `offset`.
fn wait_replica_at(replica: &Server, offset: u64) -> Conn {
    let mut r = replica.conn();
    wait_until("the replica to reach the offset", || {
        r.info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|applied| applied >= offset)
    });
    r
}

/// Writes held up on their way to the write gate while another client
/// pauses writes (#629). The first passed the pause check before the pause
/// was set, and the test hook holds it there for `stall_ms`
/// (`KIVIDB_TEST_PRE_GATE_DELAY_MS`, arguments beginning with `stalled:`).
/// `CLIENT PAUSE` answers at once — it does not wait for a write that has
/// not reached the gate — and once the write gets there it is held with the
/// others: not applied, not answered, and not in `master_repl_offset`, until
/// the pause ends. It used to be applied and answered during the pause,
/// after `CLIENT PAUSE` had replied and the offset had been read: a
/// switchover that promoted a replica at that offset lost it.
///
/// `before` is sent first, its replies read; then `writes`, in one go,
/// whose replies are read once the pause has ended (the last of them
/// `last`, if given). `key` is what the first of them sets to "1".
fn writes_on_their_way_are_held_by_a_pause_set_meanwhile(
    extra: &[&str],
    stall_ms: u64,
    before: &[&[&str]],
    writes: &[&[&str]],
    key: &str,
    last: Option<&str>,
) {
    let stall = stall_ms.to_string();
    let (master, replica) =
        master_and_replica(extra, &[("KIVIDB_TEST_PRE_GATE_DELAY_MS", stall.as_str())]);
    assert!(master.conn().cmd(&["SET", "first", "0"]).ok());
    let mut b = master.conn();
    for args in before {
        let reply = b.cmd(args);
        assert!(!matches!(reply, V::Err(_)), "{args:?}: {reply:?}");
    }
    let sent = Instant::now();
    let mut pipelined = Vec::new();
    for args in writes {
        pipelined.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
        for a in *args {
            pipelined.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
        }
    }
    b.writer.write_all(&pipelined).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let mut a = answered_conn(&master);
    assert!(
        sent.elapsed() < Duration::from_millis(stall_ms) - Duration::from_millis(500),
        "too late to pause before the write reaches the gate"
    );

    let pausing = Instant::now();
    assert!(a.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]).ok());
    assert!(
        pausing.elapsed() < Duration::from_millis(1000),
        "CLIENT PAUSE waited for a write that had not reached the gate ({:?})",
        pausing.elapsed()
    );
    let offset = master_offset(&mut a);
    assert_eq!(master_offset(&mut a), offset);
    // Past the end of the hold-up: the write has reached the gate.
    std::thread::sleep(Duration::from_millis(stall_ms).saturating_sub(sent.elapsed()));
    std::thread::sleep(Duration::from_millis(700));
    assert!(
        !replied_within(&mut b, Duration::ZERO),
        "{writes:?} was answered while writes were paused\n{}",
        master.log()
    );
    assert_eq!(a.cmd(&["GET", key]), V::Nil, "{writes:?} was applied");
    assert_eq!(
        master_offset(&mut a),
        offset,
        "something was written after CLIENT PAUSE had replied"
    );

    assert!(a.cmd(&["CLIENT", "UNPAUSE"]).ok());
    let replies: Vec<V> = writes.iter().map(|_| b.read()).collect();
    for reply in &replies {
        assert!(!matches!(reply, V::Err(_)), "{writes:?}: {replies:?}");
    }
    if let Some(last) = last {
        assert_eq!(
            replies.last().unwrap().s(),
            last,
            "out of order: {replies:?}"
        );
    }
    assert_eq!(a.cmd(&["GET", key]).s(), "1");
    let mut r = wait_replica_at(&replica, master_offset(&mut a));
    assert_eq!(r.cmd(&["GET", key]).s(), "1");
}

#[test]
fn a_write_on_its_way_when_clients_are_paused_is_held_until_the_pause_ends() {
    writes_on_their_way_are_held_by_a_pause_set_meanwhile(
        &[],
        1500,
        &[],
        &[&["SET", "stalled:k", "1"]],
        "stalled:k",
        None,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_write_on_its_way_when_clients_are_paused_is_held_until_the_pause_ends_on_io_uring() {
    writes_on_their_way_are_held_by_a_pause_set_meanwhile(
        &["--io-model", "uring"],
        3000,
        &[],
        &[&["SET", "stalled:k", "1"]],
        "stalled:k",
        None,
    );
}

/// What a client sent behind a held write waits behind it, and runs in its
/// order: the `GET` (which the pause does not hold) answers what the `SET`
/// wrote.
#[test]
fn a_command_pipelined_behind_a_held_write_runs_after_it() {
    writes_on_their_way_are_held_by_a_pause_set_meanwhile(
        &[],
        1500,
        &[],
        &[&["SET", "stalled:p", "1"], &["GET", "stalled:p"]],
        "stalled:p",
        Some("1"),
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_command_pipelined_behind_a_held_write_runs_after_it_on_io_uring() {
    writes_on_their_way_are_held_by_a_pause_set_meanwhile(
        &["--io-model", "uring"],
        3000,
        &[],
        &[&["SET", "stalled:p", "1"], &["GET", "stalled:p"]],
        "stalled:p",
        Some("1"),
    );
}

#[test]
fn a_transaction_on_its_way_when_clients_are_paused_is_held_until_the_pause_ends() {
    writes_on_their_way_are_held_by_a_pause_set_meanwhile(
        &[],
        1500,
        &[&["MULTI"], &["SET", "stalled:t", "1"]],
        &[&["EXEC"]],
        "stalled:t",
        None,
    );
}

#[cfg(feature = "lua")]
#[test]
fn a_script_on_its_way_when_clients_are_paused_is_held_until_the_pause_ends() {
    writes_on_their_way_are_held_by_a_pause_set_meanwhile(
        &[],
        1500,
        &[],
        &[&[
            "EVAL",
            "return redis.call('SET', KEYS[1], '1')",
            "1",
            "stalled:s",
        ]],
        "stalled:s",
        None,
    );
}

/// A write in the write gate when another client pauses writes (#629):
/// `CLIENT PAUSE` answers once it is done, and the offset read after that
/// covers it. The test hook holds the write in the gate, between being
/// encoded and being queued (`KIVIDB_TEST_BARE_WRITE_DELAY_MS`). The pause
/// used to be answered at once; the write was then queued and answered after
/// the offset had been read, and a replica promoted at that offset did not
/// have it.
fn client_pause_answers_once_the_writes_in_the_gate_are_done_with(extra: &[&str]) {
    let (master, replica) =
        master_and_replica(extra, &[("KIVIDB_TEST_BARE_WRITE_DELAY_MS", "1500")]);
    assert!(master.conn().cmd(&["SET", "first", "0"]).ok());
    let mut b = master.conn();
    let sent = Instant::now();
    send_only(&mut b, &["SET", "delayed:k", "1"]);
    std::thread::sleep(Duration::from_millis(200));
    let mut a = answered_conn(&master);

    assert!(a.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]).ok());
    assert!(
        sent.elapsed() >= Duration::from_millis(1400),
        "CLIENT PAUSE did not wait for the write in the gate ({:?})",
        sent.elapsed()
    );
    let offset = master_offset(&mut a);
    assert!(b.read().ok());
    assert_eq!(
        master_offset(&mut a),
        offset,
        "the write was queued after CLIENT PAUSE had replied"
    );
    let mut r = wait_replica_at(&replica, offset);
    assert_eq!(r.cmd(&["GET", "delayed:k"]).s(), "1", "{}", master.log());
    assert!(a.cmd(&["CLIENT", "UNPAUSE"]).ok());
}

#[test]
fn client_pause_answers_once_the_writes_in_the_gate_are_done() {
    client_pause_answers_once_the_writes_in_the_gate_are_done_with(&[]);
}

#[cfg(target_os = "linux")]
#[test]
fn client_pause_answers_once_the_writes_in_the_gate_are_done_on_io_uring() {
    client_pause_answers_once_the_writes_in_the_gate_are_done_with(&["--io-model", "uring"]);
}

/// A write still in the gate when `CLIENT PAUSE`'s time to wait for it runs
/// out (`KIVIDB_TEST_IN_FLIGHT_WAIT_MS` here; 5 seconds otherwise) fails the
/// pause: answered OK, the switchover would read an offset that the write,
/// acknowledged a moment later, is not in (#629). And the failed pause has
/// paused nothing: another client's write goes through at once.
#[test]
fn client_pause_fails_and_pauses_nothing_if_a_write_in_the_gate_takes_too_long() {
    let (master, _replica) = master_and_replica(
        &[],
        &[
            ("KIVIDB_TEST_BARE_WRITE_DELAY_MS", "1500"),
            ("KIVIDB_TEST_IN_FLIGHT_WAIT_MS", "300"),
        ],
    );
    assert!(master.conn().cmd(&["SET", "first", "0"]).ok());
    let mut b = master.conn();
    send_only(&mut b, &["SET", "delayed:k", "1"]);
    std::thread::sleep(Duration::from_millis(200));
    let mut a = answered_conn(&master);
    let reply = a.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]);
    assert!(
        matches!(&reply, V::Err(why) if why.contains("did not finish")),
        "{reply:?}"
    );
    let mut c = answered_conn(&master);
    send_only(&mut c, &["SET", "other", "1"]);
    assert!(
        replied_within(&mut c, Duration::from_millis(1000)),
        "a write was held by a CLIENT PAUSE that failed"
    );
    assert!(c.read().ok());
    assert!(b.read().ok());
}

/// `CLIENT PAUSE` inside a transaction answers at once: it does not wait
/// for its own transaction, which holds the gate. The commands after it in
/// the transaction run, and other clients' writes are held.
#[test]
fn client_pause_inside_a_transaction_does_not_wait_for_it() {
    let (master, _replica) = master_and_replica(&[], &[]);
    let mut c = master.conn();
    assert!(c.cmd(&["MULTI"]).ok());
    for args in [
        &["SET", "m1", "1"][..],
        &["CLIENT", "PAUSE", "30000", "WRITE"],
        &["SET", "m2", "1"],
    ] {
        assert_eq!(c.cmd(args).s(), "QUEUED", "{args:?}");
    }
    let started = Instant::now();
    let replies = c.cmd(&["EXEC"]);
    assert!(
        started.elapsed() < Duration::from_millis(1000),
        "EXEC waited {:?}",
        started.elapsed()
    );
    assert!(replies.arr().iter().all(V::ok), "{replies:?}");
    assert_eq!(c.cmd(&["GET", "m2"]).s(), "1");
    let mut d = master.conn();
    send_only(&mut d, &["SET", "m3", "1"]);
    assert!(
        !replied_within(&mut d, Duration::from_millis(500)),
        "a write went through the pause"
    );
    assert!(c.cmd(&["CLIENT", "UNPAUSE"]).ok());
    assert!(d.read().ok());
}

/// The keys of database `db`, sorted.
fn keys_of_db(c: &mut Conn, db: &str) -> Vec<String> {
    assert!(c.cmd(&["SELECT", db]).ok());
    let mut keys: Vec<String> = c
        .cmd(&["KEYS", "*"])
        .arr()
        .iter()
        .map(|key| key.s().to_string())
        .collect();
    keys.sort();
    keys
}

/// A database-0 write on its way when a client first selects another
/// database reaches the replica, and the AOF, in database 0 (#423).
///
/// Until a client leaves database 0, a write goes out with no `SELECT` of
/// its own. The first `SELECT 3` switches every write to carrying one, and
/// has to wait out the writes on their way first. It did not: its cut was
/// taken inside the write gate, where a cut is none, so its plain
/// `SELECT 3` went out ahead of the write, and the replica and a replay of
/// the AOF applied that write in database 3. The test hook holds the write
/// between being encoded and being queued.
fn a_write_on_its_way_at_the_first_select(extra: &[&str]) {
    let args: Vec<&str> = ["--aof"].iter().chain(extra).copied().collect();
    let mut master = Server::start_with_env(&args, &[("KIVIDB_TEST_BARE_WRITE_DELAY_MS", "1500")]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    let mut m = master.conn();
    assert!(m.cmd(&["SET", "first", "0"]).ok());

    let mut a = master.conn();
    let mut b = master.conn();
    let started = Instant::now();
    send_only(&mut b, &["SET", "delayed:j", "0"]);
    std::thread::sleep(Duration::from_millis(300));
    send_only(&mut a, &["SELECT", "3"]);
    assert!(b.read().ok());
    // It was the write held: the window was there.
    assert!(
        started.elapsed() >= Duration::from_millis(1000),
        "SET delayed:j was not held ({:?})",
        started.elapsed()
    );
    assert!(a.read().ok());
    assert!(a.cmd(&["SET", "k", "3"]).ok());
    assert!(b.cmd(&["SET", "j2", "0"]).ok());

    let offset: u64 = m.info("replication", "master_repl_offset").parse().unwrap();
    wait_until("the replica to catch up", || {
        r.info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|applied| applied >= offset)
    });
    let db0 = ["delayed:j", "first", "j2"].map(String::from).to_vec();
    assert_eq!(keys_of_db(&mut r, "3"), ["k"], "{}", replica.log());
    assert_eq!(keys_of_db(&mut r, "0"), db0);

    // From the AOF alone: every write on disk, then no final save.
    assert_eq!(b.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, a, b));
    master.kill();
    // An io_uring listener can outlive its process a moment.
    wait_until("the port to be let go", || port_is_free(master.port));
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    assert_eq!(keys_of_db(&mut m, "3"), ["k"], "{}", master.log());
    assert_eq!(keys_of_db(&mut m, "0"), db0);
}

#[test]
fn a_write_on_its_way_when_a_client_first_selects_another_database_stays_in_db_0() {
    a_write_on_its_way_at_the_first_select(&[]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_write_on_its_way_when_a_client_first_selects_another_database_stays_in_db_0_on_io_uring() {
    a_write_on_its_way_at_the_first_select(&["--io-model", "uring"]);
}

/// A key of another database evicted before any client has left database
/// 0 leaves the stream in database 0 (#423). Such a key is there by `MOVE`
/// (or `COPY ... DB`, `SWAPDB`, a dataset loaded) with no `SELECT` from any
/// client. Its `DEL` was sent as `SELECT 3` and `DEL`, with the stream then
/// taken to be in 3, so a database-0 write on its way went after it and was
/// applied in database 3. It goes in one piece that goes back to 0 now, as
/// the `DEL` of an expired key does.
#[test]
fn an_eviction_in_another_database_leaves_the_stream_in_db_0() {
    let mut master =
        Server::start_with_env(&["--aof"], &[("KIVIDB_TEST_BARE_WRITE_DELAY_MS", "3000")]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    let mut m = master.conn();
    // The only key that may be evicted, in database 3.
    assert!(m.cmd(&["SET", "k3", "v", "EX", "100000"]).ok());
    assert_eq!(m.cmd(&["MOVE", "k3", "3"]).i(), 1);
    assert!(m.cmd(&["SET", "first", "0"]).ok());
    assert!(
        m.cmd(&["CONFIG", "SET", "maxmemory-policy", "volatile-random"])
            .ok()
    );

    let mut b = master.conn();
    let started = Instant::now();
    send_only(&mut b, &["SET", "delayed:j", "0"]);
    std::thread::sleep(Duration::from_millis(300));
    assert!(m.cmd(&["CONFIG", "SET", "maxmemory", "1"]).ok());
    // The memory in use is looked at once a second at most.
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(m.cmd(&["EXISTS", "nosuch"]).i(), 0);
    assert!(m.cmd(&["CONFIG", "SET", "maxmemory", "0"]).ok());
    assert_eq!(m.stat("evicted_keys"), 1, "{}", master.log());
    assert!(b.read().ok());
    assert!(
        started.elapsed() >= Duration::from_millis(2000),
        "SET delayed:j was not held ({:?})",
        started.elapsed()
    );

    let offset: u64 = m.info("replication", "master_repl_offset").parse().unwrap();
    wait_until("the replica to catch up", || {
        r.info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|applied| applied >= offset)
    });
    let db0 = ["delayed:j", "first"].map(String::from).to_vec();
    assert_eq!(
        keys_of_db(&mut r, "3"),
        Vec::<String>::new(),
        "{}",
        replica.log()
    );
    assert_eq!(keys_of_db(&mut r, "0"), db0);

    assert_eq!(b.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, b));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    assert_eq!(
        keys_of_db(&mut m, "3"),
        Vec::<String>::new(),
        "{}",
        master.log()
    );
    assert_eq!(keys_of_db(&mut m, "0"), db0);
}

/// A script running beside others (`lua-parallel-scripts`) may not be the
/// first to select a database other than 0 (#423): the switch to writes
/// that carry their own `SELECT` needs a cut, which it cannot take there.
/// Once a client has made the switch, it may.
#[cfg(feature = "lua")]
#[test]
fn a_script_beside_others_may_not_be_the_first_to_leave_db_0() {
    let master = Server::start(&["--aof"]);
    let mut m = master.conn();
    let script = "if ARGV[1] == '1' then redis.call('SELECT', 3) end \
                  redis.call('SET', KEYS[1], ARGV[1]) return 1";
    // Seen to be quick, it runs beside other scripts from then on.
    for _ in 0..3 {
        assert_eq!(m.cmd(&["EVAL", script, "1", "{t}a", "0"]), V::Int(1));
    }
    let refused = m.cmd(&["EVAL", script, "1", "{t}a", "1"]);
    assert!(
        matches!(&refused, V::Err(e) if e.contains("lua-parallel-scripts")),
        "{refused:?}"
    );
    assert!(m.cmd(&["SELECT", "3"]).ok());
    assert!(m.cmd(&["SELECT", "0"]).ok());
    assert_eq!(m.cmd(&["EVAL", script, "1", "{t}a", "1"]), V::Int(1));
    assert!(m.cmd(&["SELECT", "3"]).ok());
    assert_eq!(m.cmd(&["GET", "{t}a"]), V::Str("1".into()));
}

/// Every key of databases 0 to 6, with its value: what a replica, or a
/// restarted master, must hold exactly as the master does.
#[cfg(feature = "lua")]
fn dataset_of_dbs(server: &Server) -> Vec<(String, String, String)> {
    let mut all = Vec::new();
    for db in 0..7 {
        let mut c = server.conn();
        for key in keys_of_db(&mut c, &db.to_string()) {
            let value = c.cmd(&["GET", &key]).s().to_string();
            all.push((db.to_string(), key, value));
        }
    }
    all
}

/// `dataset_of_dbs` for data that is not all strings: every key with its
/// type's contents. `GET` on a list answers `WRONGTYPE`, which compares
/// equal whatever the list holds.
#[cfg(feature = "lua")]
fn dataset_of_dbs_typed(server: &Server) -> Vec<(String, String, V)> {
    let mut all = Vec::new();
    for db in 0..7 {
        let mut c = server.conn();
        for key in keys_of_db(&mut c, &db.to_string()) {
            let kind = c.cmd(&["TYPE", &key]).s().to_string();
            let contents = match kind.as_str() {
                "string" => c.cmd(&["GET", &key]),
                "list" => c.cmd(&["LRANGE", &key, "0", "-1"]),
                other => panic!("dataset_of_dbs_typed: a {other} key {key}"),
            };
            all.push((db.to_string(), key, contents));
        }
    }
    all
}

/// A read-only script, a script that only selects a database, a client's
/// `SELECT` and `SCRIPT LOAD` / `SCRIPT FLUSH` send nothing to the replica
/// and the AOF, and the master's offset stays where it is, as in Redis
/// 8.10 (#705). Each used to add a `SELECT n` (46 bytes for two scripts)
/// or the `SCRIPT` command to the stream.
#[cfg(feature = "lua")]
#[test]
fn a_script_that_writes_nothing_and_script_load_do_not_move_the_offset() {
    let master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    // No PING of the replica to move the offset meanwhile.
    assert!(
        m.cmd(&["CONFIG", "SET", "repl-ping-replica-period", "3600"])
            .ok()
    );
    assert!(m.cmd(&["SET", "seen", "1"]).ok());
    let before = master_offset(&mut m);
    wait_replica_at(&replica, before);
    let aof = m.info("persistence", "aof_current_size");

    let read_with_select = "redis.call('SELECT', 1) return redis.call('GET', KEYS[1])";
    assert_eq!(m.cmd(&["EVAL_RO", read_with_select, "1", "seen"]), V::Nil);
    assert_eq!(m.cmd(&["EVAL_RO", read_with_select, "1", "seen"]), V::Nil);
    // Not declared read-only, but it writes nothing.
    assert_eq!(m.cmd(&["EVAL", read_with_select, "1", "seen"]), V::Nil);
    let sha = m.cmd(&["SCRIPT", "LOAD", "return 1"]).s().to_string();
    assert_eq!(m.cmd(&["EVALSHA_RO", &sha, "0"]), V::Int(1));
    assert!(m.cmd(&["SCRIPT", "FLUSH"]).ok());
    assert_eq!(m.cmd(&["SCRIPT", "EXISTS", &sha]), V::Arr(vec![V::Int(0)]));
    // A client's own SELECT; and the same in a transaction.
    assert!(m.cmd(&["SELECT", "3"]).ok());
    assert!(m.cmd(&["SELECT", "0"]).ok());
    assert!(m.cmd(&["MULTI"]).ok());
    m.cmd(&["SELECT", "2"]);
    m.cmd(&["SCRIPT", "LOAD", "return 2"]);
    m.cmd(&["EVAL_RO", read_with_select, "1", "seen"]);
    m.cmd(&["EXEC"]);
    assert!(m.cmd(&["SELECT", "0"]).ok());

    assert_eq!(master_offset(&mut m), before, "{}", master.log());
    assert_eq!(m.info("persistence", "aof_current_size"), aof);
    // The stream is as it was: a write goes on from the same place, and the
    // replica applies it in database 0.
    assert!(m.cmd(&["SET", "after", "1"]).ok());
    assert!(master_offset(&mut m) > before);
    wait_replica_at(&replica, master_offset(&mut m));
    assert_eq!(r.cmd(&["GET", "after"]), V::Str("1".into()));
    assert_eq!(dataset_of_dbs(&replica), dataset_of_dbs(&master));
    // SCRIPT LOAD did not reach the replica's script cache: its scripts are
    // its own, as in Redis.
    assert_eq!(r.cmd(&["SCRIPT", "EXISTS", &sha]), V::Arr(vec![V::Int(0)]));
}

/// Writes of a script in a database it selected, read-only tails and
/// selects that write nothing, and what a connection writes next in its own
/// database: the replica, a failed-over replica and the master restarted
/// from its AOF all end as the master is (#705). The script's `SELECT` is no
/// longer sent by itself: each write carries the one it needs.
#[cfg(feature = "lua")]
#[test]
fn scripts_writing_in_several_databases_replicate_and_replay_with_their_own_selects() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut m = master.conn();
    wait_link_up(&mut replica.conn());

    // Selects db 1, writes there, and ends with reads in other databases.
    let write_then_read_tail = "redis.call('SELECT', 1) redis.call('SET', KEYS[1], 'one') \
         redis.call('SELECT', 2) redis.call('GET', KEYS[1]) redis.call('SELECT', 0) \
         return redis.call('GET', KEYS[1])";
    // Selects other databases and writes nothing.
    let select_only = "redis.call('SELECT', 4) redis.call('GET', 'x') return 1";
    // Two databases written, a select that writes nothing between them.
    let two_writes = "redis.call('SELECT', 5) redis.call('SET', 'five', '5') \
         redis.call('SELECT', 6) redis.call('GET', 'five') redis.call('SELECT', 3) \
         redis.call('SET', 'three', '3') return 1";

    // From database 0 (the server has not left it before).
    assert!(m.cmd(&["SET", "zero", "0"]).ok());
    assert_eq!(
        m.cmd(&["EVAL", write_then_read_tail, "1", "a"]),
        V::Nil,
        "{}",
        master.log()
    );
    assert!(m.cmd(&["SET", "zero2", "0"]).ok());
    assert_eq!(m.cmd(&["EVAL", select_only, "0"]), V::Int(1));
    // The script's own database is not the connection's: this goes in 0.
    assert!(m.cmd(&["SET", "zero3", "0"]).ok());
    assert_eq!(m.cmd(&["EVAL", two_writes, "0"]), V::Int(1));
    assert!(m.cmd(&["SET", "zero4", "0"]).ok());

    // From a connection of its own in database 2, with the script in a
    // transaction.
    let mut c = master.conn();
    assert!(c.cmd(&["SELECT", "2"]).ok());
    assert_eq!(c.cmd(&["EVAL", select_only, "0"]), V::Int(1));
    assert!(c.cmd(&["SET", "two", "2"]).ok());
    assert!(c.cmd(&["MULTI"]).ok());
    c.cmd(&["EVAL", write_then_read_tail, "1", "b"]);
    c.cmd(&["SET", "two-in-multi", "2"]);
    c.cmd(&["EVAL", select_only, "0"]);
    c.cmd(&["SET", "two-in-multi2", "2"]);
    let exec = c.cmd(&["EXEC"]);
    assert_eq!(exec.arr().len(), 4, "{exec:?}");
    assert!(c.cmd(&["SET", "two-after", "2"]).ok());
    // And a script that only selects, then this connection writes on.
    assert_eq!(c.cmd(&["EVAL_RO", select_only, "0"]), V::Int(1));
    assert!(c.cmd(&["SET", "two-last", "2"]).ok());

    let mut other = master.conn();
    assert!(other.cmd(&["SET", "zero5", "0"]).ok());
    let at = master_offset(&mut m);
    wait_replica_at(&replica, at);

    let expected = dataset_of_dbs(&master);
    for key in [
        ("1", "a"),
        ("1", "b"),
        ("5", "five"),
        ("3", "three"),
        ("2", "two"),
        ("2", "two-in-multi"),
        ("2", "two-after"),
        ("2", "two-last"),
        ("0", "zero4"),
    ] {
        assert!(
            expected
                .iter()
                .any(|(db, k, _)| (db.as_str(), k.as_str()) == key),
            "{key:?} not on the master: {expected:?}"
        );
    }
    assert_eq!(dataset_of_dbs(&replica), expected, "{}", replica.log());

    // After a failover: the replica promoted holds the same, and goes on.
    assert!(replica.conn().cmd(&["REPLICAOF", "NO", "ONE"]).ok());
    assert_eq!(dataset_of_dbs(&replica), expected);
    let mut promoted = replica.conn();
    assert!(promoted.cmd(&["SELECT", "1"]).ok());
    assert!(promoted.cmd(&["SET", "after-failover", "1"]).ok());

    // From the AOF alone: every write on disk, then no final save.
    assert_eq!(other.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, c, other));
    master.kill();
    master.restart_master(&mut []);
    assert_eq!(dataset_of_dbs(&master), expected, "{}", master.log());
}

/// A `WATCH` + `MULTI` of plain `SET`s in database 2, run right after a
/// script that only `SELECT`s: the script sends nothing, so every write of
/// the transaction belongs to the database the connection has — checked
/// key by key on the replica, and on the master replayed from its AOF
/// (#831).
#[cfg(feature = "lua")]
#[test]
fn a_watch_multi_after_a_select_only_script_writes_in_its_own_db() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut m = master.conn();
    wait_link_up(&mut replica.conn());

    // A client of database 2, after a script that only selects database 5.
    let mut c = master.conn();
    assert!(c.cmd(&["SELECT", "2"]).ok());
    let select_only = "redis.call('SELECT', 5) redis.call('GET', 'x') return 1";
    assert_eq!(c.cmd(&["EVAL", select_only, "0"]), V::Int(1));
    assert!(c.cmd(&["WATCH", "watched"]).ok());
    assert!(c.cmd(&["MULTI"]).ok());
    c.cmd(&["SET", "watched", "1"]);
    c.cmd(&["SET", "sibling", "2"]);
    assert_eq!(c.cmd(&["EXEC"]).arr().len(), 2);
    assert!(c.cmd(&["SET", "after-exec", "3"]).ok());

    // A write of another connection still in database 0.
    let mut other = master.conn();
    assert!(other.cmd(&["SET", "zero", "0"]).ok());

    let at = master_offset(&mut m);
    wait_replica_at(&replica, at);
    let expected = dataset_of_dbs(&master);
    for key in ["watched", "sibling", "after-exec"] {
        assert!(
            expected
                .iter()
                .any(|(db, k, _)| (db.as_str(), k.as_str()) == ("2", key)),
            "{key} not in database 2 on the master: {expected:?}"
        );
    }
    assert_eq!(dataset_of_dbs(&replica), expected, "{}", replica.log());

    // From the AOF alone.
    assert_eq!(other.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, c, other));
    master.kill();
    master.restart_master(&mut []);
    assert_eq!(dataset_of_dbs(&master), expected, "{}", master.log());
}

/// A `BRPOP` blocked in database 2, woken by a push from another connection
/// whose last write was in database 0: the push that wakes it and the pop
/// it is answered with are writes of database 2 — checked key by key on the
/// replica, and on the master replayed from its AOF (#831).
#[cfg(feature = "lua")]
#[test]
fn a_blocked_pop_woken_across_databases_pops_in_its_own_db() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut m = master.conn();
    wait_link_up(&mut replica.conn());

    // The pusher's last write is in database 0, before any client has left
    // it: it goes out with no `SELECT`.
    let mut pusher = master.conn();
    assert!(pusher.cmd(&["SET", "zero", "0"]).ok());

    // A client of database 2 blocked on an empty list.
    let mut blocked = master.conn();
    assert!(blocked.cmd(&["SELECT", "2"]).ok());
    send_only(&mut blocked, &["BRPOP", "queue", "0"]);
    wait_until("the client to be blocked", || {
        m.info("clients", "blocked_clients") == "1"
    });

    // Its push writes in database 2, though the stream was left in 0.
    assert!(pusher.cmd(&["SELECT", "2"]).ok());
    assert_eq!(pusher.cmd(&["LPUSH", "queue", "job"]).i(), 1);
    assert_eq!(
        blocked.read(),
        V::Arr(vec![V::Str("queue".into()), V::Str("job".into())])
    );
    // The next element stays in the list.
    assert_eq!(pusher.cmd(&["LPUSH", "queue", "next"]).i(), 1);

    let at = master_offset(&mut m);
    wait_replica_at(&replica, at);
    let expected = dataset_of_dbs_typed(&master);
    assert_eq!(
        dataset_of_dbs_typed(&replica),
        expected,
        "{}",
        replica.log()
    );

    // From the AOF alone.
    assert_eq!(pusher.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, blocked, pusher));
    master.kill();
    master.restart_master(&mut []);
    assert_eq!(dataset_of_dbs_typed(&master), expected, "{}", master.log());
}

/// Writes made on a promoted replica after a script that only `SELECT`s: a
/// second replica continued from it — a partial resync, then the live
/// stream — must hold them in the databases they were made in, and the
/// promoted node replayed from its AOF must hold the same (#831).
#[cfg(feature = "lua")]
#[test]
fn writes_on_a_promoted_replica_after_a_select_only_script_reach_its_replica() {
    let mut master = Server::start(&[]);
    let master_port = master.port.to_string();
    let mut promoted = Server::start(&[
        "--replicaof",
        "127.0.0.1",
        &master_port,
        "--aof",
        "--repl-backlog-size",
        "16777216",
    ]);
    let follower = Server::start(&["--replicaof", "127.0.0.1", &master_port]);
    let (mut m, mut p, mut f) = (master.conn(), promoted.conn(), follower.conn());
    wait_link_up(&mut p);
    wait_link_up(&mut f);
    assert!(m.cmd(&["SET", "base", "0"]).ok());
    let at = master_offset(&mut m);
    wait_replica_at(&promoted, at);
    wait_replica_at(&follower, at);

    // Promoted, with a client of database 3 whose script only selects.
    assert!(p.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
    let mut c = promoted.conn();
    assert!(c.cmd(&["SELECT", "3"]).ok());
    let select_only = "redis.call('SELECT', 5) redis.call('GET', 'x') return 1";
    assert_eq!(c.cmd(&["EVAL", select_only, "0"]), V::Int(1));
    assert!(c.cmd(&["SET", "three", "3"]).ok());
    assert!(p.cmd(&["SET", "zero", "0"]).ok());

    // The second replica continues from the promoted node.
    assert!(
        f.cmd(&["REPLICAOF", "127.0.0.1", &promoted.port.to_string()])
            .ok()
    );
    wait_link_up(&mut f);
    let at: u64 = p.info("replication", "master_repl_offset").parse().unwrap();
    wait_until("the follower to catch the promoted node", || {
        f.info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|o| o >= at)
    });
    assert_eq!(p.stat("sync_partial_ok"), 1, "{}", promoted.log());
    assert_eq!(
        dataset_of_dbs(&follower),
        dataset_of_dbs(&promoted),
        "{}",
        follower.log()
    );

    // And the writes that follow, in either database.
    assert!(c.cmd(&["SET", "three-more", "4"]).ok());
    assert!(p.cmd(&["SET", "zero-more", "0"]).ok());
    let at: u64 = p.info("replication", "master_repl_offset").parse().unwrap();
    wait_until("the follower to take the later writes", || {
        f.info("replication", "slave_repl_offset")
            .parse::<u64>()
            .is_ok_and(|o| o >= at)
    });
    let expected = dataset_of_dbs(&promoted);
    assert_eq!(dataset_of_dbs(&follower), expected, "{}", follower.log());

    // The promoted node replayed from its AOF holds the same.
    assert_eq!(p.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i(), 1);
    drop((m, c, p, f));
    master.kill();
    promoted.kill();
    promoted.restart();
    assert_eq!(dataset_of_dbs(&promoted), expected, "{}", promoted.log());
}

/// Milliseconds since the Unix epoch, now.
fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// `state=` of the master's `slave0` line.
fn replica_state(master: &mut Conn) -> Option<String> {
    let info = master.cmd(&["INFO", "replication"]);
    let row = info
        .s()
        .lines()
        .find(|l| l.starts_with("slave0:"))?
        .to_string();
    row.split(',')
        .find_map(|kv| kv.strip_prefix("state="))
        .map(str::to_string)
}

/// A hash field's deadline that falls while a replica's full sync is under
/// way, the dataset cut before it and an `HINCRBY` of the field, made while
/// it lived, after the cut. The replica loaded the field's time as one that
/// had come and dropped the field, and the `HINCRBY` then made it again, `1`
/// with no deadline, for good, where the master's field went at its time
/// (300 of 300 of the issue's runs, #415). Now the load keeps the field,
/// past its time, the `HINCRBY` goes into it, and the master's `HDEL`
/// removes it.
#[test]
fn a_field_deadline_during_a_full_sync_leaves_the_replica_as_the_master() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    let value = "v".repeat(1000);
    for i in 0..20_000 {
        assert!(m.cmd(&["SET", &format!("base:{i}"), &value]).ok());
    }
    let keys = 50;
    let at = unix_ms_now() + 3_000;
    for i in 0..keys {
        let key = format!("h:{i}");
        assert_eq!(m.cmd(&["HSET", &key, "f", "5", "keep", "1"]).i(), 2);
        assert_eq!(
            m.cmd(&["HPEXPIREAT", &key, &at.to_string(), "FIELDS", "1", "f"]),
            V::Arr(vec![V::Int(1)])
        );
    }
    let relay = Relay::to(master.port);
    // The handshake goes through, and the dataset stops part-way.
    relay.pause_after(64 * 1024);
    let replica = Server::start(&["--replicaof", "127.0.0.1", &relay.port.to_string()]);
    // The dataset is cut and on its way: what follows is in the stream.
    wait_until("the master to send its dataset", || {
        replica_state(&mut m).as_deref() == Some("send_bulk")
    });
    for i in 0..keys {
        assert_eq!(m.cmd(&["HINCRBY", &format!("h:{i}"), "f", "1"]).i(), 6);
    }
    assert!(unix_ms_now() < at, "the increments came after the deadline");
    std::thread::sleep(Duration::from_millis(at - unix_ms_now() + 500));
    wait_until("the master to expire the fields", || {
        (0..keys).all(|i| m.cmd(&["HLEN", &format!("h:{i}")]).i() == 1)
    });
    relay.resume();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    for i in 0..keys {
        let key = format!("h:{i}");
        assert_eq!(
            r.cmd(&["HGETALL", &key]),
            V::Arr(vec![V::Str("keep".into()), V::Str("1".into())]),
            "{key} on the replica"
        );
        assert_eq!(r.cmd(&["HLEN", &key]).i(), 1, "{key}");
    }
}

// ── Role changes and CLIENT KILL of replication links (#591, #595) ───────────

/// The I/O models a test is run on: io_uring is Linux's.
fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    }
}

/// Send a command without reading its reply.
fn send(conn: &mut Conn, args: &[&str]) {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        buf.extend_from_slice(a.as_bytes());
        buf.extend_from_slice(b"\r\n");
    }
    conn.writer.write_all(&buf).unwrap();
}

/// Whether the server has closed the connection: nothing more to read.
fn closed(conn: &mut Conn) -> bool {
    let mut rest = String::new();
    match conn.reader.read_line(&mut rest) {
        Ok(0) => true,
        Ok(_) => panic!("read {rest:?} where the connection should have closed"),
        Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
    }
}

/// The one line of `CLIENT LIST TYPE <kind>`, and a field of it.
fn client_line(conn: &mut Conn, kind: &str) -> String {
    let list = conn.cmd(&["CLIENT", "LIST", "TYPE", kind]);
    let lines: Vec<&str> = list.s().lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 1, "CLIENT LIST TYPE {kind}: {lines:?}");
    lines[0].to_string()
}

fn field<'a>(line: &'a str, name: &str) -> &'a str {
    line.split(' ')
        .find_map(|kv| kv.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("no {name} in {line}"))
}

const ROLE_CHANGED: &str =
    "UNBLOCKED force unblock from blocking operation, instance state changed (master -> replica?)";

/// A master that becomes a replica ends every client blocked in a command
/// with Redis's `-UNBLOCKED` error, and closes its connection, as Redis's
/// `disconnectAllBlockedClients` does (#591). They used to stay blocked,
/// woken only by what the new master wrote.
#[test]
fn blocked_clients_are_ended_when_a_master_becomes_a_replica() {
    for io in io_models() {
        let other = Server::start(&[]);
        let node = Server::start(&["--io-model", io]);
        let mut admin = node.conn();
        assert_eq!(admin.cmd(&["XADD", "s", "1-1", "f", "v"]).s(), "1-1");
        assert!(admin.cmd(&["XGROUP", "CREATE", "s", "g", "$"]).ok());
        let blocking: &[&[&str]] = &[
            &["BLPOP", "l1", "0"],
            &["BRPOP", "l2", "0"],
            &["BLMOVE", "l3", "dst", "LEFT", "RIGHT", "0"],
            &["BRPOPLPUSH", "l4", "dst", "0"],
            &["BLMPOP", "0", "1", "l5", "LEFT"],
            &["BZPOPMIN", "z1", "0"],
            &["BZPOPMAX", "z2", "0"],
            &["BZMPOP", "0", "1", "z3", "MIN"],
            &["XREAD", "BLOCK", "0", "STREAMS", "s", "$"],
            &[
                "XREADGROUP",
                "GROUP",
                "g",
                "c",
                "BLOCK",
                "0",
                "STREAMS",
                "s",
                ">",
            ],
            // With a timeout too: ended all the same.
            &["BLPOP", "l6", "100"],
            // `WAIT` is ended by the sweep and by its own look at the role:
            // once, with one reply (`closed` fails on a second).
            &["WAIT", "1", "0"],
        ];
        let mut clients = Vec::new();
        for args in blocking {
            let mut conn = node.conn();
            send(&mut conn, args);
            clients.push((args, conn));
        }
        let n = blocking.len().to_string();
        wait_until("every client to block", || {
            admin.info("clients", "blocked_clients") == n
        });
        // One that is not blocked is not touched.
        let mut idle = node.conn();
        assert_eq!(idle.cmd(&["PING"]).s(), "PONG");

        assert!(
            admin
                .cmd(&["REPLICAOF", "127.0.0.1", &other.port.to_string()])
                .ok()
        );
        for (args, mut conn) in clients {
            assert_eq!(conn.read(), V::Err(ROLE_CHANGED.into()), "{args:?} on {io}");
            assert!(closed(&mut conn), "{args:?} on {io}: still connected");
        }
        assert_eq!(idle.cmd(&["PING"]).s(), "PONG");
        assert_eq!(admin.info("clients", "blocked_clients"), "0", "{io}");
        // As a replica, it follows its new master.
        let mut o = other.conn();
        assert!(o.cmd(&["SET", "after", "1"]).ok());
        wait_link_up(&mut admin);
        wait_until("the new master's write", || {
            admin.cmd(&["GET", "after"]) == V::Str("1".into())
        });
    }
}

/// `CLIENT KILL` (by `ID`, `ADDR` or `TYPE`) ends a replica's link on
/// either I/O model, and the replica comes back by partial resync with the
/// master's data, nothing lost or repeated, also with writes going on as it
/// is killed (the stream cut in the middle of a write). The link is listed
/// with `S`, and the replica's link to its master with `M` and no ACL user
/// (#595). On the tokio loop the kill used to be answered 1 and do nothing;
/// and neither loop listed the links as Redis does, so `TYPE replica` and
/// `TYPE master` found none. `connected_clients` counts the master link on
/// the replica, and not the replica's link on the master, as in Redis.
#[test]
fn client_kill_ends_replication_links_and_the_replica_continues() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let replica = Server::start(&[
            "--io-model",
            io,
            "--replicaof",
            "127.0.0.1",
            &master.port.to_string(),
        ]);
        let (mut m, mut r) = (master.conn(), replica.conn());
        write_batch(&mut m, 0, 50);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1, "{io}");

        let line = client_line(&mut r, "master");
        assert_eq!(field(&line, "flags"), "M", "{io}: {line}");
        assert_eq!(field(&line, "user"), "(superuser)", "{io}: {line}");
        wait_until("the master to count only its one client", || {
            m.info("clients", "connected_clients") == "1"
        });
        wait_until("the replica to count its client and its master", || {
            r.info("clients", "connected_clients") == "2"
        });

        // Writes in flight through every kill below.
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let (stop, port) = (Arc::clone(&stop), master.port);
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut n = 0u64;
                while !stop.load(Ordering::SeqCst) {
                    assert!(c.cmd(&["INCR", "inflight"]).i() > 0);
                    let item = n.to_string();
                    assert!(c.cmd(&["RPUSH", "inflight-list", &item]).i() > 0);
                    n += 1;
                }
                n
            })
        };

        let mut resyncs = 0;
        for (round, how) in ["ID", "ADDR", "TYPE replica", "TYPE slave"]
            .into_iter()
            .enumerate()
        {
            let line = client_line(&mut m, "replica");
            assert_eq!(field(&line, "flags"), "S", "{io}: {line}");
            let (id, addr) = (
                field(&line, "id").to_string(),
                field(&line, "addr").to_string(),
            );
            let killed = match how {
                "ID" => m.cmd(&["CLIENT", "KILL", "ID", &id]),
                "ADDR" => m.cmd(&["CLIENT", "KILL", "ADDR", &addr]),
                _ => {
                    let kind = how.split(' ').nth(1).unwrap();
                    m.cmd(&["CLIENT", "KILL", "TYPE", kind])
                }
            };
            assert_eq!(killed, V::Int(1), "{io}: CLIENT KILL {how}");
            write_batch(&mut m, round + 1, 40);
            resyncs += 1;
            wait_until("the replica to resume by partial resync", || {
                m.stat("sync_partial_ok") == resyncs
            });
            wait_link_up(&mut r);
            assert_same_dataset(&mut m, &mut r);
            assert_eq!(
                m.info("replication", "connected_slaves"),
                "1",
                "{io}: CLIENT KILL {how}"
            );
        }

        // The replica's side: its link to the master, killed there.
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        write_batch(&mut m, 9, 40);
        resyncs += 1;
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == resyncs
        });
        wait_link_up(&mut r);

        stop.store(true, Ordering::SeqCst);
        let written = writer.join().unwrap();
        assert!(written > 0, "{io}");
        assert_same_dataset(&mut m, &mut r);
        for probe in [
            &["GET", "inflight"][..],
            &["LLEN", "inflight-list"],
            &["LRANGE", "inflight-list", "0", "-1"],
        ] {
            assert_eq!(m.cmd(probe), r.cmd(probe), "{io}: {probe:?}");
        }
        assert_eq!(m.cmd(&["GET", "inflight"]), V::Str(written.to_string()));
        assert_eq!(m.stat("sync_full"), 1, "{io}: no dataset was sent again");
        assert_eq!(m.stat("sync_partial_err"), 0, "{io}");
    }
}

/// A command that parks just as the node becomes a replica — after the
/// sweep has looked for blocked clients, before it is listed as one — is
/// ended as the sweep would have ended it: by the count of role changes for
/// `XREAD BLOCK`, which a replica may run, and also by the role itself for
/// `BLPOP`, which it refuses (#591). The test build holds every park, on
/// `KIVIDB_TEST_PARK_DELAY_MS`, for the change to land in between.
#[test]
fn a_command_that_parks_as_the_role_changes_is_ended() {
    for io in io_models() {
        let other = Server::start(&[]);
        let node = Server::start_with_env(
            &["--io-model", io],
            &[("KIVIDB_TEST_PARK_DELAY_MS", "1500")],
        );
        let mut admin = node.conn();
        assert_eq!(admin.cmd(&["XADD", "s", "1-1", "f", "v"]).s(), "1-1");
        let mut clients = Vec::new();
        for args in [
            &["XREAD", "BLOCK", "0", "STREAMS", "s", "$"][..],
            &["BLPOP", "l", "0"],
        ] {
            let mut conn = node.conn();
            send(&mut conn, args);
            clients.push((args, conn));
        }
        // Parked, and held before they are listed as blocked.
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(admin.info("clients", "blocked_clients"), "0", "{io}");
        assert!(
            admin
                .cmd(&["REPLICAOF", "127.0.0.1", &other.port.to_string()])
                .ok()
        );
        for (args, mut conn) in clients {
            assert_eq!(conn.read(), V::Err(ROLE_CHANGED.into()), "{args:?} on {io}");
            assert!(closed(&mut conn), "{args:?} on {io}: still connected");
        }
    }
}

/// `WAITAOF` waiting for its write to be synced is ended by a role change,
/// as every blocked client is (#591). A failpoint holds the sync, as a slow
/// disk would.
#[test]
fn waitaof_is_ended_when_a_master_becomes_a_replica() {
    for io in io_models() {
        let other = Server::start(&[]);
        let node = Server::start_with_env(
            &["--io-model", io, "--aof"],
            &[("KIVIDB_TEST_FAILPOINTS", "fsync")],
        );
        let mut admin = node.conn();
        assert!(admin.cmd(&["SET", "k", "v"]).ok());
        let mut waiting = node.conn();
        send(&mut waiting, &["WAITAOF", "1", "0", "0"]);
        let held = node.dir.join("failpoint.fsync.1");
        wait_until("the sync to be held", || held.exists());
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            admin
                .cmd(&["REPLICAOF", "127.0.0.1", &other.port.to_string()])
                .ok()
        );
        assert_eq!(waiting.read(), V::Err(ROLE_CHANGED.into()), "{io}");
        assert!(closed(&mut waiting), "{io}: still connected");
        // Let every held sync go.
        for entry in std::fs::read_dir(&node.dir).unwrap().flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("failpoint.")
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// A client held by `CLIENT PAUSE` is not blocked, and a role change leaves
/// it be, as Redis leaves it: once the pause ends its command runs, on the
/// replica the node now is, and it stays connected.
#[test]
fn a_client_held_by_a_pause_is_left_alone_on_a_role_change() {
    for io in io_models() {
        let other = Server::start(&[]);
        let node = Server::start(&["--io-model", io]);
        let mut admin = node.conn();
        assert!(admin.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]).ok());
        let mut held = node.conn();
        send(&mut held, &["SET", "k", "v"]);
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            admin
                .cmd(&["REPLICAOF", "127.0.0.1", &other.port.to_string()])
                .ok()
        );
        assert!(admin.cmd(&["CLIENT", "UNPAUSE"]).ok());
        match held.read() {
            V::Err(e) => assert!(e.starts_with("READONLY"), "{io}: {e}"),
            other => panic!("{io}: {other:?}"),
        }
        assert_eq!(held.cmd(&["PING"]).s(), "PONG", "{io}");
    }
}

/// A node made a replica and then a master again while its blocked client's
/// command was still to leave the line takes nothing for that client: the
/// client is told of the role change, and every element stays. Writes were
/// paused throughout, which held the command until the node was a master
/// again; it used to look once more as if its time had run out, and take
/// an element whose reply was never sent.
#[test]
fn a_role_change_and_back_loses_no_element() {
    for io in io_models() {
        let other = Server::start(&[]);
        let mut o = other.conn();
        assert_eq!(o.cmd(&["RPUSH", "k", "a", "b"]).i(), 2);
        let node = Server::start(&["--io-model", io]);
        let mut admin = node.conn();
        let mut blocked = node.conn();
        send(&mut blocked, &["BLPOP", "k", "0"]);
        wait_until("the client to block", || {
            admin.info("clients", "blocked_clients") == "1"
        });
        assert!(admin.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]).ok());
        assert!(
            admin
                .cmd(&["REPLICAOF", "127.0.0.1", &other.port.to_string()])
                .ok()
        );
        wait_link_up(&mut admin);
        wait_until("the new master's list", || {
            admin.cmd(&["LLEN", "k"]) == V::Int(2)
        });
        assert!(admin.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
        assert!(admin.cmd(&["CLIENT", "UNPAUSE"]).ok());
        assert_eq!(blocked.read(), V::Err(ROLE_CHANGED.into()), "{io}");
        assert!(closed(&mut blocked), "{io}: still connected");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            admin.cmd(&["LRANGE", "k", "0", "-1"]),
            V::Arr(vec![V::Str("a".into()), V::Str("b".into())]),
            "{io}"
        );
    }
}

/// With `--io-model tokio`, a `SAVE` blocks its own client and no other:
/// another client is answered while it runs. It ran on a runtime worker
/// without handing its place over, and with one worker nothing else was
/// read until it was done (#605).
///
/// (`CONFIG SET maxmemory` below what is in use goes off the runtime the
/// same way, but it cannot be watched from another client: every command
/// sent while memory use is over the limit evicts keys itself first, as in
/// Redis.)
#[test]
fn save_leaves_other_clients_answered() {
    let dir = tempfile::tempdir().unwrap().keep();
    let port = free_port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(&dir)
        .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
        .args(["--io-model", "tokio", "--threads", "1"])
        .args(["--enable-debug-command", "yes"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut c = Conn::connect(port);
    let mut other = Conn::connect(port);
    assert_eq!(other.cmd(&["PING"]).s(), "PONG");
    // 1.5M keys, but in 15 commands: with one worker thread on a machine
    // busy with other tests, one POPULATE of all of them has outlasted the
    // client's 30 s read timeout, though the server was making progress.
    // Each of these has a timeout of its own.
    for chunk in 0..15 {
        let prefix = format!("k{chunk}");
        assert!(
            c.cmd(&["DEBUG", "POPULATE", "100000", &prefix, "32"]).ok(),
            "populating {prefix}"
        );
    }
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 1_500_000);

    // Sent, not waited for; then the other client's PING, timed.
    let sent = Instant::now();
    c.writer.write_all(b"*1\r\n$4\r\nSAVE\r\n").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let pinging = Instant::now();
    assert_eq!(other.cmd(&["PING"]).s(), "PONG");
    let ping = pinging.elapsed();
    let reply = c.read();
    let took = sent.elapsed();
    assert!(reply.ok(), "SAVE: {reply:?}");
    assert!(
        took > Duration::from_millis(300),
        "SAVE took {took:?}: too little to tell"
    );
    assert!(
        ping < took / 2,
        "a PING waited {ping:?} for SAVE ({took:?})"
    );
    let _ = child.kill();
    let _ = child.wait();
    // The snapshot of 1.5M keys is some 100 MB: not left in /tmp.
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Time series labels keep their order (#612) ───────────────────────────────

/// Label names in an order that is neither sorted nor the order of any hash.
const LABEL_NAMES: [&str; 8] = ["zeta", "alpha", "mid", "beta", "omega", "delta", "c", "b"];

/// Series `ts:<round>:<i>`, each with several labels in an order of its own,
/// made by each of the commands that can set labels. Returns the key and the
/// labels as they were given.
fn write_series(c: &mut Conn, round: usize, count: usize) -> Vec<(String, Vec<String>)> {
    (0..count)
        .map(|i| {
            let key = format!("ts:{round}:{i}");
            let mut given: Vec<String> = LABEL_NAMES
                .iter()
                .enumerate()
                .flat_map(|(j, name)| [name.to_string(), format!("v{}", (i + j) % 5)])
                .collect();
            given.rotate_left(2 * (i % LABEL_NAMES.len()));
            let mut args: Vec<&str> = match i % 5 {
                0 => vec!["TS.CREATE", &key, "LABELS"],
                1 => vec!["TS.ADD", &key, "5", "1", "LABELS"],
                2 => vec!["TS.INCRBY", &key, "3", "LABELS"],
                3 => vec!["TS.DECRBY", &key, "3", "LABELS"],
                _ => vec!["TS.CREATE", &key, "LABELS", "old", "1"],
            };
            if i % 5 == 4 {
                assert!(c.cmd(&args).ok());
                args = vec!["TS.ALTER", &key, "LABELS"];
            }
            args.extend(given.iter().map(String::as_str));
            let reply = c.cmd(&args);
            assert!(!matches!(reply, V::Err(_)), "{args:?}: {reply:?}");
            (key.clone(), given)
        })
        .collect()
}

/// The labels `TS.INFO` gives, flat, in the order given.
fn info_labels(c: &mut Conn, key: &str) -> Vec<String> {
    let info = c.cmd(&["TS.INFO", key]);
    let info = info.arr();
    let at = info
        .iter()
        .position(|v| matches!(v, V::Str(s) if s == "labels"))
        .unwrap_or_else(|| panic!("no labels in TS.INFO {key}: {info:?}"));
    info[at + 1]
        .arr()
        .iter()
        .flat_map(|pair| pair.arr().iter().map(|v| v.s().to_string()))
        .collect()
}

fn digest_of(c: &mut Conn, key: &str) -> String {
    c.cmd(&["DEBUG", "DIGEST-VALUE", key]).arr()[0]
        .s()
        .to_string()
}

/// `node` has every series with its labels in the order given, and (with
/// `want_digests`) the digests `want_digests` holds.
fn assert_labels(
    c: &mut Conn,
    series: &[(String, Vec<String>)],
    digests: Option<&[String]>,
    what: &str,
) {
    for (n, (key, given)) in series.iter().enumerate() {
        assert_eq!(&info_labels(c, key), given, "{what}: {key}");
        if let Some(digests) = digests {
            assert_eq!(&digest_of(c, key), &digests[n], "{what}: {key} digest");
        }
    }
}

/// A replica holds a series' labels in the order they were given: after a
/// full sync, and for the series it is sent live, by every command that can
/// set them; and after a restart from its snapshot.
#[test]
fn a_replica_keeps_the_order_of_a_series_labels() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    let before = write_series(&mut m, 0, 40);
    assert_labels(&mut m, &before, None, "master");
    let before_digests: Vec<String> = before.iter().map(|(k, _)| digest_of(&mut m, k)).collect();

    // Full sync.
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_labels(&mut r, &before, Some(&before_digests), "after a full sync");

    // Live: as the commands run.
    let live = write_series(&mut m, 1, 40);
    assert_same_dataset(&mut m, &mut r);
    let live_digests: Vec<String> = live.iter().map(|(k, _)| digest_of(&mut m, k)).collect();
    assert_labels(&mut r, &live, Some(&live_digests), "live");

    // Restart from the snapshot.
    drop(r);
    replica.shutdown();
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    let all: Vec<_> = before.iter().chain(&live).cloned().collect();
    let all_digests: Vec<String> = before_digests
        .iter()
        .chain(&live_digests)
        .cloned()
        .collect();
    assert_labels(&mut r, &all, Some(&all_digests), "replica after a restart");
}

/// A server restarted from its snapshot, and one started from its append-only
/// file, hold a series' labels in the order they were given.
#[test]
fn a_restart_keeps_the_order_of_a_series_labels() {
    // From a snapshot.
    let mut server = Server::start(&[]);
    let mut c = server.conn();
    let series = write_series(&mut c, 0, 40);
    let digests: Vec<String> = series.iter().map(|(k, _)| digest_of(&mut c, k)).collect();
    drop(c);
    server.shutdown();
    assert!(server.dir.join("dump.kdb").exists());
    server.restart();
    let mut c = server.conn();
    assert_labels(&mut c, &series, Some(&digests), "snapshot");
    drop(c);
    server.kill();

    // From the AOF alone: killed, with no snapshot to read.
    let mut server = Server::start(&["--aof"]);
    let mut c = server.conn();
    let series = write_series(&mut c, 0, 40);
    let digests: Vec<String> = series.iter().map(|(k, _)| digest_of(&mut c, k)).collect();
    // Written to the file before the process is killed.
    assert!(c.cmd(&["WAITAOF", "1", "0", "5000"]).arr()[0].i() >= 1);
    drop(c);
    server.kill();
    let _ = std::fs::remove_file(server.dir.join("dump.kdb"));
    server.restart();
    let mut c = server.conn();
    assert_labels(&mut c, &series, Some(&digests), "AOF replay");

    // After an AOF rewrite, which writes the series out as commands or a
    // snapshot, and a restart.
    assert!(!matches!(c.cmd(&["BGREWRITEAOF"]), V::Err(_)));
    wait_until("the rewrite to finish", || {
        !c.info("persistence", "aof_rewrite_in_progress").eq("1")
    });
    std::thread::sleep(Duration::from_millis(500));
    drop(c);
    server.kill();
    server.restart();
    let mut c = server.conn();
    assert_labels(&mut c, &series, Some(&digests), "AOF rewrite");
    drop(c);
    server.kill();
}

/// `MIGRATE` carries a series' labels in the order they were given.
#[test]
fn migrate_keeps_the_order_of_a_series_labels() {
    let from = Server::start(&[]);
    let to = Server::start(&[]);
    let (mut f, mut t) = (from.conn(), to.conn());
    let series = write_series(&mut f, 0, 40);
    let digests: Vec<String> = series.iter().map(|(k, _)| digest_of(&mut f, k)).collect();
    let to_port = to.port.to_string();
    for (key, _) in &series {
        let reply = f.cmd(&["MIGRATE", "127.0.0.1", &to_port, key, "0", "5000"]);
        assert!(reply.ok(), "MIGRATE {key}: {reply:?}");
    }
    assert_labels(&mut t, &series, Some(&digests), "after MIGRATE");
}

// ── Entries `XNACK` released (#856) ──────────────────────────────────────────

/// A stream `key` with three entries, all delivered to a consumer and two of
/// them released by `XNACK`: pending entries that are no one's.
fn stream_with_released_entries(c: &mut Conn, key: &str) {
    assert!(c.cmd(&["XGROUP", "CREATE", key, "g", "$", "MKSTREAM"]).ok());
    for id in ["1-1", "2-1", "3-1"] {
        assert_eq!(c.cmd(&["XADD", key, id, "f", "v"]).s(), id);
    }
    assert_eq!(
        c.cmd(&["XREADGROUP", "GROUP", "g", "c1", "STREAMS", key, ">"])
            .arr()
            .len(),
        1
    );
    assert_eq!(
        c.cmd(&["XNACK", key, "g", "FAIL", "IDS", "2", "1-1", "2-1"])
            .i(),
        2
    );
}

/// What a client sees of the pending entries: the same everywhere, but for
/// the idle time of a delivered one, which is each node's own clock.
fn pending_of(c: &mut Conn, key: &str) -> Vec<(String, String, i64)> {
    c.cmd(&["XPENDING", key, "g", "-", "+", "10"])
        .arr()
        .iter()
        .map(|row| {
            let row = row.arr();
            (row[0].s().to_string(), row[1].s().to_string(), row[3].i())
        })
        .collect()
}

/// `XNACK` is propagated as the command, and each node that applies it gives
/// a released entry a mark of its own for the time it was delivered, from a
/// counter of its process. The dataset's digest held the mark, so a master and
/// its replica had two digests for one dataset, and a master that was killed
/// and started from its append-only file (which applies the `XNACK` again)
/// differed from the replica it had: the replica could not be continued, and
/// was sent everything (#856). Nothing was lost; the sync was not needed.
#[test]
fn entries_xnack_released_do_not_make_a_master_and_its_replica_differ() {
    let mut master = Server::start(&["--aof"]);
    let port = master.port.to_string();
    let mut m = master.conn();
    // An XNACK before the replica is there: this process's counter is ahead
    // of the replica's when it applies the next one.
    stream_with_released_entries(&mut m, "warm");
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--aof"]);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    // Applied from the stream, as it is made.
    stream_with_released_entries(&mut m, "s");
    assert_same_dataset(&mut m, &mut r);
    for key in ["warm", "s"] {
        assert_eq!(digest_of(&mut m, key), digest_of(&mut r, key), "{key}");
        assert_eq!(pending_of(&mut m, key), pending_of(&mut r, key), "{key}");
    }
    let digests = [digest_of(&mut m, "warm"), digest_of(&mut m, "s")];

    // The master killed and started from its AOF: the XNACKs are applied
    // again, by a new process. Same dataset, same digests, and the replica
    // that holds it is continued, not sent it again.
    drop((m, r));
    std::thread::sleep(Duration::from_millis(1500));
    master.kill();
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    for (key, digest) in ["warm", "s"].into_iter().zip(&digests) {
        assert_eq!(&digest_of(&mut m, key), digest, "{key} after replay");
        assert_eq!(&digest_of(&mut r, key), digest, "{key} on the replica");
    }
    write_batch(&mut m, 0, 5);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(
        m.stat("sync_full"),
        0,
        "{}
{}",
        master.log(),
        replica.log()
    );
    assert_eq!(m.stat("sync_partial_ok"), 1);

    // A replica that is sent the dataset holds the same: it loads the marks
    // the snapshot has, which are not its own.
    let late = Server::start(&["--replicaof", "127.0.0.1", &master.port.to_string()]);
    let mut l = late.conn();
    wait_link_up(&mut l);
    assert_same_dataset(&mut m, &mut l);
    for (key, digest) in ["warm", "s"].into_iter().zip(&digests) {
        assert_eq!(&digest_of(&mut l, key), digest, "{key} after a full sync");
    }
}

/// An entry that is released and one a consumer holds are two things,
/// whatever the time: the digest still tells them apart (a replica that held
/// the wrong one would be continued with the wrong data).
#[test]
fn a_released_entry_and_a_delivered_one_digest_apart() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    stream_with_released_entries(&mut c, "b");
    // Claiming a released entry makes it a consumer's.
    let before = digest_of(&mut c, "b");
    assert_eq!(
        c.cmd(&["XCLAIM", "b", "g", "c2", "0", "1-1"]).arr().len(),
        1
    );
    assert_ne!(digest_of(&mut c, "b"), before);
}

// ── The stream under a mixed load from every worker (#894) ───────────────────

const MIXED_KEYS: usize = 48;
const MIXED_COUNTERS: usize = 8;

/// One writer of [`mixed_writes_reach_replicas_as_they_took_effect`]: a
/// connection that sends, 32 at a time, writes drawn by `seed` over keys
/// every writer shares: `SET`, `INCR`, `APPEND`, `LPUSH`, `DEL`, `EXPIRE`
/// (far enough out that nothing expires in the test), transactions, and,
/// with `scripts`, scripts of keys with a hash tag and without. `cnt:<n>`
/// keys are only ever incremented: what it returns is how many increments
/// of each were answered.
fn mixed_writer(
    port: u16,
    seed: u64,
    scripts: bool,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<u64>> {
    use rand::{Rng, SeedableRng};
    const SCRIPT: &str = "redis.call('APPEND', KEYS[1], ARGV[1]) \
                          redis.call('LPUSH', KEYS[2], ARGV[1]) \
                          return redis.call('INCR', KEYS[3])";
    std::thread::spawn(move || {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut c = Conn::connect(port);
        let mut acked = vec![0u64; MIXED_COUNTERS];
        let mut n = 0u64;
        while !stop.load(Ordering::Relaxed) {
            // Each command, and the counter its answer adds to, if any.
            let mut batch: Vec<(Vec<String>, Option<usize>)> = Vec::new();
            for _ in 0..32 {
                n += 1;
                let item = format!("{seed}-{n}");
                let k = rng.gen_range(0..MIXED_KEYS);
                let any = match rng.gen_range(0..4) {
                    0 => format!("s:{k}"),
                    1 => format!("l:{k}"),
                    2 => format!("n:{k}"),
                    _ => format!("{{t{}}}:s", k % 4),
                };
                let mut one = |args: &[&str], counter: Option<usize>| {
                    batch.push((args.iter().map(|a| a.to_string()).collect(), counter));
                };
                match rng.gen_range(0..100) {
                    0..=19 => one(&["SET", &format!("s:{k}"), &item], None),
                    20..=34 => one(&["INCR", &format!("n:{k}")], None),
                    35..=49 => one(&["APPEND", &format!("s:{k}"), &item], None),
                    50..=64 => one(&["LPUSH", &format!("l:{k}"), &item], None),
                    65..=69 => one(&["DEL", &any], None),
                    70..=74 => {
                        let secs = (100_000 + rng.gen_range(0..100_000)).to_string();
                        one(&["EXPIRE", &any, &secs], None)
                    }
                    75..=84 => {
                        let counter = rng.gen_range(0..MIXED_COUNTERS);
                        one(&["INCR", &format!("cnt:{counter}")], Some(counter))
                    }
                    85..=92 => {
                        // A transaction: its increment of a counter counts
                        // once its EXEC is answered with the results.
                        let counter = rng.gen_range(0..MIXED_COUNTERS);
                        let other = rng.gen_range(0..MIXED_KEYS);
                        one(&["MULTI"], None);
                        one(&["APPEND", &format!("s:{k}"), &item], None);
                        one(&["LPUSH", &format!("l:{other}"), &item], None);
                        one(&["INCR", &format!("cnt:{counter}")], None);
                        one(&["EXEC"], Some(counter));
                    }
                    _ if scripts => {
                        let tag = if rng.gen_bool(0.5) {
                            format!("{{t{}}}:", k % 4)
                        } else {
                            String::new()
                        };
                        let (s, l, i) = (
                            format!("{tag}s:{k}"),
                            format!("{tag}l:{k}"),
                            format!("{tag}n:{k}"),
                        );
                        one(&["EVAL", SCRIPT, "3", &s, &l, &i, &item], None)
                    }
                    _ => one(&["SET", &format!("s:{k}"), &item], None),
                }
            }
            let mut buf = Vec::new();
            for (args, _) in &batch {
                buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
                for a in args {
                    buf.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
                }
            }
            if c.writer.write_all(&buf).is_err() {
                break;
            }
            for (_, counter) in &batch {
                match c.read() {
                    V::Int(_) => {
                        if let Some(counter) = counter {
                            acked[*counter] += 1;
                        }
                    }
                    V::Arr(results) => {
                        if let Some(counter) = counter {
                            assert!(
                                matches!(results.last(), Some(V::Int(_))),
                                "a transaction's INCR failed: {results:?}"
                            );
                            acked[*counter] += 1;
                        }
                    }
                    // A key of one kind written as another (an APPEND to
                    // a key a script made a list, say): an answer like any
                    // other, and no write.
                    V::Err(e) => assert!(e.starts_with("WRONGTYPE"), "{e}"),
                    V::Str(_) | V::Nil => {}
                }
            }
        }
        acked
    })
}

/// Every key the master has, with its value digest, type and expiry time,
/// the same on the replica, which has no key more; and each `cnt:<n>` at
/// exactly the increments answered, on both.
fn assert_same_keys(master: &mut Conn, replica: &mut Conn, acked: &[u64], what: &str) {
    assert_same_dataset(master, replica);
    let mut keys: Vec<String> = master
        .cmd(&["KEYS", "*"])
        .arr()
        .iter()
        .map(|k| k.s().to_string())
        .collect();
    keys.sort();
    for key in &keys {
        for probe in [
            &["DEBUG", "DIGEST-VALUE", key][..],
            &["PEXPIRETIME", key],
            &["TYPE", key],
        ] {
            assert_eq!(master.cmd(probe), replica.cmd(probe), "{what}: {probe:?}");
        }
    }
    for (n, count) in acked.iter().enumerate() {
        let key = format!("cnt:{n}");
        for (side, c) in [("master", &mut *master), ("replica", &mut *replica)] {
            let held = match c.cmd(&["GET", &key]) {
                V::Nil => 0,
                v => v.s().parse::<u64>().unwrap(),
            };
            assert_eq!(held, *count, "{what}: {key} on the {side}");
        }
    }
}

/// Clients on every worker writing overlapping keys at full speed, in
/// commands, transactions and scripts: the stream a replica reads must be
/// the order the writes took effect in, whatever moment it attaches at.
/// Each round: a replica whose link is cut and continued (a partial resync)
/// at a random moment of the load, and another attached (a full sync) or
/// let go of at another; and every fifth, with the writers stopped, the
/// master shut down and started again, and its replica continued. After
/// each, every key the same on the master and its replicas, and the
/// counters at the increments answered. Draws are seeded by the round; how
/// they fall against the server's threads is not. `KIVIDB_TEST_ROUNDS` sets
/// the rounds (#894: 100 on a D8s_v5).
fn mixed_writes_reach_replicas_as_they_took_effect(model: &str) {
    use rand::{Rng, SeedableRng};
    let io = ["--io-model", model];
    let mut master = Server::start(&[&io[..], &["--repl-backlog-size", "268435456"]].concat());
    let scripts = !matches!(master.conn().cmd(&["EVAL", "return 1", "0"]), V::Err(_));
    let relay = Relay::to(master.port);
    let relayed = relay.port.to_string();
    let follower = Server::start(&[&io[..], &["--replicaof", "127.0.0.1", &relayed]].concat());
    let mut f = follower.conn();
    wait_link_up(&mut f);
    let mut late: Option<Server> = None;
    let mut acked = vec![0u64; MIXED_COUNTERS];
    for round in 0..rounds(4) {
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x894 + round as u64);
        let stop = Arc::new(AtomicBool::new(false));
        let writers: Vec<_> = (0..6u64)
            .map(|w| {
                let seed = ((round as u64) << 8) | w;
                mixed_writer(master.port, seed, scripts, Arc::clone(&stop))
            })
            .collect();
        std::thread::sleep(Duration::from_millis(rng.gen_range(20..200)));
        relay.cut();
        std::thread::sleep(Duration::from_millis(rng.gen_range(0..100)));
        relay.restore();
        std::thread::sleep(Duration::from_millis(rng.gen_range(0..200)));
        match late.take() {
            Some(gone) => drop(gone),
            None => {
                let port = master.port.to_string();
                late = Some(Server::start(
                    &[&io[..], &["--replicaof", "127.0.0.1", &port]].concat(),
                ));
            }
        }
        std::thread::sleep(Duration::from_millis(rng.gen_range(50..300)));
        stop.store(true, Ordering::Relaxed);
        for w in writers {
            for (total, n) in acked.iter_mut().zip(w.join().unwrap()) {
                *total += n;
            }
        }
        assert!(
            acked.iter().sum::<u64>() > 0,
            "round {round}: nothing answered"
        );
        let mut m = master.conn();
        wait_link_up(&mut f);
        assert_same_keys(&mut m, &mut f, &acked, &format!("round {round}, continued"));
        if let Some(late) = &late {
            let mut l = late.conn();
            wait_link_up(&mut l);
            assert_same_keys(&mut m, &mut l, &acked, &format!("round {round}, attached"));
        }
        if round % 5 == 4 {
            drop(late.take());
            drop(m);
            master.shutdown();
            if master.restart() {
                relay.retarget(master.port);
            }
            relay.cut();
            relay.restore();
            wait_link_up(&mut f);
            let mut m = master.conn();
            assert_same_keys(&mut m, &mut f, &acked, &format!("round {round}, restarted"));
        }
    }
    assert_eq!(
        master.conn().stat("sync_partial_err"),
        0,
        "a continuation was refused:\n{}",
        master.log()
    );
}

#[test]
fn mixed_writes_reach_replicas_as_they_took_effect_on_tokio() {
    mixed_writes_reach_replicas_as_they_took_effect("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn mixed_writes_reach_replicas_as_they_took_effect_on_io_uring() {
    mixed_writes_reach_replicas_as_they_took_effect("uring");
}

/// Every key, with its type, value digest and expiry time.
fn every_key(c: &mut Conn) -> Vec<(String, V, V, V)> {
    let mut keys: Vec<String> = c
        .cmd(&["KEYS", "*"])
        .arr()
        .iter()
        .map(|k| k.s().to_string())
        .collect();
    keys.sort();
    keys.into_iter()
        .map(|k| {
            let t = c.cmd(&["TYPE", &k]);
            let d = c.cmd(&["DEBUG", "DIGEST-VALUE", &k]);
            let e = c.cmd(&["PEXPIRETIME", &k]);
            (k, t, d, e)
        })
        .collect()
}

/// A master with the AOF on that keeps its backlog (restarted from its own
/// data) under the mixed load of every worker, killed once its writers have
/// stopped and the AOF has been flushed: it comes back holding exactly what
/// it held, and the counters at the increments answered (#894: the writes
/// for the stream and the AOF's records are made at one place).
fn an_aof_master_keeping_its_backlog_reloads_what_it_held(model: &str) {
    let mut master = Server::start(&["--io-model", model, "--aof"]);
    write_batch(&mut master.conn(), 0, 20);
    master.shutdown();
    master.restart();
    assert_eq!(
        master.conn().info("replication", "repl_backlog_active"),
        "1"
    );
    let scripts = !matches!(master.conn().cmd(&["EVAL", "return 1", "0"]), V::Err(_));
    let mut acked = [0u64; MIXED_COUNTERS];
    for round in 0..rounds(2) {
        let stop = Arc::new(AtomicBool::new(false));
        let writers: Vec<_> = (0..6u64)
            .map(|w| {
                mixed_writer(
                    master.port,
                    ((round as u64) << 8) | w,
                    scripts,
                    Arc::clone(&stop),
                )
            })
            .collect();
        std::thread::sleep(Duration::from_millis(800));
        stop.store(true, Ordering::Relaxed);
        for w in writers {
            for (total, n) in acked.iter_mut().zip(w.join().unwrap()) {
                *total += n;
            }
        }
        let before = every_key(&mut master.conn());
        assert!(before.len() > 50, "{}", before.len());
        // appendfsync everysec: a second and a half for the last of it.
        std::thread::sleep(Duration::from_millis(1500));
        master.kill();
        master.restart();
        let mut m = master.conn();
        assert!(
            before == every_key(&mut m),
            "round {round}: the reload differs"
        );
        for (n, count) in acked.iter().enumerate() {
            let held = match m.cmd(&["GET", &format!("cnt:{n}")]) {
                V::Nil => 0,
                v => v.s().parse::<u64>().unwrap(),
            };
            assert_eq!(held, *count, "round {round}: cnt:{n}");
        }
    }
}

#[test]
fn an_aof_master_keeping_its_backlog_reloads_what_it_held_on_tokio() {
    an_aof_master_keeping_its_backlog_reloads_what_it_held("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn an_aof_master_keeping_its_backlog_reloads_what_it_held_on_io_uring() {
    an_aof_master_keeping_its_backlog_reloads_what_it_held("uring");
}

/// Every key of databases 0 and 1 with what `DEBUG DIGEST-VALUE` and
/// `PEXPIRETIME` say of it.
#[cfg(feature = "lua")]
fn key_digests(c: &mut Conn) -> Vec<(usize, String, String, i64)> {
    let mut out = Vec::new();
    for db in [0usize, 1] {
        assert!(c.cmd(&["SELECT", &db.to_string()]).ok());
        let mut keys = Vec::new();
        let mut cursor = "0".to_string();
        loop {
            let reply = c.cmd(&["SCAN", &cursor, "COUNT", "1000"]);
            let parts = reply.arr();
            cursor = parts[0].s().to_string();
            keys.extend(parts[1].arr().iter().map(|k| k.s().to_string()));
            if cursor == "0" {
                break;
            }
        }
        keys.sort();
        for key in keys {
            let digest = c.cmd(&["DEBUG", "DIGEST-VALUE", &key]).arr()[0]
                .s()
                .to_string();
            let at = c.cmd(&["PEXPIRETIME", &key]).i();
            out.push((db, key, digest, at));
        }
    }
    assert!(c.cmd(&["SELECT", "0"]).ok());
    out
}

/// A script's writes with nothing reading the stream but the backlog kept
/// for a replica that is away: no AOF, no replica attached (#901: a write
/// that nothing reads only counts its feeds, and the kept backlog must
/// still be one of the readers). The replica comes back by a partial
/// resync, and holds what the master holds, key by key.
#[cfg(feature = "lua")]
#[test]
fn script_writes_with_only_the_backlog_to_read_them_are_resumed_by_a_partial_resync() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io, "--repl-backlog-size", "67108864"]);
        let relay = Relay::to(master.port);
        let replica = Server::start(&[
            "--io-model",
            io,
            "--replicaof",
            "127.0.0.1",
            &relay.port.to_string(),
        ]);
        let (mut m, mut r) = (master.conn(), replica.conn());
        write_batch(&mut m, 0, 10);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);

        relay.cut();
        wait_link_down(&mut r);
        wait_until("the master to see the replica go", || {
            m.info("replication", "connected_slaves") == "0"
        });
        assert_eq!(m.info("replication", "repl_backlog_active"), "1");
        assert_eq!(m.info("persistence", "aof_enabled"), "0");

        let scripts = [
            // Plain writes, a TTL and an increment of a float.
            "redis.call('incrby', KEYS[1], ARGV[1]) \
             redis.call('set', KEYS[1] .. ':s', ARGV[2], 'EX', 1000) \
             redis.call('pexpire', KEYS[1] .. ':s', 500000) \
             return redis.call('incrbyfloat', KEYS[1] .. ':f', '0.5')",
            // A sorted-set window, as Tyk's limiter keeps it.
            "redis.call('zadd', KEYS[1] .. ':z', ARGV[1], ARGV[2]) \
             redis.call('zremrangebyscore', KEYS[1] .. ':z', '-inf', ARGV[1] - 100) \
             redis.call('expire', KEYS[1] .. ':z', 600) \
             return redis.call('zcard', KEYS[1] .. ':z')",
            // Random members and stream IDs, sent as what they did.
            "redis.call('sadd', KEYS[1] .. ':set', ARGV[1], ARGV[2], 'm') \
             redis.call('spop', KEYS[1] .. ':set') \
             return redis.call('xadd', KEYS[1] .. ':x', '*', 'v', ARGV[1])",
            // Another database.
            "redis.call('select', 1) redis.call('hset', KEYS[1], 'f', ARGV[1]) \
             redis.call('select', 0) return 1",
            // Fails half-way: what it wrote before the error stays (a
            // tagged one is refused the key outside its tag, a plain one
            // the increment of text).
            "redis.call('set', KEYS[1] .. ':half', ARGV[1]) \
             return redis.call('incr', 'half-text')",
        ];
        assert!(m.cmd(&["SET", "half-text", "x"]).ok());
        for i in 0..3000usize {
            let script = scripts[i % scripts.len()];
            let key = if i % 3 == 0 {
                format!("{{t{}}}k{}", i % 7, i % 50)
            } else {
                format!("k{}", i % 50)
            };
            let (a1, a2) = (format!("{}", i % 997), format!("v{}", i % 13));
            let args = ["EVAL", script, "1", &key, &a1, &a2];
            if i % 10 == 0 {
                assert!(m.cmd(&["MULTI"]).ok());
                assert_eq!(m.cmd(&args), V::Str("QUEUED".into()));
                assert!(matches!(m.cmd(&["EXEC"]), V::Arr(_)));
            } else {
                let reply = m.cmd(&args);
                if i % scripts.len() == 4 {
                    assert!(matches!(reply, V::Err(_)), "{reply:?}");
                } else {
                    assert!(!matches!(reply, V::Err(_)), "{script}: {reply:?}");
                }
            }
        }

        relay.restore();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1, "{io}: no dataset was sent again");
        assert_eq!(m.stat("sync_partial_ok"), 1, "{io}");
        let (on_master, on_replica) = (key_digests(&mut m), key_digests(&mut r));
        assert!(on_master.len() > 100, "{}", on_master.len());
        assert_eq!(on_master, on_replica, "{io}");
    }
}

// ── The fast path under every kind of load (#950) ────────────────────────────

const FAST_KEYS: usize = 48;
const FAST_COUNTERS: usize = 8;

/// What a [`fast_writer`] does besides the plain writes.
#[derive(Clone, Copy, Default)]
struct FastLoad {
    /// `x:<k>` keys with a time to live of 1 to 30 ms, which expire during
    /// the load.
    short_ttls: bool,
    /// Now and then a value over 64 KiB and over 256 KiB (the bounds of the
    /// hub's runs and of the runs it kept, #950).
    large: bool,
    /// `e:<k>` keys of 300 KB with a long time to live, for an evicting
    /// policy; `-OOM` (and the `-EXECABORT` of a transaction that had one)
    /// taken as a write refused.
    evicting: bool,
}

/// A command of a [`fast_writer`]'s batch, and the counter its answer
/// changes, by how much.
type FastCommand = (Vec<String>, Option<(usize, i64)>);

/// One writer of the fast-path tests: a connection that sends, 32 at a
/// time, writes drawn by `seed` over keys every writer shares: every
/// command the replication stream takes as the client sent it (`SET`,
/// `INCR`, `DECR`, `INCRBY`, `DECRBY`, `APPEND`, `MSET`, `HSET`, `LPUSH`,
/// `RPUSH`, `SADD`, `ZADD`), and `DEL`, `EXPIRE`, `LTRIM` and transactions
/// beside them. Once `switch` is set, it goes from database 0 to 1 and back
/// at each batch, while the others write on. `cnt:<n>` keys are only ever
/// counted up and down: what it returns is the sum of the answered changes
/// of each, database 0's first.
fn fast_writer(
    port: u16,
    seed: u64,
    load: FastLoad,
    switch: Option<Arc<AtomicBool>>,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<i64>> {
    use rand::{Rng, SeedableRng};
    std::thread::spawn(move || {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut c = Conn::connect(port);
        let mut acked = vec![0i64; 2 * FAST_COUNTERS];
        let mut db = 0usize;
        let mut n = 0u64;
        let owned = |args: &[&str]| -> Vec<String> { args.iter().map(|a| a.to_string()).collect() };
        while !stop.load(Ordering::Relaxed) {
            let mut batch: Vec<FastCommand> = Vec::new();
            if switch.as_ref().is_some_and(|s| s.load(Ordering::Relaxed)) {
                db = 1 - db;
                batch.push((owned(&["SELECT", &db.to_string()]), None));
            }
            for _ in 0..32 {
                n += 1;
                let item = format!("{seed}-{n}");
                let k = rng.gen_range(0..FAST_KEYS);
                let any = match rng.gen_range(0..4) {
                    0 => format!("s:{k}"),
                    1 => format!("l:{k}"),
                    2 => format!("n:{k}"),
                    _ => format!("h:{k}"),
                };
                let counter = rng.gen_range(0..FAST_COUNTERS);
                let cnt = format!("cnt:{counter}");
                let at = db * FAST_COUNTERS + counter;
                let by = rng.gen_range(1..100i64);
                let large = |rng: &mut rand::rngs::StdRng| {
                    let size = [70_000, 300_000][rng.gen_range(0..2)];
                    format!("{item}:{}", "v".repeat(size))
                };
                let roll = rng.gen_range(0..1000);
                match roll {
                    0..=119 => batch.push((owned(&["SET", &format!("s:{k}"), &item]), None)),
                    120..=169 => batch.push((owned(&["INCR", &format!("n:{k}")]), None)),
                    170..=209 => batch.push((owned(&["DECR", &format!("n:{k}")]), None)),
                    210..=249 => {
                        batch.push((owned(&["INCRBY", &format!("n:{k}"), &by.to_string()]), None))
                    }
                    250..=289 => {
                        batch.push((owned(&["DECRBY", &format!("n:{k}"), &by.to_string()]), None))
                    }
                    290..=369 => batch.push((owned(&["APPEND", &format!("s:{k}"), &item]), None)),
                    370..=419 => {
                        let other = format!("s:{}", rng.gen_range(0..FAST_KEYS));
                        batch.push((
                            owned(&["MSET", &format!("s:{k}"), &item, &other, &item]),
                            None,
                        ))
                    }
                    420..=479 => {
                        let field = format!("f{}", by % 8);
                        batch.push((owned(&["HSET", &format!("h:{k}"), &field, &item]), None))
                    }
                    480..=529 => batch.push((owned(&["LPUSH", &format!("l:{k}"), &item]), None)),
                    530..=579 => batch.push((owned(&["RPUSH", &format!("l:{k}"), &item]), None)),
                    580..=629 => batch.push((owned(&["SADD", &format!("set:{k}"), &item]), None)),
                    630..=679 => batch.push((
                        owned(&["ZADD", &format!("z:{k}"), &by.to_string(), &item]),
                        None,
                    )),
                    680..=699 => {
                        batch.push((owned(&["LTRIM", &format!("l:{k}"), "0", "99"]), None))
                    }
                    700..=719 => batch.push((owned(&["DEL", &any]), None)),
                    720..=739 => {
                        let secs = (100_000 + rng.gen_range(0..100_000)).to_string();
                        batch.push((owned(&["EXPIRE", &any, &secs]), None))
                    }
                    740..=789 => batch.push((owned(&["INCR", &cnt]), Some((at, 1)))),
                    790..=819 => batch.push((owned(&["DECR", &cnt]), Some((at, -1)))),
                    820..=849 => {
                        batch.push((owned(&["INCRBY", &cnt, &by.to_string()]), Some((at, by))))
                    }
                    850..=869 => {
                        batch.push((owned(&["DECRBY", &cnt, &by.to_string()]), Some((at, -by))))
                    }
                    870..=909 => {
                        // A transaction: its change of a counter counts once
                        // its EXEC is answered with the results.
                        let other = rng.gen_range(0..FAST_KEYS);
                        batch.push((owned(&["MULTI"]), None));
                        batch.push((owned(&["APPEND", &format!("s:{k}"), &item]), None));
                        batch.push((owned(&["RPUSH", &format!("l:{other}"), &item]), None));
                        batch.push((owned(&["INCRBY", &cnt, &by.to_string()]), None));
                        batch.push((owned(&["EXEC"]), Some((at, by))));
                    }
                    910..=959 if load.short_ttls => {
                        let ms = rng.gen_range(1..30).to_string();
                        batch.push((owned(&["SET", &format!("x:{k}"), &item]), None));
                        batch.push((owned(&["PEXPIRE", &format!("x:{k}"), &ms]), None));
                    }
                    960..=962 if load.large => {
                        let value = large(&mut rng);
                        match rng.gen_range(0..3) {
                            0 => batch.push((owned(&["SET", &format!("s:{k}"), &value]), None)),
                            1 => batch
                                .push((owned(&["HSET", &format!("h:{k}"), "big", &value]), None)),
                            _ => {
                                let list = format!("bl:{}", k % 4);
                                batch.push((owned(&["RPUSH", &list, &value]), None));
                                batch.push((owned(&["LTRIM", &list, "-4", "-1"]), None));
                            }
                        }
                    }
                    980..=999 if load.evicting => {
                        let value = format!("{item}:{}", "e".repeat(300_000));
                        let key = format!("e:{k}");
                        batch.push((owned(&["SET", &key, &value]), None));
                        batch.push((owned(&["EXPIRE", &key, "100000"]), None));
                    }
                    _ => batch.push((owned(&["SET", &format!("s:{k}"), &item]), None)),
                }
            }
            let mut buf = Vec::new();
            for (args, _) in &batch {
                buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
                for a in args {
                    buf.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
                }
            }
            if c.writer.write_all(&buf).is_err() {
                break;
            }
            for (args, counter) in &batch {
                match c.read() {
                    V::Int(_) => {
                        if let Some((at, by)) = counter {
                            acked[*at] += by;
                        }
                    }
                    V::Arr(results) => {
                        if let Some((at, by)) = counter {
                            match results.last() {
                                Some(V::Int(_)) => acked[*at] += by,
                                // Refused, each of its commands, over
                                // `maxmemory`: none of them wrote.
                                Some(V::Err(e)) if load.evicting && e.starts_with("OOM") => {}
                                _ => panic!("a transaction's INCRBY failed: {results:?}"),
                            }
                        }
                    }
                    V::Err(e) => assert!(
                        e.starts_with("WRONGTYPE")
                            || (load.evicting
                                && (e.starts_with("OOM") || e.starts_with("EXECABORT"))),
                        "{args:?}: {e}"
                    ),
                    V::Str(_) | V::Nil => {}
                }
            }
        }
        acked
    })
}

/// `SET w:<n>` and `WAIT 1` on the master, over and over until `stop`: each
/// time `WAIT` says the replica has it, the replica is asked for it at once,
/// and has to have it. Returns how many were asked.
fn wait_checker(master: u16, replica: u16, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<u64> {
    std::thread::spawn(move || {
        let mut m = Conn::connect(master);
        let mut r = Conn::connect(replica);
        let mut checked = 0;
        let mut n = 0u64;
        while !stop.load(Ordering::Relaxed) {
            n += 1;
            let key = format!("w:{n}");
            let value = n.to_string();
            match m.cmd(&["SET", &key, &value]) {
                // Over `maxmemory`, with nothing to evict.
                V::Err(e) if e.starts_with("OOM") => continue,
                reply => assert!(reply.ok(), "{reply:?}"),
            }
            match m.cmd(&["WAIT", "1", "5000"]) {
                V::Int(1) => {
                    assert_eq!(
                        r.cmd(&["GET", &key]),
                        V::Str(value),
                        "WAIT answered 1 for {key}, and the replica does not have it"
                    );
                    checked += 1;
                }
                V::Int(0) => {}
                other => panic!("WAIT: {other:?}"),
            }
        }
        checked
    })
}

/// A backup taken and sealed: a tap on the stream attached and detached,
/// which turns the fast path off and on again.
fn backup_once(c: &mut Conn) {
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    let deadline = Instant::now() + Duration::from_secs(30);
    while !c.cmd(&["BACKUP", "SEAL"]).ok() {
        assert!(Instant::now() < deadline, "the backup was never sealed");
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = c.cmd(&["BACKUP", "CLEANUP"]);
}

/// The `x:<k>` keys past their time deleted on the master (read, so their
/// deletions are sent), in both databases.
fn settle_short_ttls(m: &mut Conn) {
    std::thread::sleep(Duration::from_millis(100));
    for db in ["0", "1"] {
        assert!(m.cmd(&["SELECT", db]).ok());
        let keys: Vec<String> = (0..FAST_KEYS).map(|k| format!("x:{k}")).collect();
        let mut args = vec!["EXISTS"];
        args.extend(keys.iter().map(String::as_str));
        let _ = m.cmd(&args);
    }
    assert!(m.cmd(&["SELECT", "0"]).ok());
}

/// A key of database 0 or 1: the database, the key, and its type, value
/// digest and expiry.
type KeyRow = (usize, String, V, V, V);

/// Every key of databases 0 and 1, with its type, value digest and expiry.
fn every_key_of_both_dbs(c: &mut Conn) -> Vec<KeyRow> {
    let mut all = Vec::new();
    for db in 0..2usize {
        assert!(c.cmd(&["SELECT", &db.to_string()]).ok());
        all.extend(
            every_key(c)
                .into_iter()
                .map(|(k, t, d, e)| (db, k, t, d, e)),
        );
    }
    assert!(c.cmd(&["SELECT", "0"]).ok());
    all
}

/// The counters of [`fast_writer`] in databases 0 and 1.
fn fast_counters(c: &mut Conn) -> Vec<i64> {
    let mut held = Vec::new();
    for db in 0..2usize {
        assert!(c.cmd(&["SELECT", &db.to_string()]).ok());
        for n in 0..FAST_COUNTERS {
            held.push(match c.cmd(&["GET", &format!("cnt:{n}")]) {
                V::Nil => 0,
                v => v.s().parse::<i64>().unwrap(),
            });
        }
    }
    assert!(c.cmd(&["SELECT", "0"]).ok());
    held
}

/// The replica caught up with the master, and every key of both databases
/// the same on the two, with each counter at exactly the changes answered
/// (`acked`, if given).
fn assert_same_in_both_dbs(m: &mut Conn, r: &mut Conn, acked: Option<&[i64]>, what: &str) {
    assert_same_dataset(m, r);
    let on_master = every_key_of_both_dbs(m);
    let on_replica = every_key_of_both_dbs(r);
    if on_master != on_replica {
        let only = |a: &[KeyRow], b: &[KeyRow]| {
            a.iter()
                .filter(|x| !b.contains(x))
                .map(|(db, k, ..)| format!("{db}:{k}"))
                .take(20)
                .collect::<Vec<_>>()
        };
        panic!(
            "{what}: the replica differs; differing on the master {:?}, on the replica {:?}",
            only(&on_master, &on_replica),
            only(&on_replica, &on_master)
        );
    }
    if let Some(acked) = acked {
        assert_eq!(
            fast_counters(m),
            acked,
            "{what}: the counters on the master"
        );
        assert_eq!(
            fast_counters(r),
            acked,
            "{what}: the counters on the replica"
        );
    }
}

fn sum_into(total: &mut [i64], writers: Vec<std::thread::JoinHandle<Vec<i64>>>) {
    for w in writers {
        for (t, n) in total.iter_mut().zip(w.join().unwrap()) {
            *t += n;
        }
    }
}

/// Clients writing with every command the stream takes as it came, from
/// every worker, into keys they share: one going between databases 0 and 1
/// from a moment of the load on, keys whose few milliseconds to live run out
/// under the load, values over 64 KiB and 256 KiB now and then, a backup's
/// tap attached and detached (the fast path off and on), and `WAIT 1`
/// checked against the replica throughout. Then every key the same on the
/// replica, and each counter at the changes answered (#950). Each round on
/// a new master: the switch to several databases happens once in a
/// server's life.
fn fast_path_writes_reach_a_replica_exactly_once(model: &str) {
    use rand::{Rng, SeedableRng};
    let io = ["--io-model", model];
    for round in 0..rounds(2) {
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x950 + round as u64);
        let master = Server::start(&io);
        let port = master.port.to_string();
        let replica = Server::start(&[&io[..], &["--replicaof", "127.0.0.1", &port]].concat());
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let stop = Arc::new(AtomicBool::new(false));
        let switch = Arc::new(AtomicBool::new(false));
        let load = FastLoad {
            short_ttls: true,
            large: true,
            evicting: false,
        };
        let writers: Vec<_> = (0..6u64)
            .map(|w| {
                let switch = (w == 0).then(|| Arc::clone(&switch));
                fast_writer(
                    master.port,
                    ((round as u64) << 8) | w,
                    load,
                    switch,
                    Arc::clone(&stop),
                )
            })
            .collect();
        let waits = wait_checker(master.port, replica.port, Arc::clone(&stop));
        let mut m = master.conn();
        std::thread::sleep(Duration::from_millis(rng.gen_range(50..300)));
        backup_once(&mut m);
        std::thread::sleep(Duration::from_millis(rng.gen_range(50..200)));
        switch.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(rng.gen_range(100..300)));
        backup_once(&mut m);
        std::thread::sleep(Duration::from_millis(rng.gen_range(100..300)));
        stop.store(true, Ordering::Relaxed);
        let mut acked = vec![0i64; 2 * FAST_COUNTERS];
        sum_into(&mut acked, writers);
        let checked = waits.join().unwrap();
        assert!(checked > 0, "round {round}: no WAIT answered 1");
        assert!(
            acked[FAST_COUNTERS..].iter().any(|&n| n != 0),
            "round {round}: nothing in db 1"
        );
        settle_short_ttls(&mut m);
        assert_same_in_both_dbs(&mut m, &mut r, Some(&acked), &format!("round {round}"));
    }
}

#[test]
fn fast_path_writes_reach_a_replica_exactly_once_on_tokio() {
    fast_path_writes_reach_a_replica_exactly_once("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn fast_path_writes_reach_a_replica_exactly_once_on_io_uring() {
    fast_path_writes_reach_a_replica_exactly_once("uring");
}

/// [`fast_path_writes_reach_a_replica_exactly_once`] with the master over
/// its `maxmemory` under the load, evicting keys with a time to live
/// (`volatile-lru`): each eviction's deletion in its place among the
/// writes.
fn fast_path_writes_and_evictions_reach_a_replica_exactly_once(model: &str) {
    let io = ["--io-model", model];
    for round in 0..rounds(2) {
        let master = Server::start(&[&io[..], &["--maxmemory-policy", "volatile-lru"]].concat());
        let port = master.port.to_string();
        let replica = Server::start(&[&io[..], &["--replicaof", "127.0.0.1", &port]].concat());
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        let used: u64 = m.info("memory", "used_memory").parse().unwrap();
        let limit = (used + 8 * 1024 * 1024).to_string();
        assert!(m.cmd(&["CONFIG", "SET", "maxmemory", &limit]).ok());
        let stop = Arc::new(AtomicBool::new(false));
        let load = FastLoad {
            short_ttls: true,
            large: false,
            evicting: true,
        };
        let writers: Vec<_> = (0..6u64)
            .map(|w| {
                fast_writer(
                    master.port,
                    ((round as u64) << 8) | w,
                    load,
                    None,
                    Arc::clone(&stop),
                )
            })
            .collect();
        let waits = wait_checker(master.port, replica.port, Arc::clone(&stop));
        std::thread::sleep(Duration::from_millis(1500));
        stop.store(true, Ordering::Relaxed);
        let mut acked = vec![0i64; 2 * FAST_COUNTERS];
        sum_into(&mut acked, writers);
        assert!(
            waits.join().unwrap() > 0,
            "round {round}: no WAIT answered 1"
        );
        assert!(m.cmd(&["CONFIG", "SET", "maxmemory", "0"]).ok());
        assert!(
            m.stat("evicted_keys") > 0,
            "round {round}: nothing was evicted"
        );
        settle_short_ttls(&mut m);
        assert_same_in_both_dbs(&mut m, &mut r, Some(&acked), &format!("round {round}"));
    }
}

#[test]
fn fast_path_writes_and_evictions_reach_a_replica_exactly_once_on_tokio() {
    fast_path_writes_and_evictions_reach_a_replica_exactly_once("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn fast_path_writes_and_evictions_reach_a_replica_exactly_once_on_io_uring() {
    fast_path_writes_and_evictions_reach_a_replica_exactly_once("uring");
}

/// A master with the AOF on and a replica, under the mixed load: what the
/// master reloads from its AOF, killed once the load has stopped and the
/// AOF has been flushed, is what the replica holds, key for key.
fn a_replica_and_its_masters_aof_hold_the_same_after_a_mixed_load(model: &str) {
    use rand::{Rng, SeedableRng};
    let io = ["--io-model", model];
    for round in 0..rounds(2) {
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x950a + round as u64);
        let mut master = Server::start(&[&io[..], &["--aof"]].concat());
        let port = master.port.to_string();
        let replica = Server::start(&[&io[..], &["--replicaof", "127.0.0.1", &port]].concat());
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let stop = Arc::new(AtomicBool::new(false));
        let switch = Arc::new(AtomicBool::new(false));
        let load = FastLoad {
            short_ttls: true,
            large: true,
            evicting: false,
        };
        let writers: Vec<_> = (0..6u64)
            .map(|w| {
                let switch = (w == 0).then(|| Arc::clone(&switch));
                fast_writer(
                    master.port,
                    ((round as u64) << 8) | w,
                    load,
                    switch,
                    Arc::clone(&stop),
                )
            })
            .collect();
        std::thread::sleep(Duration::from_millis(rng.gen_range(100..400)));
        switch.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(rng.gen_range(200..500)));
        stop.store(true, Ordering::Relaxed);
        let mut acked = vec![0i64; 2 * FAST_COUNTERS];
        sum_into(&mut acked, writers);
        let mut m = master.conn();
        settle_short_ttls(&mut m);
        assert_same_in_both_dbs(&mut m, &mut r, Some(&acked), &format!("round {round}"));
        let on_replica = every_key_of_both_dbs(&mut r);
        assert!(on_replica.len() > 50, "{}", on_replica.len());
        // appendfsync everysec: a second and a half for the last of it.
        drop(m);
        std::thread::sleep(Duration::from_millis(1500));
        master.kill();
        master.restart();
        let mut m = master.conn();
        let reloaded = every_key_of_both_dbs(&mut m);
        assert!(
            reloaded == on_replica,
            "round {round}: the master's AOF reloads other data than its replica holds"
        );
        assert_eq!(
            fast_counters(&mut m),
            acked,
            "round {round}: counters after the reload"
        );
    }
}

#[test]
fn a_replica_and_its_masters_aof_hold_the_same_after_a_mixed_load_on_tokio() {
    a_replica_and_its_masters_aof_hold_the_same_after_a_mixed_load("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_replica_and_its_masters_aof_hold_the_same_after_a_mixed_load_on_io_uring() {
    a_replica_and_its_masters_aof_hold_the_same_after_a_mixed_load("uring");
}

/// `CLIENT PAUSE WRITE` under the mixed load: while the writes are held,
/// the replica reaches the master's offset and holds every key the master
/// does (each write answered before the pause, and each half-way through
/// when it began, is on it); after it, the load goes on and ends exact.
fn a_pause_under_a_mixed_load_finds_every_write_on_the_replica(model: &str) {
    let io = ["--io-model", model];
    let master = Server::start(&io);
    let port = master.port.to_string();
    let replica = Server::start(&[&io[..], &["--replicaof", "127.0.0.1", &port]].concat());
    let mut r = replica.conn();
    wait_link_up(&mut r);
    let stop = Arc::new(AtomicBool::new(false));
    let load = FastLoad {
        short_ttls: false,
        large: true,
        evicting: false,
    };
    let writers: Vec<_> = (0..6u64)
        .map(|w| fast_writer(master.port, 0x950_0000 | w, load, None, Arc::clone(&stop)))
        .collect();
    let mut m = master.conn();
    for pause in 0..rounds(3) {
        std::thread::sleep(Duration::from_millis(200));
        assert!(m.cmd(&["CLIENT", "PAUSE", "20000", "WRITE"]).ok());
        // Database 0 only, and no SELECT: one waits out a pause of writes.
        assert_same_dataset(&mut m, &mut r);
        let on_master = every_key(&mut m);
        assert!(
            on_master == every_key(&mut r),
            "pause {pause}: the replica does not hold what the master does"
        );
        assert!(m.cmd(&["CLIENT", "UNPAUSE"]).ok());
    }
    std::thread::sleep(Duration::from_millis(200));
    stop.store(true, Ordering::Relaxed);
    let mut acked = vec![0i64; 2 * FAST_COUNTERS];
    sum_into(&mut acked, writers);
    assert_same_in_both_dbs(&mut m, &mut r, Some(&acked), "after the pauses");
}

#[test]
fn a_pause_under_a_mixed_load_finds_every_write_on_the_replica_on_tokio() {
    a_pause_under_a_mixed_load_finds_every_write_on_the_replica("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_pause_under_a_mixed_load_finds_every_write_on_the_replica_on_io_uring() {
    a_pause_under_a_mixed_load_finds_every_write_on_the_replica("uring");
}

/// Writes of a few bytes, of just under and over 64 KiB, of 300 KB and of
/// over 1 MiB to the same keys from several connections: a write of 64 KiB
/// or more goes to the hub as a message of its own, outside the run of
/// small writes (#950), and must still reach the replica in its place.
/// Values say which connection wrote them, and when: a replica that applied
/// two writes to a key the other way round holds another value. `WAIT 1` is
/// checked against the replica throughout: the large writes keep the hub
/// busy, so a `WAIT` that counted the replica before the hub had handed it
/// the write would be answered while the replica does not have it.
fn large_and_small_writes_to_one_key_reach_a_replica_in_order(model: &str) {
    use rand::{Rng, SeedableRng};
    let io = ["--io-model", model];
    let master = Server::start(&io);
    let port = master.port.to_string();
    let replica = Server::start(&[&io[..], &["--replicaof", "127.0.0.1", &port]].concat());
    let mut r = replica.conn();
    wait_link_up(&mut r);
    const SIZES: [usize; 8] = [8, 8, 8, 8, 60_000, 70_000, 300_000, 1_200_000];
    for round in 0..rounds(4) {
        let stop = Arc::new(AtomicBool::new(false));
        let writers: Vec<_> = (0..6u64)
            .map(|w| {
                let stop = Arc::clone(&stop);
                let port = master.port;
                std::thread::spawn(move || {
                    let mut rng = rand::rngs::StdRng::seed_from_u64(((round as u64) << 8) | w);
                    let mut c = Conn::connect(port);
                    let mut n = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        let mut buf = Vec::new();
                        let mut sent = 0;
                        for _ in 0..8 {
                            n += 1;
                            let k = rng.gen_range(0..3);
                            let size = SIZES[rng.gen_range(0..SIZES.len())];
                            let value = format!("{w}:{n}:{}", "o".repeat(size));
                            let (key, list, append) =
                                (format!("o:{k}"), format!("ol:{k}"), format!("oa:{k}"));
                            let args: Vec<Vec<&str>> = match rng.gen_range(0..5) {
                                0 | 1 => vec![vec!["SET", key.as_str(), value.as_str()]],
                                2 => vec![
                                    vec!["RPUSH", list.as_str(), value.as_str()],
                                    vec!["LTRIM", list.as_str(), "-6", "-1"],
                                ],
                                3 => vec![vec!["APPEND", append.as_str(), value.as_str()]],
                                _ => vec![vec!["SET", append.as_str(), value.as_str()]],
                            };
                            for args in args {
                                buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
                                for a in args {
                                    buf.extend_from_slice(
                                        format!("${}\r\n{a}\r\n", a.len()).as_bytes(),
                                    );
                                }
                                sent += 1;
                            }
                        }
                        c.writer.write_all(&buf).unwrap();
                        for _ in 0..sent {
                            let reply = c.read();
                            assert!(!matches!(reply, V::Err(_)), "{reply:?}");
                        }
                    }
                })
            })
            .collect();
        let waits = wait_checker(master.port, replica.port, Arc::clone(&stop));
        std::thread::sleep(Duration::from_millis(1000));
        stop.store(true, Ordering::Relaxed);
        for w in writers {
            w.join().unwrap();
        }
        assert!(
            waits.join().unwrap() > 0,
            "round {round}: no WAIT answered 1"
        );
        let mut m = master.conn();
        // An APPEND to one key goes on growing: started again each round.
        assert_same_dataset(&mut m, &mut r);
        let on_master = every_key(&mut m);
        assert!(on_master.len() >= 6, "{on_master:?}");
        assert!(
            on_master == every_key(&mut r),
            "round {round}: two writes to one key reached the replica the other way round"
        );
        for k in 0..3 {
            let _ = m.cmd(&["DEL", &format!("oa:{k}")]);
        }
    }
}

#[test]
fn large_and_small_writes_to_one_key_reach_a_replica_in_order_on_tokio() {
    large_and_small_writes_to_one_key_reach_a_replica_in_order("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn large_and_small_writes_to_one_key_reach_a_replica_in_order_on_io_uring() {
    large_and_small_writes_to_one_key_reach_a_replica_in_order("uring");
}

// ── A replica's acknowledgement and its AOF ─────────────────────────────────

/// Removes every `failpoint.*` file a server in `dir` creates (see
/// `KIVIDB_TEST_FAILPOINTS`), letting it past each step, until it is told
/// to hold: from then on the next step reached stays held, until it is told
/// to release again.
struct Holder {
    holding: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Holder {
    fn releasing(dir: &Path) -> Self {
        let holding = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (h, s, dir) = (Arc::clone(&holding), Arc::clone(&stop), dir.to_path_buf());
        // Answered once a sweep has begun after `hold` was asked: no file
        // made after that is removed.
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::SeqCst) {
                if !h.load(Ordering::SeqCst) {
                    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                        if entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with("failpoint.")
                        {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Self {
            holding,
            stop,
            thread: Some(thread),
        }
    }

    /// From now on, the next step reached is held.
    fn hold(&self) {
        self.holding.store(true, Ordering::SeqCst);
        // A sweep under way when it was asked is over by then.
        std::thread::sleep(Duration::from_millis(50));
    }

    fn release(&self) {
        self.holding.store(false, Ordering::SeqCst);
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A master, and a replica of it with the AOF on and `replica_args` besides,
/// on `io`, the replica stopping at `failpoint`; the link up and the first
/// write acknowledged.
fn replica_with_aof_held_at(
    io: &str,
    replica_args: &[&str],
    failpoint: &str,
) -> (Server, Server, Holder) {
    let master = Server::start(&["--io-model", io]);
    let master_port = master.port.to_string();
    let mut args = vec![
        "--io-model",
        io,
        "--appendonly",
        "yes",
        "--replicaof",
        "127.0.0.1",
        &master_port,
    ];
    args.extend_from_slice(replica_args);
    let replica = Server::start_with_env(&args, &[("KIVIDB_TEST_FAILPOINTS", failpoint)]);
    let holder = Holder::releasing(&replica.dir);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    let mut m = master.conn();
    assert!(m.cmd(&["SET", "first", "1"]).ok());
    assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
    (master, replica, holder)
}

/// With `fsync` and `ack_after_write` on the replica, its AOF held at
/// `failpoint`: a `WAIT 1` on the master answers 0 while the replica's AOF
/// does not have the write, though the replica has applied it, and 1 once
/// it does.
fn wait_counts_the_replica_once_its_aof_has_the_write(
    fsync: &str,
    ack_after_write: &str,
    failpoint: &str,
) {
    for io in io_models() {
        let (master, replica, holder) =
            replica_with_aof_held_at(io, &["--appendfsync", fsync], failpoint);
        let mut r = replica.conn();
        assert!(
            r.cmd(&["CONFIG", "SET", "aof-ack-after-write", ack_after_write])
                .ok()
        );
        let mut m = master.conn();
        holder.hold();
        assert!(m.cmd(&["SET", "held", "v"]).ok());
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "held"]) == V::Str("v".into())
        });
        assert_eq!(
            m.cmd(&["WAIT", "1", "1500"]).i(),
            0,
            "{io}: WAIT counted a replica whose AOF does not have the write"
        );
        holder.release();
        assert_eq!(
            m.cmd(&["WAIT", "1", "10000"]).i(),
            1,
            "{io}: WAIT did not count the replica once its AOF had the write"
        );
    }
}

#[test]
fn wait_counts_a_replica_with_appendfsync_always_once_its_aof_is_synced() {
    wait_counts_the_replica_once_its_aof_has_the_write("always", "no", "aof-fsync-before-reply");
}

#[test]
fn wait_does_not_count_a_replica_with_appendfsync_always_before_its_aof_is_written() {
    wait_counts_the_replica_once_its_aof_has_the_write("always", "yes", "aof-write");
}

#[test]
fn wait_counts_a_replica_with_aof_ack_after_write_once_its_aof_is_written() {
    wait_counts_the_replica_once_its_aof_has_the_write("everysec", "yes", "aof-write");
}

/// With `aof-ack-after-write no` and `appendfsync everysec`, a replica
/// acknowledges what it has applied, its AOF written or not.
#[test]
fn wait_counts_a_replica_without_aof_ack_after_write_once_it_has_applied_the_write() {
    for io in io_models() {
        let (master, replica, holder) =
            replica_with_aof_held_at(io, &["--appendfsync", "everysec"], "aof-write");
        let mut r = replica.conn();
        assert!(r.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
        let mut m = master.conn();
        holder.hold();
        for i in 0..3 {
            assert!(m.cmd(&["SET", &format!("k{i}"), "v"]).ok());
            assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}: write {i}");
        }
        // The acknowledgements do not wait for the replica's AOF writer, so it
        // may not have come to the failpoint yet. It is held there from then on.
        wait_until("the replica's AOF writer to be held", || {
            std::fs::read_dir(&replica.dir).unwrap().flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("failpoint.aof-write.")
            })
        });
        assert!(m.cmd(&["SET", "held", "v"]).ok());
        assert_eq!(
            m.cmd(&["WAIT", "1", "10000"]).i(),
            1,
            "{io}: not acknowledged with the AOF writer held"
        );
        holder.release();
    }
}

/// A Redis master's `REPLCONF GETACK *`, in the stream after a write: a
/// replica with `appendfsync always` answers it with an offset its AOF
/// holds, the write's only once its AOF has it. The master here is a
/// stand-in that sends a full sync and then the two commands.
#[test]
fn getack_is_answered_with_an_offset_the_replicas_aof_holds() {
    use std::sync::mpsc;
    for io in io_models() {
        let listener = TcpListener::bind(("127.0.0.1", free_port())).unwrap();
        let master_port = listener.local_addr().unwrap().port();
        let acks = Arc::new(Mutex::new(Vec::<u64>::new()));
        let (stream_tx, stream_rx) = mpsc::channel::<TcpStream>();
        {
            let acks = Arc::clone(&acks);
            std::thread::spawn(move || {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                stand_in_master(stream, &acks, &stream_tx);
            });
        }
        let port = master_port.to_string();
        let replica = Server::start_with_env(
            &[
                "--io-model",
                io,
                "--appendonly",
                "yes",
                "--appendfsync",
                "always",
                "--replicaof",
                "127.0.0.1",
                &port,
            ],
            &[("KIVIDB_TEST_FAILPOINTS", "aof-write")],
        );
        let holder = Holder::releasing(&replica.dir);
        let mut to_replica = stream_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("the replica never asked for a sync");
        let mut r = replica.conn();
        wait_until("the replica to load the sync", || {
            r.cmd(&["GET", "a"]) == V::Str("b".into())
        });
        wait_until("the replica's first acknowledgement", || {
            !acks.lock().unwrap().is_empty()
        });

        holder.hold();
        let write = b"*3\r\n$3\r\nSET\r\n$4\r\nheld\r\n$1\r\nv\r\n";
        let getack = b"*3\r\n$8\r\nREPLCONF\r\n$6\r\nGETACK\r\n$1\r\n*\r\n";
        let end = (write.len() + getack.len()) as u64;
        to_replica.write_all(write).unwrap();
        to_replica.write_all(getack).unwrap();
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "held"]) == V::Str("v".into())
        });
        std::thread::sleep(Duration::from_millis(1500));
        let seen = acks.lock().unwrap().clone();
        assert!(
            seen.iter().all(|&at| at < write.len() as u64),
            "{io}: acknowledged {seen:?} while its AOF did not have the write"
        );
        holder.release();
        wait_until("the replica to acknowledge the GETACK", || {
            acks.lock().unwrap().contains(&end)
        });
        let seen = acks.lock().unwrap().clone();
        assert!(
            seen.iter().all(|&at| at <= end),
            "{io}: acknowledged past the stream: {seen:?}"
        );
    }
}

/// A master that answers a replica's handshake and `PSYNC` with a full
/// sync of one key (`a` = `b`), hands the stream to the test through
/// `stream_tx`, and records the offsets the replica acknowledges.
fn stand_in_master(
    stream: TcpStream,
    acks: &Mutex<Vec<u64>>,
    stream_tx: &std::sync::mpsc::Sender<TcpStream>,
) {
    // REDIS0011, SELECTDB 0, the string `a` = `b`, the end, no checksum.
    let payload: &[u8] = b"REDIS0011\xFE\x00\x00\x01a\x01b\xFF\0\0\0\0\0\0\0\0";
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut stream = stream;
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
            args.push(String::from_utf8_lossy(&data[..len]).into_owned());
        }
        let name = args.first().map(|a| a.to_ascii_uppercase());
        let sub = args.get(1).map(|a| a.to_ascii_uppercase());
        let reply: Vec<u8> = match (name.as_deref(), sub.as_deref()) {
            (Some("REPLCONF"), Some("ACK")) => {
                if let Some(at) = args.get(2).and_then(|a| a.parse().ok()) {
                    acks.lock().unwrap().push(at);
                }
                continue;
            }
            (Some("PING"), _) => b"+PONG\r\n".to_vec(),
            (Some("PSYNC") | Some("SYNC"), _) => {
                let mut out = format!("+FULLRESYNC {} 0\r\n${}\r\n", "1".repeat(40), payload.len())
                    .into_bytes();
                out.extend_from_slice(payload);
                if stream.write_all(&out).is_err() {
                    return;
                }
                let _ = stream_tx.send(stream.try_clone().unwrap());
                continue;
            }
            _ => b"+OK\r\n".to_vec(),
        };
        if stream.write_all(&reply).is_err() {
            return;
        }
    }
}

/// A replica whose AOF could not be rebased onto a full sync acknowledges
/// nothing of the stream while its acknowledgements wait for the AOF,
/// though it applies the stream; once a rewrite has written its dataset
/// out, it acknowledges again.
#[test]
fn a_replica_whose_aof_rebase_failed_acknowledges_once_a_rewrite_succeeds() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let replica = Server::start_with_env(
            &["--io-model", io, "--appendonly", "yes"],
            &[("KIVIDB_TEST_FAILPOINTS", "replica-aof-rebase")],
        );
        let inject = replica.dir.join("inject.replica-aof-rebase");
        std::fs::write(&inject, b"").unwrap();
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        wait_link_up(&mut r);
        wait_until("the rebase to fail", || {
            replica.log().contains("post-sync AOF rebase failed")
        });
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "k", "v"]).ok());
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "k"]) == V::Str("v".into())
        });
        assert_eq!(
            m.cmd(&["WAIT", "1", "1500"]).i(),
            0,
            "{io}: a replica whose AOF does not describe its dataset was counted"
        );
        std::fs::remove_file(&inject).unwrap();
        assert!(!matches!(r.cmd(&["BGREWRITEAOF"]), V::Err(_)), "{io}");
        assert_eq!(
            m.cmd(&["WAIT", "1", "20000"]).i(),
            1,
            "{io}: not counted once the rewrite had written the dataset out"
        );
    }
}

/// After a partial resync, a replica acknowledges at once the offset its
/// AOF was known to hold, and goes on doing so once a second while the
/// sync of the AOF (`appendfsync always`) is held: the master keeps it,
/// past its `repl-timeout`, and counts the write that followed only once
/// the sync is let go.
#[test]
fn after_a_partial_resync_a_replica_acknowledges_what_its_aof_held() {
    for io in io_models() {
        let (master, replica, holder) =
            replica_with_aof_held_at(io, &["--appendfsync", "always"], "aof-fsync-before-reply");
        let mut m = master.conn();
        let mut r = replica.conn();
        assert!(m.cmd(&["CONFIG", "SET", "repl-timeout", "4"]).ok());
        holder.hold();
        let partial = m.stat("sync_partial_ok");
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == partial + 1
        });
        wait_link_up(&mut r);
        assert!(m.cmd(&["SET", "held", "v"]).ok());
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "held"]) == V::Str("v".into())
        });
        std::thread::sleep(Duration::from_secs(8));
        assert_eq!(
            m.stat("sync_partial_ok"),
            partial + 1,
            "{io}: the master let the replica go while its AOF's sync was held"
        );
        assert_eq!(m.info("replication", "connected_slaves"), "1", "{io}");
        assert_eq!(m.cmd(&["WAIT", "1", "500"]).i(), 0, "{io}");
        holder.release();
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
    }
}

/// A replica with `appendfsync always`, the sync of its AOF held, has
/// applied a write; its link is killed and it continues past the write by
/// partial resync. A `WAIT 1` begun before the link went, and any begun
/// after, count the replica only once it acknowledges the write's offset:
/// once its AOF has the write synced.
#[test]
fn wait_counts_a_continued_replica_once_it_acknowledges_the_write() {
    for io in io_models() {
        let (master, replica, holder) =
            replica_with_aof_held_at(io, &["--appendfsync", "always"], "aof-fsync-before-reply");
        let mut m = master.conn();
        let mut r = replica.conn();
        holder.hold();
        assert!(m.cmd(&["SET", "held", "v"]).ok());
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "held"]) == V::Str("v".into())
        });
        let mut waiting = master.conn();
        send_only(&mut waiting, &["WAIT", "1", "60000"]);
        assert!(
            !replied_within(&mut waiting, Duration::from_millis(1000)),
            "{io}: WAIT answered while the replica's AOF did not have the write"
        );
        let partial = m.stat("sync_partial_ok");
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == partial + 1
        });
        wait_link_up(&mut r);
        assert!(
            !replied_within(&mut waiting, Duration::from_millis(2000)),
            "{io}: WAIT counted the continued replica before it acknowledged the write"
        );
        assert_eq!(m.cmd(&["WAIT", "0", "0"]).i(), 0, "{io}");
        assert_eq!(m.cmd(&["WAIT", "1", "1000"]).i(), 0, "{io}");
        holder.release();
        assert_eq!(waiting.read().i(), 1, "{io}");
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
    }
}

/// The shutdown's wait, as `WAIT`: a replica continued past a write its
/// AOF has not synced has not acknowledged the end of the stream.
#[test]
fn a_shutdown_waits_for_a_continued_replica_to_acknowledge_the_write() {
    for io in io_models() {
        let (mut master, replica, holder) =
            replica_with_aof_held_at(io, &["--appendfsync", "always"], "aof-fsync-before-reply");
        let mut m = master.conn();
        let mut r = replica.conn();
        assert!(m.cmd(&["CONFIG", "SET", "shutdown-timeout", "2"]).ok());
        holder.hold();
        assert!(m.cmd(&["SET", "held", "v"]).ok());
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "held"]) == V::Str("v".into())
        });
        let partial = m.stat("sync_partial_ok");
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == partial + 1
        });
        wait_link_up(&mut r);
        drop(m);
        master.shutdown();
        let log = master.log();
        assert!(
            log.contains("did not acknowledge the end of the stream"),
            "{io}: {log}"
        );
        assert!(!log.contains("has the whole stream"), "{io}: {log}");
        holder.release();
    }
}

/// A replica without an AOF acknowledges what it has applied as soon as
/// it continues: `WAIT` counts it again as soon as it is back.
#[test]
fn wait_counts_a_continued_replica_without_an_aof_at_once() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let port = master.port.to_string();
        let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "a", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let partial = m.stat("sync_partial_ok");
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == partial + 1
        });
        // Counted by its new link alone, once the old one is gone.
        wait_until("the master to let the old link go", || {
            m.info("replication", "connected_slaves") == "1"
        });
        let started = Instant::now();
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let took = started.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "{io}: the continued replica was counted after {took:?}"
        );
        assert!(m.cmd(&["SET", "b", "2"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
    }
}

/// One replica, its link killed on its side: until it has continued and
/// after, `WAIT 2` never counts it twice, and `INFO replication` lists it
/// once.
#[test]
fn a_replica_whose_link_is_killed_is_counted_once() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let port = master.port.to_string();
        let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "a", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let partial = m.stat("sync_partial_ok");
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        let n = m.cmd(&["WAIT", "2", "500"]).i();
        assert!(n <= 1, "{io}: WAIT 2 answered {n} with one replica");
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == partial + 1
        });
        for _ in 0..5 {
            let n = m.cmd(&["WAIT", "2", "200"]).i();
            assert!(n <= 1, "{io}: WAIT 2 answered {n} with one replica");
        }
        assert_eq!(m.cmd(&["WAIT", "2", "500"]).i(), 1, "{io}");
        assert_eq!(m.info("replication", "connected_slaves"), "1", "{io}");
        let info = m.cmd(&["INFO", "replication"]).s().to_string();
        assert!(info.contains("slave0:"), "{io}: {info}");
        assert!(!info.contains("slave1:"), "{io}: {info}");
    }
}

/// A link that registers from the same replica (the same `REPLCONF
/// run-id` and listening port) takes the place of the one before it,
/// which is closed: here a stand-in link takes the replica's, and the
/// replica, let go of, comes back and takes its place in turn. One replica
/// is listed and counted throughout.
#[test]
fn a_link_from_the_same_replica_process_takes_the_place_of_the_earlier_one() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let port = master.port.to_string();
        let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "a", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let run_id = r.info("server", "run_id");
        let partial = m.stat("sync_partial_ok");

        let mut stand_in = master.conn();
        let replica_port = replica.port.to_string();
        assert!(
            stand_in
                .cmd(&["REPLCONF", "listening-port", &replica_port])
                .ok()
        );
        assert!(stand_in.cmd(&["REPLCONF", "run-id", &run_id]).ok());
        send_only(&mut stand_in, &["PSYNC", "?", "-1"]);
        let mut line = String::new();
        stand_in.reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("+FULLRESYNC"), "{io}: {line}");
        send_only(&mut stand_in, &["REPLCONF", "ACK", "1000000000000"]);

        // The replica's link is let go of; it continues, and the stand-in's
        // is let go of in turn.
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") > partial
        });
        stand_in
            .reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut rest = Vec::new();
        let closed = stand_in.reader.read_to_end(&mut rest).is_ok();
        assert!(closed, "{io}: the stand-in's link was not closed");
        wait_link_up(&mut r);
        wait_until("one replica to be listed", || {
            m.info("replication", "connected_slaves") == "1"
        });
        assert!(m.cmd(&["SET", "b", "2"]).ok());
        assert_eq!(m.cmd(&["WAIT", "2", "1000"]).i(), 1, "{io}");
        assert_eq!(r.cmd(&["GET", "b"]), V::Str("2".into()), "{io}");
    }
}

/// A replica that acknowledges in Redis 7's and Valkey's form,
/// `REPLCONF ACK <offset> FACK <aof offset>`, is counted by `WAIT` by the
/// offset (here a stand-in replica that acknowledges past the stream).
#[test]
fn wait_counts_a_replica_that_acknowledges_with_fack() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "a", "1"]).ok());
        let mut stand_in = master.conn();
        assert!(stand_in.cmd(&["REPLCONF", "listening-port", "1"]).ok());
        send_only(&mut stand_in, &["PSYNC", "?", "-1"]);
        let mut line = String::new();
        stand_in.reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("+FULLRESYNC"), "{io}: {line}");
        assert!(m.cmd(&["SET", "b", "2"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "300"]).i(), 0, "{io}");
        send_only(
            &mut stand_in,
            &["REPLCONF", "ACK", "1000000000000", "FACK", "1000000000000"],
        );
        assert_eq!(m.cmd(&["WAIT", "1", "5000"]).i(), 1, "{io}");
    }
}

/// `CONFIG SET appendonly yes` on a replica: from the moment the AOF is on
/// until its checkpoint has written the dataset out, the replica repeats
/// the offset it last acknowledged; then it acknowledges again.
#[test]
fn a_replica_turning_its_aof_on_acknowledges_new_writes_once_the_aof_is_written_out() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let port = master.port.to_string();
        let replica = Server::start_with_env(
            &["--io-model", io, "--replicaof", "127.0.0.1", &port],
            &[("KIVIDB_TEST_FAILPOINTS", "aof-enabling")],
        );
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "a", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let replica_port = replica.port;
        let enable = std::thread::spawn(move || {
            Conn::connect(replica_port).cmd(&["CONFIG", "SET", "appendonly", "yes"])
        });
        let held = replica.dir.join("failpoint.aof-enabling.1");
        wait_until("the enable to reach its checkpoint", || held.exists());
        assert!(m.cmd(&["SET", "b", "2"]).ok());
        wait_until("the replica to apply the write", || {
            r.cmd(&["GET", "b"]) == V::Str("2".into())
        });
        assert_eq!(
            m.cmd(&["WAIT", "1", "1500"]).i(),
            0,
            "{io}: acknowledged before the AOF being turned on held the dataset"
        );
        std::fs::remove_file(&held).unwrap();
        assert!(enable.join().unwrap().ok(), "{io}");
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
    }
}

/// Every write `WAIT 1` counted a replica for is in that replica after it
/// is killed (`SIGKILL`) and started again on its own, from its AOF.
fn writes_waited_for_are_on_a_replica_killed_and_started_alone(fsync: &str) {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let port = master.port.to_string();
        let mut replica = Server::start(&[
            "--io-model",
            io,
            "--appendonly",
            "yes",
            "--appendfsync",
            fsync,
            "--replicaof",
            "127.0.0.1",
            &port,
        ]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        let n = 200;
        for i in 0..n {
            assert!(m.cmd(&["SET", &format!("w:{i}"), &i.to_string()]).ok());
            assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}: write {i}");
        }
        replica.kill();
        let at = replica
            .args
            .iter()
            .position(|a| a == "--replicaof")
            .unwrap();
        replica.args.drain(at..at + 3);
        replica.restart();
        let mut r = replica.conn();
        for i in 0..n {
            assert_eq!(
                r.cmd(&["GET", &format!("w:{i}")]),
                V::Str(i.to_string()),
                "{io} ({fsync}): write {i}, counted by WAIT, is not on the restarted replica"
            );
        }
    }
}

#[test]
fn writes_waited_for_are_on_a_replica_with_appendfsync_always_after_a_kill() {
    writes_waited_for_are_on_a_replica_killed_and_started_alone("always");
}

#[test]
fn writes_waited_for_are_on_a_replica_with_aof_ack_after_write_after_a_kill() {
    writes_waited_for_are_on_a_replica_killed_and_started_alone("everysec");
}

/// A partial resync while the replica's AOF is being turned on (held
/// before the enable's checkpoint): with nothing proven on its AOF, the
/// replica acknowledges 0, which the master counts for no write, and so
/// stays connected past the master's `repl-timeout`; once the checkpoint is
/// done it acknowledges the stream again.
#[test]
fn a_replica_continued_while_its_aof_is_turned_on_stays_connected() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let port = master.port.to_string();
        let replica = Server::start_with_env(
            &["--io-model", io, "--replicaof", "127.0.0.1", &port],
            &[("KIVIDB_TEST_FAILPOINTS", "aof-enabling")],
        );
        let mut r = replica.conn();
        wait_link_up(&mut r);
        let mut m = master.conn();
        assert!(m.cmd(&["CONFIG", "SET", "repl-timeout", "4"]).ok());
        assert!(m.cmd(&["SET", "a", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let replica_port = replica.port;
        let enable = std::thread::spawn(move || {
            Conn::connect(replica_port).cmd(&["CONFIG", "SET", "appendonly", "yes"])
        });
        let held = replica.dir.join("failpoint.aof-enabling.1");
        wait_until("the enable to reach its checkpoint", || held.exists());
        let partial = m.stat("sync_partial_ok");
        assert_eq!(
            r.cmd(&["CLIENT", "KILL", "TYPE", "master"]),
            V::Int(1),
            "{io}"
        );
        wait_until("the replica to resume by partial resync", || {
            m.stat("sync_partial_ok") == partial + 1
        });
        wait_link_up(&mut r);
        assert!(m.cmd(&["SET", "b", "2"]).ok());
        std::thread::sleep(Duration::from_secs(8));
        assert_eq!(
            m.stat("sync_partial_ok"),
            partial + 1,
            "{io}: the master let the replica go while its AOF was being turned on"
        );
        assert_eq!(m.info("replication", "connected_slaves"), "1", "{io}");
        assert_eq!(m.cmd(&["WAIT", "1", "500"]).i(), 0, "{io}");
        std::fs::remove_file(&held).unwrap();
        assert!(enable.join().unwrap().ok(), "{io}");
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
    }
}

// ── Role changes inside EXEC while a full sync or a save holds its locks ────

/// Sends Sentinel's promotion, `MULTI`, `REPLICAOF NO ONE`, `CONFIG REWRITE`,
/// `CLIENT KILL TYPE normal`, `EXEC`, up to `EXEC`, whose reply is left to
/// be read. Each reply is waited for 15 seconds at most.
fn send_promotion_in_exec(replica: &Server) -> Conn {
    let mut tx = replica.conn();
    tx.writer
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    assert!(tx.cmd(&["MULTI"]).ok());
    assert_eq!(tx.cmd(&["REPLICAOF", "NO", "ONE"]).s(), "QUEUED");
    assert_eq!(tx.cmd(&["CONFIG", "REWRITE"]).s(), "QUEUED");
    assert_eq!(tx.cmd(&["CLIENT", "KILL", "TYPE", "normal"]).s(), "QUEUED");
    send(&mut tx, &["EXEC"]);
    tx
}

/// `MULTI`, `args`, `EXEC` on `node`: the replies of `EXEC`, each waited for
/// 15 seconds at most.
fn in_exec(node: &Server, args: &[&str]) -> V {
    let mut tx = node.conn();
    tx.writer
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    assert!(tx.cmd(&["MULTI"]).ok());
    assert_eq!(tx.cmd(args).s(), "QUEUED");
    tx.cmd(&["EXEC"])
}

/// While a promotion asked for inside `EXEC` waits for a full sync or a
/// save: the node reports itself a master, and refuses writes and `WAIT`.
fn promotion_waits(replica: &Server, io: &str) {
    let mut r = replica.conn();
    assert_eq!(r.info("replication", "role"), "master", "{io}");
    assert_eq!(r.cmd(&["ROLE"]).arr()[0].s(), "master", "{io}");
    let set = r.cmd(&["SET", "early", "1"]);
    assert!(
        matches!(&set, V::Err(e) if e.starts_with("READONLY")),
        "{io}: {set:?}"
    );
    assert!(
        matches!(r.cmd(&["WAIT", "0", "0"]), V::Err(_)),
        "{io}: WAIT on a node that is not a master yet"
    );
    let conf = std::fs::read_to_string(replica.dir.join("kividb.conf")).unwrap_or_default();
    assert!(
        conf.lines().any(|l| l.starts_with("replicaof ")),
        "{io}: the config rewritten meanwhile names no master, and a node restarted now would \
         start as a master:\n{conf}"
    );
}

/// After a promotion asked for inside `EXEC`: the node answers, becomes a
/// master that takes writes, and its config file names no master.
fn promoted_and_serving(replica: &Server, io: &str) {
    let mut r = replica.conn();
    assert_eq!(r.cmd(&["PING"]).s(), "PONG", "{io}");
    wait_until("the promotion to complete", || {
        r.info("replication", "role") == "master" && r.cmd(&["SET", "after", "1"]).ok()
    });
    // Written again by the promotion's thread once it completes.
    let conf_path = replica.dir.join("kividb.conf");
    wait_until("the config to name no master", || {
        let conf = std::fs::read_to_string(&conf_path).unwrap_or_default();
        !conf
            .lines()
            .any(|l| l.starts_with("replicaof ") || l.starts_with("slaveof "))
    });
    let _ = io;
}

/// A promotion inside `EXEC` (as Sentinel sends it) while a full sync holds
/// `dataset_commit`, which it holds as it cuts through the write gate: `EXEC`
/// answers while the full sync still holds it, the full sync completes, and
/// the promotion completes after it, as a promotion outside `EXEC` waits for
/// it. Nothing the old master is sent after `EXEC` reaches the node.
#[test]
fn a_promotion_in_exec_during_a_full_sync_completes_after_it() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        let replica = Server::start_with_conf(
            &["--io-model", io],
            &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit")],
        );
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        let mut tx = send_promotion_in_exec(&replica);
        let replies = tx.read();
        assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        assert!(held.exists(), "{io}: EXEC answered with the full sync held");
        promotion_waits(&replica, io);
        assert!(m.cmd(&["SET", "late", "1"]).ok());
        std::fs::remove_file(&held).unwrap();
        promoted_and_serving(&replica, io);
        // The full sync went first: its dataset, then the write above.
        let mut r = replica.conn();
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 1001, "{io}");
        assert_eq!(r.cmd(&["GET", "late"]), V::Nil, "{io}");
    }
}

/// `REPLICAOF host port` inside `EXEC` while a full sync holds
/// `dataset_commit`: refused, the node left as it was, and `EXEC` answers.
#[test]
fn replicaof_in_exec_during_a_full_sync_is_refused() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let other = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        let replica = Server::start_with_conf(
            &["--io-model", io],
            &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit")],
        );
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        let replies = in_exec(
            &replica,
            &["REPLICAOF", "127.0.0.1", &other.port.to_string()],
        );
        assert!(
            matches!(&replies.arr()[0], V::Err(e) if e.contains("full sync")),
            "{io}: {replies:?}"
        );
        std::fs::remove_file(&held).unwrap();
        wait_link_up(&mut r);
        assert_eq!(
            r.info("replication", "master_port"),
            master.port.to_string(),
            "{io}"
        );
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 1000, "{io}");
    }
}

/// A promotion inside `EXEC` (as Sentinel sends it) while a save on the
/// replica holds the applier's lock, which it holds as it cuts through the
/// write gate: `EXEC` answers while the save still holds it, the save
/// completes, and so does the promotion. Nothing the old master is sent
/// after `EXEC` reaches the node.
#[test]
fn a_promotion_in_exec_during_a_save_completes_after_it() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        let master_port = master.port.to_string();
        let replica = Server::start_with_conf(
            &["--io-model", io, "--replicaof", "127.0.0.1", &master_port],
            &[("KIVIDB_TEST_FAILPOINTS", "save-applying")],
        );
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert!(m.cmd(&["SET", "streamed", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let held = replica.dir.join("failpoint.save-applying.1");
        assert!(!held.exists(), "{io}");
        assert!(!matches!(r.cmd(&["BGSAVE"]), V::Err(_)), "{io}");
        wait_until("the save to hold the applier's lock", || held.exists());
        let mut tx = send_promotion_in_exec(&replica);
        let replies = tx.read();
        assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        assert!(held.exists(), "{io}: EXEC answered with the save held");
        promotion_waits(&replica, io);
        assert!(m.cmd(&["SET", "late", "1"]).ok());
        std::fs::remove_file(&held).unwrap();
        promoted_and_serving(&replica, io);
        let mut r = replica.conn();
        assert_eq!(r.cmd(&["GET", "streamed"]).s(), "1", "{io}");
        assert_eq!(r.cmd(&["GET", "late"]), V::Nil, "{io}");
    }
}

// ── The same in cluster mode ─────────────────────────────────────────────────

impl Server {
    /// A node with `cluster-enabled yes`, on a port whose cluster bus port
    /// (`+10000`) is free too.
    fn start_cluster_node(io: &str, env: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let args: Vec<String> = ["--io-model", io, "--cluster-enabled", "yes"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let port = loop {
            let port = free_port();
            if port < 20_000 && port_is_free(port + 10_000) {
                break port;
            }
        };
        let (child, mut c, port) =
            start_verified(|port| kividb_with(&dir, port, &args, &env), port);
        assert_eq!(c.cmd(&["PING"]).s(), "PONG");
        Server {
            port,
            dir,
            child,
            args,
            env,
        }
    }
}

/// A cluster of a master that holds every slot and 1000 keys, and a node
/// started with `env` that is made its replica (`CLUSTER REPLICATE`). The
/// master's node id comes third.
fn cluster_master_and_replica(io: &str, env: &[(&str, &str)]) -> (Server, Server, String) {
    let master = Server::start_cluster_node(io, &[]);
    let mut m = master.conn();
    assert!(m.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).ok());
    assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
    let master_id = m.cmd(&["CLUSTER", "MYID"]).s().to_string();
    let replica = Server::start_cluster_node(io, env);
    let mut r = replica.conn();
    assert!(
        r.cmd(&["CLUSTER", "MEET", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    wait_until("the replica to know its master", || {
        matches!(r.cmd(&["CLUSTER", "NODES"]), V::Str(nodes)
            if nodes.lines().any(|l| l.starts_with(&master_id)))
    });
    let replicate = r.cmd(&["CLUSTER", "REPLICATE", &master_id]);
    assert!(replicate.ok(), "{io}: {replicate:?}");
    (master, replica, master_id)
}

/// Whether `node`'s own row in `CLUSTER NODES` has it a replica.
fn cluster_replica(node: &Server) -> bool {
    match node.conn().cmd(&["CLUSTER", "NODES"]) {
        V::Str(nodes) => nodes
            .lines()
            .find(|l| l.contains("myself"))
            .is_some_and(|l| l.split(' ').nth(2).is_some_and(|f| f.contains("slave"))),
        other => panic!("CLUSTER NODES: {other:?}"),
    }
}

/// `cluster_current_epoch` of `CLUSTER INFO` on `node`.
fn cluster_epoch(node: &Server) -> String {
    match node.conn().cmd(&["CLUSTER", "INFO"]) {
        V::Str(info) => info
            .lines()
            .find_map(|l| l.strip_prefix("cluster_current_epoch:"))
            .unwrap_or_else(|| panic!("no cluster_current_epoch in {info}"))
            .trim()
            .to_string(),
        other => panic!("CLUSTER INFO: {other:?}"),
    }
}

/// `CLUSTER FAILOVER TAKEOVER` inside `EXEC` while a full sync holds
/// `dataset_commit`, which it holds as it cuts through the write gate:
/// refused, with nothing changed (no epoch, no slot), and `EXEC` answers.
/// Once the full sync is done, the same transaction takes over.
#[test]
fn a_cluster_takeover_in_exec_during_a_full_sync_is_refused() {
    for io in io_models() {
        let (_master, replica, _) =
            cluster_master_and_replica(io, &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit")]);
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        let epoch = cluster_epoch(&replica);
        let replies = in_exec(&replica, &["CLUSTER", "FAILOVER", "TAKEOVER"]);
        assert!(
            matches!(&replies.arr()[0], V::Err(e)
                if e.contains("not taking over") && e.contains("full sync")),
            "{io}: {replies:?}"
        );
        assert!(held.exists(), "{io}: EXEC answered with the full sync held");
        let mut r = replica.conn();
        assert_eq!(cluster_epoch(&replica), epoch, "{io}");
        assert!(cluster_replica(&replica), "{io}");
        std::fs::remove_file(&held).unwrap();
        wait_link_up(&mut r);
        assert_eq!(r.info("replication", "role"), "slave", "{io}");
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 1000, "{io}");

        // As soon as the replica has streamed since the full sync.
        wait_until("the takeover in EXEC to be taken", || {
            in_exec(&replica, &["CLUSTER", "FAILOVER", "TAKEOVER"]).arr()[0].ok()
        });
        assert_eq!(r.info("replication", "role"), "master", "{io}");
        assert!(!cluster_replica(&replica), "{io}");
        wait_until("the new master to take writes", || {
            r.cmd(&["SET", "after", "1"]).ok()
        });
    }
}

/// `CLUSTER FAILOVER TAKEOVER` inside `EXEC` while a save on the replica
/// holds the applier's lock, which it holds as it cuts through the write
/// gate: refused, with nothing changed, and `EXEC` answers. Once the save
/// is done, the same transaction takes over.
#[test]
fn a_cluster_takeover_in_exec_during_a_save_is_refused() {
    for io in io_models() {
        let (master, replica, _) =
            cluster_master_and_replica(io, &[("KIVIDB_TEST_FAILPOINTS", "save-applying")]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        // The stream applied up to here: a command of it that arrives while
        // the save holds the applier's lock waits there inside the command
        // gate, and the `EXEC` below waits for the gate behind it.
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "streamed", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let held = replica.dir.join("failpoint.save-applying.1");
        assert!(!held.exists(), "{io}");
        assert!(!matches!(r.cmd(&["BGSAVE"]), V::Err(_)), "{io}");
        wait_until("the save to hold the applier's lock", || held.exists());
        let epoch = cluster_epoch(&replica);
        let replies = in_exec(&replica, &["CLUSTER", "FAILOVER", "TAKEOVER"]);
        assert!(
            matches!(&replies.arr()[0], V::Err(e)
                if e.contains("not taking over") && e.contains("save")),
            "{io}: {replies:?}"
        );
        assert!(held.exists(), "{io}: EXEC answered with the save held");
        assert_eq!(cluster_epoch(&replica), epoch, "{io}");
        assert_eq!(r.info("replication", "role"), "slave", "{io}");
        assert!(cluster_replica(&replica), "{io}");
        std::fs::remove_file(&held).unwrap();
        wait_until("the save to end", || {
            r.info("persistence", "rdb_bgsave_in_progress") == "0"
        });

        // As soon as the replica has streamed since the full sync.
        wait_until("the takeover in EXEC to be taken", || {
            in_exec(&replica, &["CLUSTER", "FAILOVER", "TAKEOVER"]).arr()[0].ok()
        });
        assert_eq!(r.info("replication", "role"), "master", "{io}");
        assert!(!cluster_replica(&replica), "{io}");
        wait_until("the new master to take writes", || {
            r.cmd(&["SET", "after", "1"]).ok()
        });
    }
}

/// `CLUSTER REPLICATE` inside `EXEC` while a full sync holds
/// `dataset_commit`: refused, with nothing changed, and `EXEC` answers.
#[test]
fn a_cluster_replicate_in_exec_during_a_full_sync_is_refused() {
    for io in io_models() {
        let (_master, replica, master_id) =
            cluster_master_and_replica(io, &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit")]);
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        let replies = in_exec(&replica, &["CLUSTER", "REPLICATE", &master_id]);
        assert!(
            matches!(&replies.arr()[0], V::Err(e) if e.contains("full sync")),
            "{io}: {replies:?}"
        );
        assert!(held.exists(), "{io}: EXEC answered with the full sync held");
        std::fs::remove_file(&held).unwrap();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 1000, "{io}");
        assert!(cluster_replica(&replica), "{io}");
    }
}

/// `CLUSTER RESET` of a replica inside `EXEC` while a save holds the
/// applier's lock: `EXEC` answers while the save still holds it, and the
/// promotion it makes completes once the save is done.
#[test]
fn a_cluster_reset_in_exec_during_a_save_completes_after_it() {
    for io in io_models() {
        let (master, replica, _) =
            cluster_master_and_replica(io, &[("KIVIDB_TEST_FAILPOINTS", "save-applying")]);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        // The stream applied up to here: a command of it that arrives while
        // the save holds the applier's lock waits there inside the command
        // gate, and the `EXEC` below waits for the gate behind it.
        let mut m = master.conn();
        assert!(m.cmd(&["SET", "streamed", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        let held = replica.dir.join("failpoint.save-applying.1");
        assert!(!held.exists(), "{io}");
        assert!(!matches!(r.cmd(&["BGSAVE"]), V::Err(_)), "{io}");
        wait_until("the save to hold the applier's lock", || held.exists());
        let replies = in_exec(&replica, &["CLUSTER", "RESET", "SOFT"]);
        assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        assert!(held.exists(), "{io}: EXEC answered with the save held");
        assert_eq!(r.info("replication", "role"), "master", "{io}");
        // Alone now, it serves every slot once it takes them; until the
        // promotion completes it refuses writes.
        assert!(
            r.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).ok(),
            "{io}"
        );
        assert!(!r.cmd(&["SET", "early", "1"]).ok(), "{io}");
        std::fs::remove_file(&held).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !r.cmd(&["SET", "after", "1"]).ok() {
            assert!(
                Instant::now() < deadline,
                "{io}: the promotion did not complete:\n{}",
                replica.log()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(r.info("replication", "role"), "master", "{io}");
    }
}

// ── Around a promotion left to its thread ───────────────────────────────────────

/// `CLUSTER REPLICATE`, held where it has claimed its epoch, and the bus,
/// whose cluster view names a master this node does not follow yet: one
/// session is started, by the command.
#[test]
fn cluster_replicate_and_the_bus_start_one_session() {
    for io in io_models() {
        let master = Server::start_cluster_node(io, &[]);
        let mut m = master.conn();
        assert!(m.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).ok());
        let master_id = m.cmd(&["CLUSTER", "MYID"]).s().to_string();
        let replica =
            Server::start_cluster_node(io, &[("KIVIDB_TEST_FAILPOINTS", "replica-start")]);
        let mut r = replica.conn();
        assert!(
            r.cmd(&["CLUSTER", "MEET", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        wait_until("the replica to know its master", || {
            matches!(r.cmd(&["CLUSTER", "NODES"]), V::Str(nodes)
                if nodes.lines().any(|l| l.starts_with(&master_id)))
        });
        let mut tx = replica.conn();
        tx.writer
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        send(&mut tx, &["CLUSTER", "REPLICATE", &master_id]);
        let first = replica.dir.join("failpoint.replica-start.1");
        wait_until("CLUSTER REPLICATE to claim its epoch", || first.exists());
        // The bus looks at the cluster view on its ticks meanwhile.
        std::thread::sleep(Duration::from_millis(2500));
        std::fs::remove_file(&first).unwrap();
        let reply = tx.read();
        assert!(reply.ok(), "{io}: {reply:?}");
        std::thread::sleep(Duration::from_millis(2500));
        let second = replica.dir.join("failpoint.replica-start.2");
        let started_twice = second.exists();
        let _ = std::fs::remove_file(&second);
        assert!(
            !started_twice,
            "{io}: the bus started a second session:\n{}",
            replica.log()
        );
        wait_link_up(&mut r);
    }
}

/// A promotion inside `EXEC` that waits for a full sync which then drops the
/// dataset and fails to load the master's: not completed. The node reports
/// itself the replica it is and refuses writes.
#[test]
fn a_promotion_in_exec_is_not_completed_on_a_dataset_the_full_sync_dropped() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        let replica = Server::start_with_conf(
            &["--io-model", io],
            &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit,full-sync-load")],
        );
        let mut r = replica.conn();
        // Keys of its own, which a full sync drops before it loads.
        assert!(r.cmd(&["DEBUG", "POPULATE", "10", "local"]).ok());
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        let mut tx = send_promotion_in_exec(&replica);
        let replies = tx.read();
        assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        std::fs::remove_file(&held).unwrap();
        wait_until("the promotion to be given up", || {
            replica.log().contains("is not completed")
        });
        let mut r = replica.conn();
        assert_eq!(r.info("replication", "role"), "slave", "{io}");
        let set = r.cmd(&["SET", "after", "1"]);
        assert!(
            matches!(&set, V::Err(e) if e.starts_with("READONLY")),
            "{io}: {set:?}"
        );
    }
}

/// `REPLICAOF host port`, outside a transaction, while a promotion asked for
/// inside `EXEC` waits for a full sync: it waits for the full sync, and the
/// node ends up following the new master, whichever of the two goes first.
#[test]
fn replicaof_outside_exec_while_a_promotion_waits_follows_the_new_master() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let other = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        assert!(other.conn().cmd(&["DEBUG", "POPULATE", "50", "other"]).ok());
        let replica = Server::start_with_conf(
            &["--io-model", io],
            &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit")],
        );
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        let mut tx = send_promotion_in_exec(&replica);
        let replies = tx.read();
        assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        let mut re = replica.conn();
        re.writer
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        send(
            &mut re,
            &["REPLICAOF", "127.0.0.1", &other.port.to_string()],
        );
        std::fs::remove_file(&held).unwrap();
        let reply = re.read();
        assert!(reply.ok(), "{io}: {reply:?}");
        let again = replica.dir.join("failpoint.full-sync-commit.2");
        wait_until("the full sync from the new master", || again.exists());
        std::fs::remove_file(&again).unwrap();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_eq!(
            r.info("replication", "master_port"),
            other.port.to_string(),
            "{io}"
        );
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 50, "{io}");
        assert!(!r.cmd(&["SET", "after", "1"]).ok(), "{io}");
    }
}

/// Two promotions inside `EXEC` in a row while a full sync holds
/// `dataset_commit`: both answered, one promotion made after the full sync.
#[test]
fn two_promotions_in_exec_in_a_row_during_a_full_sync() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        let replica = Server::start_with_conf(
            &["--io-model", io],
            &[("KIVIDB_TEST_FAILPOINTS", "full-sync-commit")],
        );
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        let held = replica.dir.join("failpoint.full-sync-commit.1");
        wait_until("the full sync to hold dataset_commit", || held.exists());
        for _ in 0..2 {
            let mut tx = send_promotion_in_exec(&replica);
            let replies = tx.read();
            assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        }
        promotion_waits(&replica, io);
        std::fs::remove_file(&held).unwrap();
        promoted_and_serving(&replica, io);
        let mut r = replica.conn();
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 1001, "{io}");
        assert_eq!(
            replica.log().matches("Promotion completed").count(),
            1,
            "{io}: {}",
            replica.log()
        );
    }
}

/// After a promotion inside `EXEC` that waited for a save, another replica
/// of the old master is continued by the promoted node, and holds what it
/// holds.
#[test]
fn a_replica_is_continued_by_a_node_promoted_after_a_save() {
    for io in io_models() {
        let master = Server::start(&["--io-model", io]);
        let mut m = master.conn();
        assert!(m.cmd(&["DEBUG", "POPULATE", "1000"]).ok());
        let master_port = master.port.to_string();
        let replica = Server::start_with_conf(
            &["--io-model", io, "--replicaof", "127.0.0.1", &master_port],
            &[("KIVIDB_TEST_FAILPOINTS", "save-applying")],
        );
        let other = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &master_port]);
        let mut r = replica.conn();
        let mut o = other.conn();
        wait_link_up(&mut r);
        wait_link_up(&mut o);
        assert!(m.cmd(&["SET", "streamed", "1"]).ok());
        assert_eq!(m.cmd(&["WAIT", "2", "10000"]).i(), 2, "{io}");
        let held = replica.dir.join("failpoint.save-applying.1");
        assert!(!matches!(r.cmd(&["BGSAVE"]), V::Err(_)), "{io}");
        wait_until("the save to hold the applier's lock", || held.exists());
        let mut tx = send_promotion_in_exec(&replica);
        let replies = tx.read();
        assert!(replies.arr()[0].ok(), "{io}: {replies:?}");
        std::fs::remove_file(&held).unwrap();
        promoted_and_serving(&replica, io);
        let mut r = replica.conn();
        assert!(
            o.cmd(&["REPLICAOF", "127.0.0.1", &replica.port.to_string()])
                .ok()
        );
        wait_link_up(&mut o);
        assert!(r.cmd(&["SET", "on-the-new-master", "1"]).ok());
        assert_eq!(r.cmd(&["WAIT", "1", "10000"]).i(), 1, "{io}");
        assert_same_dataset(&mut r, &mut o);
        assert_eq!(
            r.stat("sync_partial_ok"),
            1,
            "{io}: continued, not sent everything"
        );
        assert_eq!(r.stat("sync_full"), 0, "{io}");
    }
}

// ── A save on a replica ─────────────────────────────────────────────────────

/// While a background save on a replica writes its snapshot, the stream goes
/// on being applied and clients are answered, one that runs a transaction
/// among them. The point saved beside the dump is the one the dump was
/// captured at: a replica killed after it continues from there, and every
/// write made during the save is applied once.
#[test]
fn a_replica_serves_its_clients_while_it_saves() {
    for io in io_models() {
        for aof in [false, true] {
            let what = format!("{io}, aof={aof}");
            let master = Server::start(&["--io-model", io]);
            let port = master.port.to_string();
            let mut args = vec!["--io-model", io, "--replicaof", "127.0.0.1", &port];
            if aof {
                args.push("--aof");
            }
            let mut replica =
                Server::start_with_env(&args, &[("KIVIDB_TEST_FAILPOINTS", "snapshot-writing")]);
            let holder = Holder::releasing(&replica.dir);
            let mut m = master.conn();
            let mut r = replica.conn();
            wait_link_up(&mut r);
            write_batch(&mut m, 0, 20);
            assert_same_dataset(&mut m, &mut r);

            let (mut transaction, mut other) = (replica.conn(), answered_conn(&replica));
            assert!(transaction.cmd(&["MULTI"]).ok());
            assert_eq!(transaction.cmd(&["GET", "counter"]).s(), "QUEUED");
            holder.hold();
            assert!(!matches!(r.cmd(&["BGSAVE"]), V::Err(_)), "{what}");
            wait_until("the save to write its snapshot", || {
                std::fs::read_dir(&replica.dir).unwrap().flatten().any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("failpoint.snapshot-writing.")
                })
            });

            // A write of one key, then a transaction, which the applier
            // takes the command gate for in the two ways it does.
            write_batch(&mut m, 1, 1);
            std::thread::sleep(Duration::from_millis(300));
            send_only(&mut transaction, &["EXEC"]);
            let answered = replied_within(&mut transaction, Duration::from_secs(5));
            send_only(&mut other, &["GET", "counter"]);
            let served = replied_within(&mut other, Duration::from_secs(5));
            assert!(
                answered && served,
                "{what}: during the save, EXEC answered: {answered}, another client's GET: \
                 {served}"
            );
            assert!(matches!(transaction.read(), V::Arr(_)));
            assert!(matches!(other.read(), V::Str(_)));
            assert!(m.cmd(&["MULTI"]).ok());
            for _ in 0..3 {
                m.cmd(&["INCR", "counter"]);
            }
            assert!(matches!(m.cmd(&["EXEC"]), V::Arr(_)));
            write_batch(&mut m, 2, 20);
            assert_same_dataset(&mut m, &mut other);
            assert_eq!(
                other.info("persistence", "rdb_bgsave_in_progress"),
                "1",
                "{what}: the save was held all the while"
            );

            holder.release();
            wait_until("the save to end", || {
                other.info("persistence", "rdb_bgsave_in_progress") == "0"
            });
            assert_eq!(other.info("persistence", "rdb_last_bgsave_status"), "ok");
            assert!(replica.dir.join("dump.kdb.repl").exists(), "{what}");
            drop((r, transaction, other));

            // Killed, so that nothing is saved again: with no AOF it comes
            // back as the dump, and goes on from the point beside it.
            let full = m.stat("sync_full");
            replica.kill();
            write_batch(&mut m, 3, 5);
            replica.restart();
            let mut r = replica.conn();
            wait_link_up(&mut r);
            assert_same_dataset(&mut m, &mut r);
            if !aof {
                assert_eq!(m.stat("sync_full"), full, "{what}: {}", replica.log());
            }
        }
    }
}

fn assert_same_digests(master: &mut Conn, replica: &mut Conn, keys: &[(String, V, V, V)]) {
    for (key, _, _, _) in keys {
        assert_eq!(
            digest_of(master, key),
            digest_of(replica, key),
            "digest mismatch for key {key}"
        );
    }
}

fn no_aof_cleanly_restarted_master_continues_its_replicas(io_model: &str) {
    let mut master = Server::start(&["--io-model", io_model]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--io-model", io_model]);
    let mut m = master.conn();
    let mut r = replica.conn();
    write_batch(&mut m, 0, 60);
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    let replid = m.info("replication", "master_replid");
    drop((m, r));

    // First clean SHUTDOWN SAVE: master writes dump.kdb.repl (no-aof).
    replica.shutdown();
    master.shutdown();
    assert!(
        master.dir.join("dump.kdb.repl").exists(),
        "{io_model}: master SHUTDOWN SAVE without AOF should write dump.kdb.repl"
    );

    // Master restarts: consumes dump.kdb.repl durably before opening listener,
    // keeps the saved ID as master_replid2 under a fresh master_replid, and
    // continues its replica without a full sync.
    master.restart_master(&mut [&mut replica]);
    assert!(
        !master.dir.join("dump.kdb.repl").exists(),
        "{io_model}: master startup should invalidate dump.kdb.repl"
    );
    let mut m = master.conn();
    let replid_after_first = m.info("replication", "master_replid");
    assert_ne!(replid_after_first, replid, "{io_model}");
    assert_eq!(
        m.info("replication", "master_replid2"),
        replid,
        "{io_model}"
    );
    write_batch(&mut m, 1, 20);
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 0, "{io_model}: {}", replica.log());
    assert_eq!(m.stat("sync_partial_ok"), 1, "{io_model}");
    let keys = every_key(&mut m);
    assert_same_digests(&mut m, &mut r, &keys);
    drop((m, r));

    // Second clean restart in a row must still continue with +CONTINUE.
    replica.shutdown();
    master.shutdown();
    assert!(master.dir.join("dump.kdb.repl").exists());
    master.restart_master(&mut [&mut replica]);
    assert!(!master.dir.join("dump.kdb.repl").exists());
    let mut m = master.conn();
    let replid_after_second = m.info("replication", "master_replid");
    assert_ne!(replid_after_second, replid_after_first, "{io_model}");
    assert_eq!(
        m.info("replication", "master_replid2"),
        replid_after_first,
        "{io_model}"
    );
    write_batch(&mut m, 2, 20);
    replica.restart();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(m.stat("sync_full"), 0, "{io_model}: {}", replica.log());
    assert_eq!(m.stat("sync_partial_ok"), 1, "{io_model}");
    let keys = every_key(&mut m);
    assert_same_digests(&mut m, &mut r, &keys);
}

#[test]
fn no_aof_cleanly_restarted_master_continues_its_replicas_on_tokio() {
    no_aof_cleanly_restarted_master_continues_its_replicas("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn no_aof_cleanly_restarted_master_continues_its_replicas_on_io_uring() {
    no_aof_cleanly_restarted_master_continues_its_replicas("uring");
}

#[test]
fn no_aof_unsafe_master_restarts_always_force_full_sync() {
    // 1. kill -9 without a preceding clean shutdown.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&[
            "--replicaof",
            "127.0.0.1",
            &port,
            "--replica-full-sync-guard",
            "off",
        ]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 30);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        let replid = m.info("replication", "master_replid");
        drop((m, r));

        master.kill();
        master.restart_master(&mut [&mut replica]);
        let mut m = master.conn();
        assert_ne!(m.info("replication", "master_replid"), replid);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }

    // 2. Clean SHUTDOWN SAVE, restart, additional writes, then kill -9.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 30);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        let replid = m.info("replication", "master_replid");
        drop((m, r));

        replica.shutdown();
        master.shutdown();
        master.restart_master(&mut [&mut replica]);
        assert!(!master.dir.join("dump.kdb.repl").exists());
        let mut m = master.conn();
        let replid2 = m.info("replication", "master_replid");
        assert_ne!(replid2, replid);
        assert_eq!(m.info("replication", "master_replid2"), replid);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        write_batch(&mut m, 1, 20);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        drop((m, r));

        master.kill();
        master.restart_master(&mut [&mut replica]);
        let mut m = master.conn();
        assert_ne!(m.info("replication", "master_replid"), replid2);
        assert_ne!(m.info("replication", "master_replid"), replid);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }

    // 3. BGSAVE followed by writes and kill -9 must not continue.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 30);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        let replid = m.info("replication", "master_replid");
        assert!(m.cmd(&["BGSAVE"]).s().contains("Background"));
        wait_until("BGSAVE to finish", || {
            m.info("persistence", "rdb_bgsave_in_progress") == "0"
                && m.info("persistence", "rdb_changes_since_last_save") == "0"
        });
        assert!(!master.dir.join("dump.kdb.repl").exists());

        write_batch(&mut m, 2, 20);
        wait_link_up(&mut r);
        drop((m, r));

        master.kill();
        master.restart_master(&mut [&mut replica]);
        let mut m = master.conn();
        assert_ne!(m.info("replication", "master_replid"), replid);
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }
}

#[test]
fn no_aof_master_point_rejects_mismatched_dir_dump_and_ahead_replica() {
    // 1. Restart with a different --dir forces full sync.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&[
            "--replicaof",
            "127.0.0.1",
            &port,
            "--replica-full-sync-guard",
            "off",
        ]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 20);
        wait_link_up(&mut r);
        let replid = m.info("replication", "master_replid");
        drop((m, r));

        replica.shutdown();
        master.shutdown();
        let old_dir = master.dir.clone();
        master.dir = tempfile::tempdir().unwrap().keep();
        let _ = std::fs::remove_dir_all(old_dir);
        master.restart_master(&mut [&mut replica]);

        let mut m = master.conn();
        assert_ne!(m.info("replication", "master_replid"), replid);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }

    // 2. Dump copied from another node (fingerprint mismatch) forces full sync.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 20);
        wait_link_up(&mut r);
        let replid = m.info("replication", "master_replid");
        drop((m, r));

        let mut other = Server::start(&[]);
        let mut o = other.conn();
        write_batch(&mut o, 9, 40);
        drop(o);
        other.shutdown();

        replica.shutdown();
        master.shutdown();
        std::fs::copy(other.dir.join("dump.kdb"), master.dir.join("dump.kdb")).unwrap();
        master.restart_master(&mut [&mut replica]);

        let mut m = master.conn();
        assert_ne!(m.info("replication", "master_replid"), replid);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }

    // 3. Resync file replaced without replacing the dump forces full sync.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 20);
        wait_link_up(&mut r);
        let replid = m.info("replication", "master_replid");
        drop((m, r));

        replica.shutdown();
        master.shutdown();
        let fake_id = "c".repeat(40);
        std::fs::write(
            master.dir.join("dump.kdb.repl"),
            format!("kividb-resync 2\n{fake_id}\n999\n0\n1\n2\nmaster\n"),
        )
        .unwrap();
        master.restart_master(&mut [&mut replica]);

        let mut m = master.conn();
        let new_id = m.info("replication", "master_replid");
        assert_ne!(new_id, replid);
        assert_ne!(new_id, fake_id);
        assert_eq!(m.info("replication", "master_repl_offset"), "0");
        write_batch(&mut m, 1, 5);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
    }

    // 4. A replica whose offset is ahead of the restarted master's point gets a full sync.
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 20);
        wait_link_up(&mut r);
        drop((m, r));

        // Save an older clean snapshot + resync point (at offset N).
        master.shutdown();
        let saved_dump = std::fs::read(master.dir.join("dump.kdb")).unwrap();
        let saved_repl = std::fs::read(master.dir.join("dump.kdb.repl")).unwrap();
        master.restart_master(&mut [&mut replica]);

        // Advance both master and replica past N.
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 1, 40);
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        drop((m, r));

        // Restore the older snapshot + resync pair on master; replica is now ahead of N.
        replica.shutdown();
        master.kill();
        std::fs::write(master.dir.join("dump.kdb"), &saved_dump).unwrap();
        std::fs::write(master.dir.join("dump.kdb.repl"), &saved_repl).unwrap();
        master.restart_master(&mut [&mut replica]);

        let mut m = master.conn();
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }

    // 4b. Replica ahead of the restored master point, and the restarted master
    // first writes past the replica's offset before the replica reconnects: a
    // full sync all the same. (That the old stream is continued up to the saved
    // offset only, `replication`'s own tests say.)
    {
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 20);
        wait_link_up(&mut r);
        drop((m, r));

        // Save an older clean snapshot + resync point (at offset N).
        master.shutdown();
        let saved_dump = std::fs::read(master.dir.join("dump.kdb")).unwrap();
        let saved_repl = std::fs::read(master.dir.join("dump.kdb.repl")).unwrap();
        master.restart_master(&mut [&mut replica]);

        // Advance both master and replica past N.
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 1, 40);
        wait_link_up(&mut r);
        let replica_offset: u64 = r.info("replication", "slave_repl_offset").parse().unwrap();
        assert_same_dataset(&mut m, &mut r);
        drop((m, r));

        // Restore the older snapshot + resync pair on master; write past
        // replica_offset before the replica reconnects.
        replica.shutdown();
        master.kill();
        std::fs::write(master.dir.join("dump.kdb"), &saved_dump).unwrap();
        std::fs::write(master.dir.join("dump.kdb.repl"), &saved_repl).unwrap();
        master.restart_master(&mut [&mut replica]);

        let mut m = master.conn();
        write_batch(&mut m, 2, 120);
        let master_offset: u64 = m.info("replication", "master_repl_offset").parse().unwrap();
        assert!(master_offset > replica_offset);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        assert_eq!(m.stat("sync_full"), 1);
    }

    // 5. Starting with replicaof set invalidates any no-aof master point.
    {
        let mut upstream = Server::start(&[]);
        let mut u = upstream.conn();
        write_batch(&mut u, 5, 10);
        drop(u);
        let mut master = Server::start(&[]);
        let port = master.port.to_string();
        let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
        let mut m = master.conn();
        let mut r = replica.conn();
        write_batch(&mut m, 0, 20);
        wait_link_up(&mut r);
        let replid = m.info("replication", "master_replid");
        drop((m, r));

        replica.shutdown();
        master.shutdown();
        assert!(master.dir.join("dump.kdb.repl").exists());

        // Start `master` with --replicaof set: it must sync as a slave rather
        // than resume the saved master point.
        let upstream_port = upstream.port.to_string();
        let saved_args = master.args.clone();
        master.args = vec!["--replicaof".into(), "127.0.0.1".into(), upstream_port];
        master.restart();
        {
            let mut m = master.conn();
            wait_link_up(&mut m);
            assert_eq!(m.info("replication", "role"), "slave");
        }
        master.shutdown();

        // When restarted as a master afterwards, it must not keep the old master ID.
        master.args = saved_args;
        master.restart_master(&mut [&mut replica]);
        let mut m = master.conn();
        assert_ne!(m.info("replication", "master_replid"), replid);
        replica.restart();
        let mut r = replica.conn();
        wait_link_up(&mut r);
        assert_same_dataset(&mut m, &mut r);
        upstream.kill();
    }
}

/// Keys, fields and members whose time ran out while a master without the AOF was
/// down go once its stream is live, not before: a replica that stayed up and is
/// continued is told of each, and has what is written to them after.
fn what_expired_while_a_master_was_down_goes_on_its_replicas_too(io_model: &str) {
    let mut master = Server::start(&["--io-model", io_model]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port, "--io-model", io_model]);
    let mut m = master.conn();
    for i in 0..300 {
        let (key, hash) = (format!("n{i}"), format!("h{i}"));
        m.cmd(&["SET", &key, "5", "PX", "1500"]);
        m.cmd(&["HSET", &hash, "n", "5", "stays", "1"]);
        m.cmd(&["HPEXPIRE", &hash, "1500", "FIELDS", "1", "n"]);
    }
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    drop((m, r));
    master.shutdown();
    std::thread::sleep(Duration::from_millis(1600));
    // Held for long enough for a sweep before the stream goes on.
    master.env = vec![("KIVIDB_TEST_FAILPOINTS".into(), "master-resuming".into())];
    let held = master.dir.join("failpoint.master-resuming.1");
    let release = std::thread::spawn(move || {
        wait_until("the start to be held", || held.exists());
        std::thread::sleep(Duration::from_millis(700));
        std::fs::remove_file(held).unwrap();
    });
    master.restart_master(&mut [&mut replica]);
    release.join().unwrap();
    let mut m = master.conn();
    let mut r = replica.conn();
    wait_link_up(&mut r);
    for i in 0..300 {
        assert_eq!(m.cmd(&["INCR", &format!("n{i}")]).i(), 1);
        assert_eq!(m.cmd(&["HINCRBY", &format!("h{i}"), "n", "1"]).i(), 1);
    }
    assert_same_dataset(&mut m, &mut r);
    assert_eq!(r.cmd(&["GET", "n7"]).s(), "1", "{io_model}");
    assert_eq!(r.cmd(&["HGET", "h7", "n"]).s(), "1", "{io_model}");
    assert_eq!(m.stat("sync_full"), 0, "{io_model}: {}", replica.log());
}

#[test]
fn what_expired_while_a_master_was_down_goes_on_its_replicas_too_on_tokio() {
    what_expired_while_a_master_was_down_goes_on_its_replicas_too("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn what_expired_while_a_master_was_down_goes_on_its_replicas_too_on_io_uring() {
    what_expired_while_a_master_was_down_goes_on_its_replicas_too("uring");
}

/// The point of a shutdown's save goes with its dump: once a rewrite has put
/// another in its place, a start does not go on from it, however alike the two are.
#[test]
fn a_rewrite_takes_the_point_of_the_dump_it_replaces() {
    let mut master = Server::start(&[]);
    let port = master.port.to_string();
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut m = master.conn();
    m.cmd(&["SET", "big", &"x".repeat(1 << 20)]);
    let mut r = replica.conn();
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
    drop((m, r));
    replica.shutdown();
    master.shutdown();
    let point = master.dir.join("dump.kdb.repl");
    assert!(point.exists());
    master
        .args
        .extend(["--appendonly", "yes"].map(String::from));
    master.restart_master(&mut [&mut replica]);
    let mut m = master.conn();
    // The same length, and the same beginning and end.
    m.cmd(&["SETRANGE", "big", "500000", "CHANGED"]);
    m.cmd(&["BGREWRITEAOF"]);
    wait_until("the rewrite", || {
        m.info("persistence", "aof_last_rewrite_time_ms") != "-1"
    });
    assert!(!point.exists());
    drop(m);
    master.kill();
    master.restart_master(&mut [&mut replica]);
    replica.restart();
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_link_up(&mut r);
    assert_same_dataset(&mut m, &mut r);
}
