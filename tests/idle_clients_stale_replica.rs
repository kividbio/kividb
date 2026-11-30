#![allow(clippy::disallowed_methods)]
// tests/idle_clients_stale_replica.rs
//
// `timeout` closes a client idle for longer, and leaves alone the clients
// Redis leaves alone: blocked in a command, subscribed, monitoring, and the
// links between a master and its replica (#1105). `tcp-keepalive` turns on
// the kernel's keepalive on each client connection accepted (#1105).
// `replica-serve-stale-data no` has a replica whose link to its master is
// down answer `-MASTERDOWN`, except to the commands Redis answers then, and
// in a transaction (#1106).
//
// Every test runs a real `kividb` on each I/O model there is: tokio
// everywhere, and io_uring as well on Linux.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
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

fn s(text: &str) -> V {
    V::Str(text.to_string())
}

const MASTERDOWN: &str =
    "MASTERDOWN Link with MASTER is down and replica-serve-stale-data is set to 'no'.";

fn masterdown() -> V {
    V::Err(MASTERDOWN.to_string())
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let writer = stream.try_clone().unwrap();
                return Self {
                    reader: BufReader::new(stream),
                    writer,
                };
            }
            assert!(Instant::now() < deadline, "could not connect to {port}");
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn send(&mut self, args: &[&str]) {
        self.writer.write_all(&request(args)).unwrap();
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        self.send(args);
        self.read()
    }

    fn read(&mut self) -> V {
        let mut line = String::new();
        if let Err(e) = self.reader.read_line(&mut line) {
            panic!("no reply: {e}");
        }
        let line = line.trim_end_matches(['\r', '\n']);
        assert!(!line.is_empty(), "the connection was closed");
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
            "*" | ">" => {
                let n: i64 = rest.parse().unwrap();
                if n < 0 {
                    return V::Nil;
                }
                V::Arr((0..n).map(|_| self.read()).collect())
            }
            "%" => {
                let n: i64 = rest.parse().unwrap();
                V::Arr((0..2 * n).map(|_| self.read()).collect())
            }
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        }
    }

    /// Whether the server has closed the connection: a `PING` sent finds
    /// the end of it, not a reply.
    fn closed(&mut self) -> bool {
        if self.writer.write_all(&request(&["PING"])).is_err() {
            return true;
        }
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => true,
            Ok(_) => false,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::ConnectionReset
                        | ErrorKind::ConnectionAborted
                        | ErrorKind::BrokenPipe
                ) =>
            {
                true
            }
            Err(e) => panic!("neither a reply nor the end of the connection: {e}"),
        }
    }

    /// The port this client's end of the connection has.
    fn local_port(&self) -> u16 {
        self.writer.local_addr().unwrap().port()
    }
}

fn request(args: &[&str]) -> Vec<u8> {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        buf.extend_from_slice(a.as_bytes());
        buf.extend_from_slice(b"\r\n");
    }
    buf
}

// ── The server: one for each test and I/O model ───────────────────────────────

/// Whether nothing has `port`, asked with a socket that is bound and never
/// listens (see `tests/uring.rs`).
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

/// A port nothing listens on, outside the range handed to outgoing
/// connections.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        let from = (std::process::id() as u16).wrapping_mul(43);
        let port = 10_000 + from.wrapping_add(step) % 20_000;
        if port_is_free(port) {
            return port;
        }
    }
}

/// The I/O models to run each test on: both, where io_uring exists — or the
/// one `KIVIDB_TEST_IO_MODEL` names.
fn io_models() -> &'static [&'static str] {
    match std::env::var("KIVIDB_TEST_IO_MODEL").as_deref() {
        Ok("tokio") => &["tokio"],
        Ok("uring") => &["uring"],
        _ if cfg!(target_os = "linux") => &["tokio", "uring"],
        _ => &["tokio"],
    }
}

struct Server {
    port: u16,
    child: Child,
}

impl Server {
    fn start(io: &str, extra: &[&str]) -> Self {
        let dir: PathBuf = tempfile::tempdir().unwrap().keep();
        let port = free_port();
        let log = std::fs::File::create(dir.join("server.log")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(&dir)
            .args([
                "--port",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
                "--io-model",
                io,
                "--threads",
                "2",
                "--configfile",
                "kividb.conf",
            ])
            .args(extra)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, child };
        assert_eq!(server.conn().cmd(&["PING"]), s("PONG"));
        // A test of the io_uring loop that ran on the other one would prove
        // nothing: the server says which it is running.
        if io == "uring" {
            let log = std::fs::read_to_string(dir.join("server.log")).unwrap();
            assert!(log.contains("I/O model      : io_uring"), "{log}");
        }
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn config_get(c: &mut Conn, name: &str) -> V {
    match c.cmd(&["CONFIG", "GET", name]) {
        V::Arr(pair) if pair.len() == 2 => pair[1].clone(),
        other => panic!("CONFIG GET {name}: {other:?}"),
    }
}

/// `INFO replication`'s `field`.
fn replication_field(c: &mut Conn, field: &str) -> String {
    let V::Str(info) = c.cmd(&["INFO", "replication"]) else {
        panic!("INFO replication");
    };
    info.lines()
        .find_map(|line| line.strip_prefix(&format!("{field}:")))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn wait_for_link(c: &mut Conn, status: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while replication_field(c, "master_link_status") != status {
        assert!(
            Instant::now() < deadline,
            "master_link_status never became {status}"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

/// Wait `secs` seconds, keeping `active` busy meanwhile with a `PING` every
/// half second.
fn wait_keeping_busy(secs: u64, active: &mut [&mut Conn]) {
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        thread::sleep(Duration::from_millis(500));
        for c in active.iter_mut() {
            assert_eq!(c.cmd(&["PING"]), s("PONG"));
        }
    }
}

// ── timeout ───────────────────────────────────────────────────────────────────

/// A client idle for longer than `timeout` is closed, one in a transaction
/// or watching a key too, as in Redis; one that keeps sending is not.
#[test]
fn an_idle_client_is_closed_and_an_active_one_is_kept() {
    for io in io_models() {
        let server = Server::start(io, &["--timeout", "1"]);
        let mut admin = server.conn();
        assert_eq!(config_get(&mut admin, "timeout"), s("1"), "{io}");
        let mut idle = server.conn();
        assert_eq!(idle.cmd(&["PING"]), s("PONG"));
        let mut in_multi = server.conn();
        assert_eq!(in_multi.cmd(&["MULTI"]), s("OK"));
        assert_eq!(in_multi.cmd(&["SET", "k", "v"]), s("QUEUED"));
        let mut watching = server.conn();
        assert_eq!(watching.cmd(&["WATCH", "k"]), s("OK"));
        let mut active = server.conn();
        wait_keeping_busy(5, &mut [&mut active, &mut admin]);
        assert!(idle.closed(), "{io}: an idle client");
        assert!(in_multi.closed(), "{io}: a client in MULTI");
        assert!(watching.closed(), "{io}: a client watching a key");
        assert!(!active.closed(), "{io}: an active client");
        // The transaction closed with its client never ran.
        assert_eq!(admin.cmd(&["EXISTS", "k"]), V::Int(0), "{io}");
    }
}

/// A client blocked in a command, a subscriber (RESP2 and RESP3) and a
/// `MONITOR` are not closed however long they wait, as in Redis.
#[test]
fn blocked_subscribed_and_monitoring_clients_are_kept() {
    for io in io_models() {
        let server = Server::start(io, &["--timeout", "1"]);
        let mut admin = server.conn();
        let mut blocked = server.conn();
        blocked.send(&["BLPOP", "list", "0"]);
        let mut sub2 = server.conn();
        assert_eq!(
            sub2.cmd(&["SUBSCRIBE", "ch"]),
            V::Arr(vec![s("subscribe"), s("ch"), V::Int(1)])
        );
        let mut sub3 = server.conn();
        assert!(matches!(sub3.cmd(&["HELLO", "3"]), V::Arr(_)));
        assert_eq!(
            sub3.cmd(&["SUBSCRIBE", "ch"]),
            V::Arr(vec![s("subscribe"), s("ch"), V::Int(1)])
        );
        let mut monitor = server.conn();
        assert_eq!(monitor.cmd(&["MONITOR"]), s("OK"));
        wait_keeping_busy(5, &mut [&mut admin]);
        // Each of them is still connected, and gets what it waited for.
        assert_eq!(admin.cmd(&["LPUSH", "list", "a"]), V::Int(1));
        assert_eq!(blocked.read(), V::Arr(vec![s("list"), s("a")]), "{io}");
        assert_eq!(admin.cmd(&["PUBLISH", "ch", "m"]), V::Int(2), "{io}");
        let message = V::Arr(vec![s("message"), s("ch"), s("m")]);
        assert_eq!(sub2.read(), message, "{io}");
        assert_eq!(sub3.read(), message, "{io}");
        let V::Str(line) = monitor.read() else {
            panic!("{io}: MONITOR");
        };
        assert!(
            line.contains("\"PING\"") || line.contains("LPUSH"),
            "{io}: {line}"
        );
        // The client that was blocked is a client like any other once it
        // has been answered.
        assert_eq!(blocked.cmd(&["PING"]), s("PONG"), "{io}");
        wait_keeping_busy(5, &mut [&mut admin]);
        assert!(blocked.closed(), "{io}: idle once answered");
    }
}

/// `CONFIG SET timeout` applies to the clients already connected, and 0
/// turns it off again.
#[test]
fn config_set_timeout_applies_at_once() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut admin = server.conn();
        assert_eq!(config_get(&mut admin, "timeout"), s("0"), "{io}");
        let mut idle = server.conn();
        assert_eq!(idle.cmd(&["PING"]), s("PONG"));
        wait_keeping_busy(3, &mut [&mut admin]);
        assert!(!idle.closed(), "{io}: no timeout set");
        assert_eq!(admin.cmd(&["CONFIG", "SET", "timeout", "1"]), s("OK"));
        wait_keeping_busy(4, &mut [&mut admin]);
        assert!(idle.closed(), "{io}: timeout 1");
        assert_eq!(admin.cmd(&["CONFIG", "SET", "timeout", "0"]), s("OK"));
        let mut idle = server.conn();
        assert_eq!(idle.cmd(&["PING"]), s("PONG"));
        wait_keeping_busy(3, &mut [&mut admin]);
        assert!(!idle.closed(), "{io}: timeout 0 again");
        // Redis's range and words.
        for (value, why) in [
            ("-1", "argument must be between 0 and 2147483647 inclusive"),
            (
                "2147483648",
                "argument must be between 0 and 2147483647 inclusive",
            ),
        ] {
            for name in ["timeout", "tcp-keepalive"] {
                assert_eq!(
                    admin.cmd(&["CONFIG", "SET", name, value]),
                    V::Err(format!(
                        "ERR CONFIG SET failed (possibly related to argument '{name}') - {why}"
                    )),
                    "{io}: {name} {value}"
                );
            }
        }
        assert_eq!(config_get(&mut admin, "timeout"), s("0"), "{io}");
        assert_eq!(config_get(&mut admin, "tcp-keepalive"), s("300"), "{io}");
    }
}

/// Neither end of a master's link to its replica is closed by `timeout`,
/// on either server, and what the master writes still reaches the replica.
/// The master's `repl-timeout` is shorter than the wait too: a replica,
/// which has sent `REPLCONF` and then `PSYNC`, is not held to it.
#[test]
fn the_links_between_a_master_and_its_replica_are_kept() {
    for io in io_models() {
        let master = Server::start(io, &["--timeout", "1", "--repl-timeout", "2"]);
        let replica = Server::start(io, &["--timeout", "1"]);
        let mut m = master.conn();
        let mut r = replica.conn();
        assert_eq!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]),
            s("OK")
        );
        wait_for_link(&mut r, "up");
        let link_of = |r: &mut Conn| r.cmd(&["CLIENT", "LIST", "TYPE", "master"]);
        let before = link_of(&mut r);
        let replica_of = |m: &mut Conn| m.cmd(&["CLIENT", "LIST", "TYPE", "replica"]);
        let replica_before = replica_of(&mut m);
        wait_keeping_busy(5, &mut [&mut m, &mut r]);
        assert_eq!(
            replication_field(&mut r, "master_link_status"),
            "up",
            "{io}"
        );
        let ids = |list: &V| -> Vec<String> {
            let V::Str(text) = list else {
                panic!("CLIENT LIST: {list:?}");
            };
            text.lines()
                .map(|line| line.split(' ').next().unwrap_or_default().to_string())
                .collect()
        };
        assert_eq!(
            ids(&link_of(&mut r)),
            ids(&before),
            "{io}: the replica's link"
        );
        assert_eq!(
            ids(&replica_of(&mut m)),
            ids(&replica_before),
            "{io}: the master's replica"
        );
        assert_eq!(m.cmd(&["SET", "k", "after"]), s("OK"));
        let deadline = Instant::now() + Duration::from_secs(10);
        while r.cmd(&["GET", "k"]) != s("after") {
            assert!(Instant::now() < deadline, "{io}: the write never arrived");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Whether `CLIENT LIST`, which leaves every client's idle time alone,
/// lists the client whose end of the connection is `c`.
fn listed(admin: &mut Conn, c: &Conn) -> bool {
    let V::Str(list) = admin.cmd(&["CLIENT", "LIST"]) else {
        panic!("CLIENT LIST");
    };
    let addr = format!(" addr=127.0.0.1:{} ", c.local_port());
    list.lines().any(|line| line.contains(&addr))
}

/// A replica in its handshake (it has sent `REPLCONF`) is not closed by
/// `timeout` while it is silent before its `PSYNC`, as after `+DIGEST`,
/// when it works out its dataset's fingerprint, for as long as
/// `repl-timeout`; a client that has not sent one is. Silent for longer
/// than `repl-timeout` as well, it is closed.
#[test]
fn a_replica_in_its_handshake_is_kept_for_repl_timeout() {
    for io in io_models() {
        let server = Server::start(io, &["--timeout", "1", "--repl-timeout", "5"]);
        let mut admin = server.conn();
        let mut handshaking = server.conn();
        assert_eq!(
            handshaking.cmd(&["REPLCONF", "listening-port", "7777"]),
            s("OK")
        );
        assert_eq!(handshaking.cmd(&["REPLCONF", "capa", "psync2"]), s("OK"));
        let mut idle = server.conn();
        assert_eq!(idle.cmd(&["PING"]), s("PONG"));
        wait_keeping_busy(3, &mut [&mut admin]);
        assert!(idle.closed(), "{io}: an idle client");
        assert!(
            listed(&mut admin, &handshaking),
            "{io}: a replica in its handshake, within repl-timeout"
        );
        wait_keeping_busy(5, &mut [&mut admin]);
        assert!(
            !listed(&mut admin, &handshaking),
            "{io}: a replica in its handshake, past repl-timeout"
        );
        assert!(handshaking.closed(), "{io}: a replica in its handshake");
    }
}

// ── tcp-keepalive ─────────────────────────────────────────────────────────────

/// What `ss` says of the server's end of client connection `c`: its keepalive
/// timer, if it has one. `None` where there is no `ss` to ask.
fn keepalive_timer(server_port: u16, c: &Conn) -> Option<String> {
    let filter = format!("( sport = :{server_port} and dport = :{} )", c.local_port());
    let out = Command::new("ss")
        .args(["-tnoH", "state", "established", &filter])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!text.trim().is_empty(), "ss found no connection: {filter}");
    Some(
        text.split_whitespace()
            .find(|word| word.starts_with("timer:("))
            .unwrap_or_default()
            .to_string(),
    )
}

/// Each accepted connection has the kernel's keepalive on, after
/// `tcp-keepalive` seconds of silence: 300 unless set. A `CONFIG SET`
/// applies to the connections accepted after it, as in Redis; 0 leaves it
/// off. Read back with `ss`, so on Linux only.
#[test]
fn accepted_connections_have_keepalive_as_tcp_keepalive_says() {
    if !cfg!(target_os = "linux") {
        return;
    }
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut admin = server.conn();
        assert_eq!(config_get(&mut admin, "tcp-keepalive"), s("300"), "{io}");
        let mut first = server.conn();
        assert_eq!(first.cmd(&["PING"]), s("PONG"));
        let Some(timer) = keepalive_timer(server.port, &first) else {
            eprintln!("{io}: no `ss` here: the keepalive timers were not read back (skipped)");
            continue;
        };
        // 300 s: shown in minutes, as `4min59sec`.
        assert!(
            timer.starts_with("timer:(keepalive,") && timer.contains("min"),
            "{io}: {timer}"
        );
        assert_eq!(admin.cmd(&["CONFIG", "SET", "tcp-keepalive", "9"]), s("OK"));
        let mut second = server.conn();
        assert_eq!(second.cmd(&["PING"]), s("PONG"));
        let timer = keepalive_timer(server.port, &second).unwrap();
        assert!(
            timer.starts_with("timer:(keepalive,") && !timer.contains("min"),
            "{io}: {timer}"
        );
        // The connection accepted before keeps what it was given.
        let timer = keepalive_timer(server.port, &first).unwrap();
        assert!(timer.contains("min"), "{io}: {timer}");
        assert_eq!(admin.cmd(&["CONFIG", "SET", "tcp-keepalive", "0"]), s("OK"));
        let mut third = server.conn();
        assert_eq!(third.cmd(&["PING"]), s("PONG"));
        let timer = keepalive_timer(server.port, &third).unwrap();
        assert!(!timer.contains("keepalive"), "{io}: {timer}");
    }
}

// ── replica-serve-stale-data ──────────────────────────────────────────────────

/// A replica with `no` and its link down answers `-MASTERDOWN` to reads,
/// and answers the commands Redis answers then; a write is `-READONLY`
/// first, as in Redis. `REPLICAOF NO ONE` makes it a master that answers
/// everything; `yes` answers from what it has.
#[test]
fn a_replica_with_its_link_down_answers_masterdown() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut r = server.conn();
        assert_eq!(config_get(&mut r, "replica-serve-stale-data"), s("yes"));
        // A master that is not there.
        let nobody = free_port().to_string();
        assert_eq!(r.cmd(&["REPLICAOF", "127.0.0.1", &nobody]), s("OK"));
        assert_eq!(r.cmd(&["GET", "k"]), V::Nil, "{io}: yes");
        assert_eq!(
            r.cmd(&["CONFIG", "SET", "replica-serve-stale-data", "no"]),
            s("OK")
        );
        assert_eq!(config_get(&mut r, "replica-serve-stale-data"), s("no"));
        assert_eq!(config_get(&mut r, "slave-serve-stale-data"), s("no"));
        for refused in [
            &["GET", "k"][..],
            &["PING"],
            &["DBSIZE"],
            &["KEYS", "*"],
            &["SCAN", "0"],
            &["EXISTS", "k"],
            &["WAIT", "0", "0"],
            &["WAITAOF", "0", "0", "0"],
            &["FUNCTION", "LIST"],
            &["MEMORY", "USAGE", "k"],
        ] {
            assert_eq!(r.cmd(refused), masterdown(), "{io}: {refused:?}");
        }
        assert_eq!(
            r.cmd(&["SET", "k", "v"]),
            V::Err("READONLY You can't write against a read only replica.".into()),
            "{io}"
        );
        assert_eq!(r.cmd(&["ECHO", "x"]), s("x"), "{io}");
        assert!(matches!(r.cmd(&["TIME"]), V::Arr(_)), "{io}");
        assert!(matches!(r.cmd(&["ROLE"]), V::Arr(_)), "{io}");
        assert!(matches!(r.cmd(&["INFO", "replication"]), V::Str(_)), "{io}");
        assert!(matches!(r.cmd(&["CLIENT", "ID"]), V::Int(_)), "{io}");
        assert!(matches!(r.cmd(&["COMMAND", "COUNT"]), V::Int(_)), "{io}");
        assert_eq!(r.cmd(&["PUBLISH", "ch", "m"]), V::Int(0), "{io}");
        assert_eq!(r.cmd(&["SELECT", "0"]), s("OK"), "{io}");
        assert!(matches!(r.cmd(&["SLOWLOG", "LEN"]), V::Int(_)), "{io}");
        assert!(matches!(r.cmd(&["OBJECT", "HELP"]), V::Arr(_)), "{io}");
        // In a transaction, as it is queued; the transaction then is
        // discarded.
        assert_eq!(r.cmd(&["MULTI"]), s("OK"));
        assert_eq!(r.cmd(&["GET", "k"]), masterdown(), "{io}");
        assert_eq!(r.cmd(&["ECHO", "a"]), s("QUEUED"), "{io}");
        assert_eq!(
            r.cmd(&["EXEC"]),
            V::Err("EXECABORT Transaction discarded because of previous errors.".into()),
            "{io}"
        );
        assert_eq!(r.cmd(&["MULTI"]), s("OK"));
        assert_eq!(r.cmd(&["ECHO", "a"]), s("QUEUED"), "{io}");
        assert_eq!(r.cmd(&["EXEC"]), V::Arr(vec![s("a")]), "{io}");
        // A subscriber is answered.
        let mut sub = server.conn();
        assert_eq!(
            sub.cmd(&["SUBSCRIBE", "ch"]),
            V::Arr(vec![s("subscribe"), s("ch"), V::Int(1)]),
            "{io}"
        );
        // A master answers everything.
        assert_eq!(r.cmd(&["REPLICAOF", "NO", "ONE"]), s("OK"));
        assert_eq!(r.cmd(&["GET", "k"]), V::Nil, "{io}: a master");
        assert_eq!(r.cmd(&["PING"]), s("PONG"), "{io}: a master");
        // And `yes` answers from what it has.
        assert_eq!(r.cmd(&["REPLICAOF", "127.0.0.1", &nobody]), s("OK"));
        assert_eq!(
            r.cmd(&["GET", "k"]),
            masterdown(),
            "{io}: no, a replica again"
        );
        assert_eq!(
            r.cmd(&["CONFIG", "SET", "replica-serve-stale-data", "yes"]),
            s("OK")
        );
        assert_eq!(r.cmd(&["GET", "k"]), V::Nil, "{io}: yes again");
        assert_eq!(r.cmd(&["PING"]), s("PONG"), "{io}: yes again");
    }
}

/// An ACL user's refusals stay what they are on a replica with `no`:
/// `NOPERM` for what the user may not run, with the link up or down, and
/// across `CONFIG SET` of the setting either way; `MASTERDOWN` only for what
/// the user may run.
#[test]
fn the_acl_refuses_as_before_on_a_replica_that_does_not_serve_stale_data() {
    for io in io_models() {
        let master = Server::start(io, &[]);
        let replica = Server::start(io, &["--replica-serve-stale-data", "no"]);
        let mut m = master.conn();
        let mut admin = replica.conn();
        assert_eq!(
            admin.cmd(&["ACL", "SETUSER", "u", "on", ">p", "~*", "+@all", "-get"]),
            s("OK")
        );
        let mut u = replica.conn();
        assert_eq!(u.cmd(&["AUTH", "u", "p"]), s("OK"));
        let refused = |u: &mut Conn, what: &str| {
            let reply = u.cmd(&["GET", "k"]);
            assert!(
                matches!(&reply, V::Err(e) if e.starts_with("NOPERM")),
                "{io}: {what}: {reply:?}"
            );
        };
        refused(&mut u, "a master");
        // A replica whose link is down.
        let nobody = free_port().to_string();
        assert_eq!(admin.cmd(&["REPLICAOF", "127.0.0.1", &nobody]), s("OK"));
        refused(&mut u, "link down");
        assert_eq!(u.cmd(&["DBSIZE"]), masterdown(), "{io}: link down");
        for flip in ["yes", "no", "yes", "no"] {
            assert_eq!(
                admin.cmd(&["CONFIG", "SET", "replica-serve-stale-data", flip]),
                s("OK")
            );
            refused(&mut u, flip);
            let dbsize = u.cmd(&["DBSIZE"]);
            if flip == "yes" {
                assert!(matches!(dbsize, V::Int(_)), "{io}: {flip}: {dbsize:?}");
            } else {
                assert_eq!(dbsize, masterdown(), "{io}: {flip}");
            }
        }
        // The link up.
        assert_eq!(m.cmd(&["SET", "k", "v"]), s("OK"));
        assert_eq!(
            admin.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]),
            s("OK")
        );
        wait_for_link(&mut admin, "up");
        refused(&mut u, "link up");
        assert!(matches!(u.cmd(&["DBSIZE"]), V::Int(_)), "{io}: link up");
        assert_eq!(admin.cmd(&["GET", "k"]), s("v"), "{io}: link up");
        // A master again.
        assert_eq!(admin.cmd(&["REPLICAOF", "NO", "ONE"]), s("OK"));
        refused(&mut u, "a master again");
    }
}

/// With its link up, a replica with `no` answers as any replica does; when
/// the link goes down it answers `-MASTERDOWN`, an `EXEC` of what was
/// queued while it was up included; once the link is up again it answers
/// again.
#[test]
fn a_replica_answers_again_once_its_link_is_up() {
    for io in io_models() {
        let master = Server::start(io, &[]);
        let replica = Server::start(io, &["--replica-serve-stale-data", "no"]);
        let mut m = master.conn();
        let mut r = replica.conn();
        assert_eq!(config_get(&mut r, "replica-serve-stale-data"), s("no"));
        assert_eq!(m.cmd(&["SET", "k", "v1"]), s("OK"));
        assert_eq!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]),
            s("OK")
        );
        wait_for_link(&mut r, "up");
        assert_eq!(r.cmd(&["GET", "k"]), s("v1"), "{io}: up");
        assert_eq!(r.cmd(&["PING"]), s("PONG"), "{io}: up");
        let mut queued = replica.conn();
        assert_eq!(queued.cmd(&["MULTI"]), s("OK"));
        assert_eq!(queued.cmd(&["GET", "k"]), s("QUEUED"), "{io}");
        // The master asks for a password the replica does not have, and
        // drops it: the replica cannot connect again.
        assert_eq!(m.cmd(&["CONFIG", "SET", "requirepass", "secret"]), s("OK"));
        assert_eq!(m.cmd(&["AUTH", "secret"]), s("OK"));
        assert!(matches!(
            m.cmd(&["CLIENT", "KILL", "TYPE", "replica"]),
            V::Int(_)
        ));
        wait_for_link(&mut r, "down");
        assert_eq!(r.cmd(&["GET", "k"]), masterdown(), "{io}: down");
        assert_eq!(
            queued.cmd(&["EXEC"]),
            V::Err(format!(
                "EXECABORT Transaction discarded because of: {MASTERDOWN}"
            )),
            "{io}"
        );
        assert_eq!(
            queued.cmd(&["EXEC"]),
            V::Err("ERR EXEC without MULTI".into()),
            "{io}: discarded"
        );
        // The master lets it in again.
        assert_eq!(m.cmd(&["CONFIG", "SET", "requirepass", ""]), s("OK"));
        wait_for_link(&mut r, "up");
        assert_eq!(r.cmd(&["GET", "k"]), s("v1"), "{io}: up again");
    }
}
