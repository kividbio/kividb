#![allow(clippy::disallowed_methods)]
// tests/blocked_client_gone.rs
//
// A client that goes while the server is waiting on its behalf — in a
// blocking command, held by a pause, in `WAIT` — must be let go at once, as
// Redis lets it go, and must never be given what it was waiting for (#384).
//
// On the io_uring loop a blocked client that had sent more bytes behind its
// blocking command and then closed was not seen to go: it stayed in line,
// kept its connection, and took the next element pushed, which nobody
// received. Bull, which n8n's queue mode uses, does exactly that whenever a
// worker pauses or stops.
//
// Every test runs a real `kividb` on each I/O model there is: tokio
// everywhere, and io_uring as well on Linux.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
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

fn strs(items: &[&str]) -> V {
    V::Arr(items.iter().map(|item| s(item)).collect())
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
                    .set_read_timeout(Some(Duration::from_secs(20)))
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
        self.reader.read_line(&mut line).expect("reply");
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

    /// What the client does when it goes, as ioredis's `disconnect()` does:
    /// its sending side is shut (the server is sent its end), and then the
    /// socket is closed.
    fn close(self) {
        let _ = self.writer.shutdown(Shutdown::Write);
    }

    /// Shut the sending side and wait, for at most `limit`, for the server
    /// to close the connection. How long it took, if it did.
    fn half_close_and_wait(mut self, limit: Duration) -> Option<Duration> {
        let from = Instant::now();
        self.writer.shutdown(Shutdown::Write).unwrap();
        let stream = self.reader.get_mut();
        let mut sink = [0u8; 4096];
        loop {
            let left = limit.checked_sub(from.elapsed())?;
            stream
                .set_read_timeout(Some(left.max(Duration::from_millis(1))))
                .unwrap();
            match stream.read(&mut sink) {
                Ok(0) => return Some(from.elapsed()),
                // Whatever the server still answers on its way out.
                Ok(_) => continue,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return None;
                }
                // Reset: closed too.
                Err(_) => return Some(from.elapsed()),
            }
        }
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
        let from = (std::process::id() as u16).wrapping_mul(41);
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
    dir: PathBuf,
}

impl Server {
    fn start(io: &str) -> Self {
        Self::start_with(io, &[])
    }

    fn start_with(io: &str, extra: &[&str]) -> Self {
        Self::start_with_workers(io, 4, extra)
    }

    fn start_with_workers(io: &str, workers: usize, extra: &[&str]) -> Self {
        Self::start_with_env(io, workers, extra, &[])
    }

    fn start_with_env(io: &str, workers: usize, extra: &[&str], env: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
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
                &workers.to_string(),
                "--configfile",
                "kividb.conf",
            ])
            .args(extra)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, child, dir };
        assert_eq!(server.conn().cmd(&["PING"]), s("PONG"));
        // A test of the io_uring loop that ran on the other one would prove
        // nothing: the server says which it is running.
        if io == "uring" {
            let log = std::fs::read_to_string(server.dir.join("server.log")).unwrap();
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
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn info_field(c: &mut Conn, section: &str, field: &str) -> i64 {
    let V::Str(info) = c.cmd(&["INFO", section]) else {
        panic!("INFO is a bulk string");
    };
    let prefix = format!("{field}:");
    info.lines()
        .find_map(|line| line.trim().strip_prefix(&prefix)?.parse().ok())
        .unwrap_or_else(|| panic!("no {field} in INFO {section}"))
}

/// Until `INFO` counts `n` blocked clients (one a pause holds counts).
fn wait_blocked(c: &mut Conn, n: i64) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while info_field(c, "clients", "blocked_clients") != n {
        assert!(Instant::now() < deadline, "never {n} blocked clients");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Whether `CLIENT LIST` still has the client named `name`.
fn listed(c: &mut Conn, name: &str) -> bool {
    let V::Str(list) = c.cmd(&["CLIENT", "LIST"]) else {
        panic!("CLIENT LIST is a bulk string");
    };
    let field = format!("name={name} ");
    list.lines().any(|line| line.contains(&field))
}

/// Whether the client named `name` leaves `CLIENT LIST` within `limit`.
fn leaves_within(c: &mut Conn, name: &str, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if !listed(c, name) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// "At once": Redis lets such a client go when it reads the end of its
/// stream. This leaves room for a loaded machine, and is far below any of
/// the timeouts the tests block with.
const AT_ONCE: Duration = Duration::from_secs(1);

/// A client named `name`, sent `block`, and blocked in it.
fn blocked_client(server: &Server, ctl: &mut Conn, name: &str, block: &[&str]) -> Conn {
    let mut c = server.conn();
    assert_eq!(c.cmd(&["CLIENT", "SETNAME", name]), s("OK"));
    c.send(block);
    wait_blocked(ctl, 1);
    c
}

// ── The blocking commands ─────────────────────────────────────────────────────

/// One blocking command: what it is sent, what gives it something, and what
/// must be true afterwards if nobody took it.
struct Case {
    name: &'static str,
    setup: &'static [&'static [&'static str]],
    block: &'static [&'static str],
    push: &'static [&'static str],
    left: fn(&mut Conn) -> Result<(), String>,
}

fn list_is(c: &mut Conn, key: &str, items: &[&str]) -> Result<(), String> {
    let got = c.cmd(&["LRANGE", key, "0", "-1"]);
    if got == strs(items) {
        Ok(())
    } else {
        Err(format!("{key} holds {got:?}, not {items:?}"))
    }
}

const CASES: &[Case] = &[
    Case {
        name: "brpoplpush",
        setup: &[],
        block: &["BRPOPLPUSH", "brpoplpush:wait", "brpoplpush:active", "30"],
        push: &["LPUSH", "brpoplpush:wait", "job-1"],
        left: |c| {
            list_is(c, "brpoplpush:wait", &["job-1"])?;
            list_is(c, "brpoplpush:active", &[])
        },
    },
    Case {
        name: "blpop",
        setup: &[],
        block: &["BLPOP", "blpop:wait", "30"],
        push: &["LPUSH", "blpop:wait", "job-1"],
        left: |c| list_is(c, "blpop:wait", &["job-1"]),
    },
    Case {
        name: "blmove",
        setup: &[],
        block: &[
            "BLMOVE",
            "blmove:wait",
            "blmove:active",
            "RIGHT",
            "LEFT",
            "30",
        ],
        push: &["LPUSH", "blmove:wait", "job-1"],
        left: |c| {
            list_is(c, "blmove:wait", &["job-1"])?;
            list_is(c, "blmove:active", &[])
        },
    },
    Case {
        name: "bzpopmin",
        setup: &[],
        block: &["BZPOPMIN", "bzpopmin:wait", "30"],
        push: &["ZADD", "bzpopmin:wait", "1", "job-1"],
        left: |c| {
            let got = c.cmd(&["ZRANGE", "bzpopmin:wait", "0", "-1"]);
            if got == strs(&["job-1"]) {
                Ok(())
            } else {
                Err(format!("bzpopmin:wait holds {got:?}"))
            }
        },
    },
    Case {
        name: "xreadgroup",
        setup: &[&["XGROUP", "CREATE", "xreadgroup:s", "g", "$", "MKSTREAM"]],
        block: &[
            "XREADGROUP",
            "GROUP",
            "g",
            "ghost",
            "BLOCK",
            "30000",
            "STREAMS",
            "xreadgroup:s",
            ">",
        ],
        push: &["XADD", "xreadgroup:s", "*", "job", "1"],
        left: |c| {
            // Delivered to nobody: not pending for the consumer that went,
            // and there for the next one to read.
            let V::Arr(summary) = c.cmd(&["XPENDING", "xreadgroup:s", "g"]) else {
                return Err("XPENDING is an array".into());
            };
            if summary.first() != Some(&V::Int(0)) {
                return Err(format!("pending for a consumer that went: {summary:?}"));
            }
            match c.cmd(&[
                "XREADGROUP",
                "GROUP",
                "g",
                "alive",
                "STREAMS",
                "xreadgroup:s",
                ">",
            ]) {
                V::Arr(streams) if streams.len() == 1 => Ok(()),
                other => Err(format!("the next consumer read {other:?}")),
            }
        },
    },
];

/// The issue's own reproduction, for each blocking command: blocked, the
/// client sends more (Bull's `QUIT`), then closes. The server must let it go
/// at once, and what is pushed afterwards must stay where it was pushed.
///
/// Before the fix, on io_uring, the client stayed in `CLIENT LIST` until
/// its timeout and took the element: `BLPOP` lost it, `BRPOPLPUSH` and
/// `BLMOVE` moved it into the list of a worker that no longer existed,
/// `BZPOPMIN` lost the member, and `XREADGROUP` left the entry pending for a
/// consumer that was gone.
#[test]
fn a_client_that_sent_more_behind_its_blocking_command_and_closed_takes_nothing() {
    // Every command is tried, and then what went wrong with each is told.
    let mut failures = Vec::new();
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        for case in CASES {
            for setup in case.setup {
                let reply = ctl.cmd(setup);
                assert!(!matches!(reply, V::Err(_)), "{io} {}: {reply:?}", case.name);
            }
            let name = format!("ghost-{}", case.name);
            let mut c = blocked_client(&server, &mut ctl, &name, case.block);
            // Bytes behind the blocked command, which it does not read
            // while it waits.
            c.send(&["QUIT"]);
            thread::sleep(Duration::from_millis(300));
            c.close();

            let let_go = leaves_within(&mut ctl, &name, AT_ONCE);
            let reply = ctl.cmd(case.push);
            assert!(!matches!(reply, V::Err(_)), "{io} {}: {reply:?}", case.name);
            // Time for a client still in line to take it.
            thread::sleep(Duration::from_millis(300));
            if let Err(e) = (case.left)(&mut ctl) {
                failures.push(format!(
                    "{io} {}: the element went to a client that had gone: {e}",
                    case.name
                ));
            }
            if !let_go {
                failures.push(format!(
                    "{io} {}: the client was still in CLIENT LIST {AT_ONCE:?} after it closed",
                    case.name
                ));
            }
            // Nobody left blocked, before the next command is tried.
            let deadline = Instant::now() + Duration::from_secs(5);
            while info_field(&mut ctl, "clients", "blocked_clients") != 0 {
                assert!(
                    Instant::now() < deadline,
                    "{io} {}: still blocked",
                    case.name
                );
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Ten blocking commands sent together, then `QUIT`, then the close half a
/// second later: the connection is closed as soon as the end arrives —
/// the issue measured 49 seconds on io_uring, one timeout after another —
/// and none of the ten is run after the first.
#[test]
fn a_client_that_pipelined_blocking_commands_and_closed_is_let_go_at_once() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let mut c = server.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", "pipeliner"]), s("OK"));
        let mut batch = Vec::new();
        for _ in 0..10 {
            batch.extend(request(&["BRPOPLPUSH", "k1", "k2", "5"]));
        }
        c.writer.write_all(&batch).unwrap();
        wait_blocked(&mut ctl, 1);
        // Sent once the first is blocked, so the server has not read it.
        c.send(&["QUIT"]);
        thread::sleep(Duration::from_millis(500));

        let closed = c.half_close_and_wait(Duration::from_secs(10));
        assert!(
            closed.is_some_and(|took| took < AT_ONCE),
            "{io}: closed after {closed:?}"
        );
        assert!(!listed(&mut ctl, "pipeliner"), "{io}");
        assert_eq!(ctl.cmd(&["LPUSH", "k1", "job"]), V::Int(1), "{io}");
        thread::sleep(Duration::from_millis(200));
        assert_eq!(ctl.cmd(&["LLEN", "k1"]), V::Int(1), "{io}");
        assert_eq!(ctl.cmd(&["LLEN", "k2"]), V::Int(0), "{io}");
    }
}

/// n8n's `bull-idle-claim` integration test, "should stop waiting at once
/// when the worker pauses" (n8n 2.46.6, Bull 4.16.4), as the server sees it.
///
/// A Bull worker waits for jobs on a connection of its own, in
/// `BRPOPLPUSH <wait> <active> <drainDelay>`. To pause, Bull sends `QUIT` on
/// it — queued behind the block — and 500 ms later calls ioredis's
/// `disconnect()`, which shuts the socket's sending side; the pause is over
/// when the server has closed the connection. n8n wants that inside 2 s. On
/// Redis the server closes it as soon as the end arrives; on KiviDB's
/// io_uring loop it stayed until the block timed out, 5 s later, and the
/// pause took 5.5 s (n8n saw 2.5 s: ioredis destroys the socket itself
/// after 2 s). A job that arrives after the pause must stay in the queue
/// for a worker that is still there.
#[test]
fn a_bull_worker_that_pauses_stops_waiting_at_once() {
    const DRAIN_DELAY: &str = "5";
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let mut worker = blocked_client(
            &server,
            &mut ctl,
            "bull:worker:blocking",
            &[
                "BRPOPLPUSH",
                "bull:jobs:wait",
                "bull:jobs:active",
                DRAIN_DELAY,
            ],
        );

        let paused_at = Instant::now();
        worker.send(&["QUIT"]);
        thread::sleep(Duration::from_millis(500));
        let closed = worker.half_close_and_wait(Duration::from_secs(10));
        let pause_took = paused_at.elapsed();
        assert!(closed.is_some(), "{io}: the server never closed it");
        assert!(
            pause_took < Duration::from_millis(2000),
            "{io}: expected {} ms to be less than 2000",
            pause_took.as_millis()
        );

        assert!(!listed(&mut ctl, "bull:worker:blocking"), "{io}");
        assert_eq!(
            ctl.cmd(&["LPUSH", "bull:jobs:wait", "job-1"]),
            V::Int(1),
            "{io}"
        );
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            ctl.cmd(&["LRANGE", "bull:jobs:wait", "0", "-1"]),
            strs(&["job-1"]),
            "{io}"
        );
        assert_eq!(ctl.cmd(&["LLEN", "bull:jobs:active"]), V::Int(0), "{io}");
    }
}

/// An element pushed straight after the client has closed, before any
/// periodic look at the socket: it is woken for the element, and must see
/// that it has gone before it takes it — the hand-off is where the element
/// is lost, not only the wait. Before the fix the io_uring loop looked at the
/// socket ten times a second, and an element pushed within that tenth of a
/// second went to the client that had gone.
#[test]
fn an_element_pushed_just_after_the_close_stays() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let mut taken = Vec::new();
        for round in 0..20 {
            // A list of its own each round: what the last round left stays.
            let wait = format!("race:wait:{round}");
            let c = blocked_client(
                &server,
                &mut ctl,
                "racer",
                &["BRPOPLPUSH", &wait, "race:active", "0"],
            );
            c.close();
            // Enough for the end to reach the server's socket; far less than
            // the tenth of a second the old look waited.
            thread::sleep(Duration::from_millis(20));
            assert_eq!(ctl.cmd(&["LPUSH", &wait, "job"]), V::Int(1), "{io}");
            assert!(leaves_within(&mut ctl, "racer", AT_ONCE), "{io} {round}");
            if list_is(&mut ctl, &wait, &["job"]).is_err() {
                taken.push(round);
            }
        }
        assert!(
            taken.is_empty(),
            "{io}: in rounds {taken:?} the element went to a client that had gone"
        );
        assert_eq!(ctl.cmd(&["LLEN", "race:active"]), V::Int(0), "{io}");
    }
}

/// A blocking pop a `CLIENT PAUSE WRITE` holds, whose client closes before
/// the pause ends. Redis goes on reading a client a pause holds, sees it go,
/// and lets it go; the command never runs. Before the fix KiviDB, on both
/// loops, ran it when the pause ended — and it popped the element there for
/// a client that had gone.
#[test]
fn a_client_that_closes_while_a_pause_holds_it_takes_nothing() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        assert_eq!(ctl.cmd(&["LPUSH", "p:wait", "job-1"]), V::Int(1), "{io}");
        let mut c = server.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", "held"]), s("OK"));
        assert_eq!(
            ctl.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]),
            s("OK"),
            "{io}"
        );
        c.send(&["BRPOPLPUSH", "p:wait", "p:active", "0"]);
        c.send(&["QUIT"]);
        wait_blocked(&mut ctl, 1);
        thread::sleep(Duration::from_millis(200));
        c.close();

        let let_go = leaves_within(&mut ctl, "held", AT_ONCE);
        assert_eq!(ctl.cmd(&["CLIENT", "UNPAUSE"]), s("OK"), "{io}");
        thread::sleep(Duration::from_millis(300));
        if let Err(e) = list_is(&mut ctl, "p:wait", &["job-1"]) {
            panic!("{io}: the element went to a client that had gone: {e}");
        }
        assert_eq!(ctl.cmd(&["LLEN", "p:active"]), V::Int(0), "{io}");
        assert!(let_go, "{io}: still listed while the pause held it");
    }
}

/// A pipelined write and WAIT must let the replica stream and its ACK make
/// progress on the same worker. A busy yield loop on io_uring kept that
/// worker runnable, so its queued socket operations were never submitted.
#[test]
fn a_wait_on_one_worker_receives_replica_acknowledgments() {
    for &io in io_models() {
        let master = Server::start_with_workers(io, 1, &["--repl-ping-replica-period", "3600"]);
        let mut writer = master.conn();
        assert_eq!(writer.cmd(&["SET", "seed", "ready"]), s("OK"));
        let port = master.port.to_string();
        let replica = Server::start_with("tokio", &["--replicaof", "127.0.0.1", &port]);
        let mut reader = replica.conn();
        let deadline = Instant::now() + Duration::from_secs(10);
        while reader.cmd(&["GET", "seed"]) != s("ready") {
            assert!(Instant::now() < deadline, "{io}: full sync did not finish");
            thread::sleep(Duration::from_millis(10));
        }

        // No pause between the write and WAIT: an ACK already received
        // before WAIT starts would bypass the broken wait loop entirely.
        for timeout in ["2000", "0"] {
            for round in 0..4 {
                let value = format!("{timeout}:{round}");
                let mut batch = request(&["SET", "wait-progress", &value]);
                batch.extend(request(&["WAIT", "1", timeout]));
                writer.writer.write_all(&batch).unwrap();
                assert_eq!(writer.read(), s("OK"), "{io}");
                assert_eq!(
                    writer.read(),
                    V::Int(1),
                    "{io}: WAIT timed out instead of letting the replica acknowledge"
                );
                assert_eq!(reader.cmd(&["GET", "wait-progress"]), s(&value), "{io}");
            }
        }
        // An unmet replica count still times out with the count reached.
        assert_eq!(writer.cmd(&["WAIT", "2", "25"]), V::Int(1), "{io}");
    }
}

/// While WAITAOF waits for the disk, another client on its worker must
/// still receive replies. Hold both syncs of a turn-over's old log, the
/// checkpoint's and the writer's own, so no later write can be reported
/// fsynced until the test releases them. Holding the checkpoint's alone did
/// not hold WAITAOF: the writer synced the old log itself, as it should, and
/// WAITAOF answered 1 whenever the disk beat the test to its check (#529).
#[test]
fn a_waitaof_on_one_worker_does_not_stop_other_clients() {
    for &io in io_models() {
        let server = Server::start_with_env(
            io,
            1,
            &["--aof"],
            &[("KIVIDB_TEST_FAILPOINTS", "turn-over-syncing,old-log-synced")],
        );
        let mut waiter = server.conn();
        assert_eq!(waiter.cmd(&["SET", "before", "1"]), s("OK"), "{io}");
        assert_eq!(
            waiter.cmd(&["BGREWRITEAOF"]),
            s("Background append only file rewriting started"),
            "{io}"
        );
        let held = server.dir.join("failpoint.turn-over-syncing.1");
        let deadline = Instant::now() + Duration::from_secs(30);
        while !held.exists() {
            assert!(Instant::now() < deadline, "{io}: old-log sync was not held");
            thread::sleep(Duration::from_millis(5));
        }

        // This write belongs to the new log, which cannot be fsynced ahead
        // of the old log. WAITAOF must really wait, however fast the disk.
        assert_eq!(waiter.cmd(&["SET", "during", "2"]), s("OK"), "{io}");
        assert_eq!(waiter.cmd(&["CLIENT", "SETNAME", "fsync-waiter"]), s("OK"));
        let mut ctl = server.conn();
        ctl.reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        waiter.send(&["WAITAOF", "1", "0", "0"]);
        // The writer's sync of the old log, WAITAOF's or the second's: held
        // there, the writer reports nothing synced.
        let writer_held = server.dir.join("failpoint.old-log-synced.1");
        let deadline = Instant::now() + Duration::from_secs(30);
        while !writer_held.exists() {
            assert!(
                Instant::now() < deadline,
                "{io}: the writer's sync of the old log was not held"
            );
            thread::sleep(Duration::from_millis(5));
        }

        // Observe entry into WAITAOF before checking PING: checking it
        // before the waiter runs would miss the starvation. The old yield
        // loop can already prevent this CLIENT LIST reply from arriving.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let V::Str(clients) = ctl.cmd(&["CLIENT", "LIST"]) else {
                panic!("{io}: CLIENT LIST is a bulk string");
            };
            if clients.lines().any(|line| {
                line.split_whitespace().any(|v| v == "name=fsync-waiter")
                    && line.split_whitespace().any(|v| v == "cmd=waitaof")
            }) {
                break;
            }
            assert!(Instant::now() < deadline, "{io}: WAITAOF never started");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ctl.cmd(&["PING"]), s("PONG"), "{io}: WAITAOF stopped I/O");

        // A reply here would mean the wait finished early, making PING's
        // success meaningless. peek leaves any reply intact for read().
        let socket = waiter.reader.get_ref();
        socket.set_nonblocking(true).unwrap();
        let reply = socket.peek(&mut [0]);
        socket.set_nonblocking(false).unwrap();
        assert!(
            matches!(reply, Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock),
            "{io}: WAITAOF did not remain pending: {reply:?}"
        );

        std::fs::remove_file(held).unwrap();
        std::fs::remove_file(writer_held).unwrap();
        assert_eq!(waiter.read(), V::Arr(vec![V::Int(1), V::Int(0)]), "{io}");
    }
}

/// `WAIT` for more replicas than there are, with no timeout: it waits for
/// ever — and a client that goes meanwhile must be let go, as Redis lets it
/// go, not kept until a replica that will never come.
#[test]
fn a_client_that_closes_in_wait_is_let_go() {
    for &io in io_models() {
        let master = Server::start(io);
        let port = master.port.to_string();
        let _replica = Server::start_with(io, &["--replicaof", "127.0.0.1", &port]);
        let mut ctl = master.conn();
        let deadline = Instant::now() + Duration::from_secs(30);
        while info_field(&mut ctl, "replication", "connected_slaves") != 1 {
            assert!(
                Instant::now() < deadline,
                "{io}: the replica never connected"
            );
            thread::sleep(Duration::from_millis(20));
        }

        let mut c = master.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", "waiter"]), s("OK"));
        assert_eq!(c.cmd(&["SET", "k", "v"]), s("OK"));
        c.send(&["WAIT", "2", "0"]);
        c.send(&["QUIT"]);
        thread::sleep(Duration::from_millis(300));
        assert!(listed(&mut ctl, "waiter"), "{io}: WAIT did not wait");
        c.close();
        assert!(
            leaves_within(&mut ctl, "waiter", AT_ONCE),
            "{io}: still listed, waiting for a replica, after it closed"
        );
    }
}

/// Inside `MULTI` and in a script a blocking command cannot block: it
/// answers at once, as if its time had run out, as in Redis. So there is no
/// wait there for a client to go during, even with the timeout of 0 that
/// otherwise waits for ever.
#[test]
fn inside_multi_and_scripts_blocking_commands_do_not_wait() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut c = server.conn();
        assert_eq!(c.cmd(&["MULTI"]), s("OK"), "{io}");
        let blocking: [&[&str]; 4] = [
            &["BLPOP", "m:empty", "0"],
            &["BRPOPLPUSH", "m:empty", "m:dst", "0"],
            &["BZPOPMIN", "m:z", "0"],
            &["XREAD", "BLOCK", "0", "STREAMS", "m:s", "0"],
        ];
        for block in blocking {
            assert_eq!(c.cmd(block), s("QUEUED"), "{io} {block:?}");
        }
        let started = Instant::now();
        assert_eq!(c.cmd(&["EXEC"]), V::Arr(vec![V::Nil; 4]), "{io}");
        assert!(started.elapsed() < AT_ONCE, "{io}");
        #[cfg(feature = "lua")]
        {
            let started = Instant::now();
            let script = "return redis.call('BLPOP', KEYS[1], 0)";
            assert_eq!(c.cmd(&["EVAL", script, "1", "m:empty"]), V::Nil, "{io}");
            assert!(started.elapsed() < AT_ONCE, "{io}");
        }
    }
}

/// A client woken for an element whose command is then refused before it
/// looks at the key passes its turn to the client behind it. Here memory is
/// over `maxmemory` when the first client is woken (by a `RENAME`, which is
/// let through then), so its `BRPOPLPUSH`, which may add to memory, is
/// refused with OOM, while the `BLPOP` behind it is not. Before, the first
/// client's place was dropped without passing the turn on: the element sat
/// in the list with a client blocked on it, until something else wrote the
/// key. A pause that holds the resume of a client that then closes, or
/// `READONLY` after a failover, drop the place the same way.
#[test]
fn a_woken_client_refused_before_it_looks_passes_its_turn_on() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        assert_eq!(ctl.cmd(&["RPUSH", "o:src", "job"]), V::Int(1), "{io}");
        let mut first = blocked_client(
            &server,
            &mut ctl,
            "first",
            &["BRPOPLPUSH", "o:wait", "o:first", "0"],
        );
        let mut second = server.conn();
        second.send(&["BLPOP", "o:wait", "0"]);
        wait_blocked(&mut ctl, 2);

        for (setting, value) in [("maxmemory-policy", "noeviction"), ("maxmemory", "1")] {
            assert_eq!(ctl.cmd(&["CONFIG", "SET", setting, value]), s("OK"), "{io}");
        }
        assert_eq!(ctl.cmd(&["RENAME", "o:src", "o:wait"]), s("OK"), "{io}");
        let refused = first.read();
        assert!(
            matches!(&refused, V::Err(e) if e.starts_with("OOM")),
            "{io}: {refused:?}"
        );
        second
            .reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut line = String::new();
        let got = second.reader.read_line(&mut line);
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "maxmemory", "0"]),
            s("OK"),
            "{io}"
        );
        assert!(
            got.is_ok_and(|n| n > 0),
            "{io}: the client behind was never woken; o:wait holds {:?}",
            ctl.cmd(&["LRANGE", "o:wait", "0", "-1"])
        );
        assert_eq!(second.read(), s("o:wait"), "{io}");
        assert_eq!(second.read(), s("job"), "{io}");
    }
}

/// A write sent just as a pause ends, by a client that closes at once — a
/// fire-and-forget `LPUSH` from a producer — runs, as in Redis: the pause no
/// longer holds it. While the clients the pause held go on (here a script
/// that runs for a while), the commands that come after wait a moment at
/// the gate, and that wait used to give up on a client that had closed, and
/// drop its command.
#[cfg(feature = "lua")]
#[test]
fn a_write_sent_as_a_pause_ends_runs_though_its_client_closes() {
    // Pure Lua, so its length does not depend on the clock a script reads.
    let script = "local x = 0 for i = 1, 30000000 do x = x + i end return 1";
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let mut held = server.conn();
        let mut producer = server.conn();
        assert_eq!(
            ctl.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]),
            s("OK"),
            "{io}"
        );
        held.send(&["EVAL", script, "0"]);
        wait_blocked(&mut ctl, 1);
        assert_eq!(ctl.cmd(&["CLIENT", "UNPAUSE"]), s("OK"), "{io}");
        producer.send(&["LPUSH", "e:q", "job"]);
        producer.close();
        assert_eq!(held.read(), V::Int(1), "{io}");
        let deadline = Instant::now() + Duration::from_secs(5);
        while ctl.cmd(&["LLEN", "e:q"]) != V::Int(1) {
            assert!(
                Instant::now() < deadline,
                "{io}: the LPUSH of a client that closed was dropped"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A client that keeps sending while a pause holds its command is read
/// into memory on the tokio loop, to be run once the pause ends; past
/// `client-query-buffer-limit` it is closed, as Redis closes a client whose
/// query buffer reaches the limit, and its held command is not run. It used
/// to be read without end. (The io_uring loop does not read a client that
/// waits.)
#[test]
fn a_client_that_keeps_sending_while_held_is_closed_past_the_query_buffer_limit() {
    let server = Server::start("tokio");
    let mut ctl = server.conn();
    assert_eq!(
        ctl.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"]),
        s("OK")
    );
    assert_eq!(ctl.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]), s("OK"));
    let mut c = server.conn();
    c.send(&["SET", "q:k", "v"]);
    wait_blocked(&mut ctl, 1);

    let mut writer = c.writer.try_clone().unwrap();
    let flood = thread::spawn(move || {
        let ping = request(&["PING"]);
        let chunk: Vec<u8> = ping.iter().copied().cycle().take(64 * 1024).collect();
        for _ in 0..64 {
            if writer.write_all(&chunk).is_err() {
                return;
            }
        }
    });
    let stream = c.reader.get_mut();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut sink = [0u8; 4096];
    let closed = loop {
        match stream.read(&mut sink) {
            Ok(0) => break true,
            Ok(_) => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break false;
            }
            Err(_) => break true,
        }
    };
    assert_eq!(ctl.cmd(&["CLIENT", "UNPAUSE"]), s("OK"));
    drop(c);
    let _ = flood.join();
    assert!(closed, "a client sending 4 MB past a 1 MB limit was kept");
    assert_eq!(ctl.cmd(&["EXISTS", "q:k"]), V::Int(0));
}

/// A blocked client woken by a write that a pause held, as the pause ends,
/// can be kept at the gate a moment after it was woken and looked at its
/// socket: while the other clients the pause let go go on (here a script
/// that runs for a while). If it closes then, the element must stay. The
/// socket is looked at again once the gate lets the resume through; it used
/// to be popped, and answered to nobody.
#[cfg(feature = "lua")]
#[test]
fn a_client_woken_as_a_pause_ends_and_gone_at_the_gate_takes_nothing() {
    let script = "local x = 0 for i = 1, 100000000 do x = x + i end return 1";
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let woken = blocked_client(&server, &mut ctl, "woken", &["BLPOP", "g:wait", "0"]);
        let mut slow = server.conn();
        let mut pusher = server.conn();
        assert_eq!(
            ctl.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]),
            s("OK"),
            "{io}"
        );
        slow.send(&["EVAL", script, "0"]);
        pusher.send(&["LPUSH", "g:wait", "job"]);
        wait_blocked(&mut ctl, 3);
        assert_eq!(ctl.cmd(&["CLIENT", "UNPAUSE"]), s("OK"), "{io}");
        // Woken by the push the pause let go, and at the gate while the
        // script runs: well inside the gate's tenth of a second.
        thread::sleep(Duration::from_millis(30));
        woken.close();
        assert_eq!(pusher.read(), V::Int(1), "{io}");
        assert_eq!(slow.read(), V::Int(1), "{io}");
        assert!(leaves_within(&mut ctl, "woken", AT_ONCE), "{io}");
        assert_eq!(
            ctl.cmd(&["LRANGE", "g:wait", "0", "-1"]),
            strs(&["job"]),
            "{io}: the element went to a client that had gone"
        );
    }
}

/// A woken client whose resume is refused (OOM) and that has more pipelined
/// behind it — here a `WAIT` that waits for a replica that is not there —
/// passes its turn on at once, not when its batch of commands is over: the
/// client behind it gets the element while the `WAIT` still waits.
#[test]
fn a_refused_resume_passes_its_turn_on_before_what_follows_it() {
    for &io in io_models() {
        let master = Server::start(io);
        let port = master.port.to_string();
        let _replica = Server::start_with(io, &["--replicaof", "127.0.0.1", &port]);
        let mut ctl = master.conn();
        let deadline = Instant::now() + Duration::from_secs(30);
        while info_field(&mut ctl, "replication", "connected_slaves") != 1 {
            assert!(
                Instant::now() < deadline,
                "{io}: the replica never connected"
            );
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(ctl.cmd(&["RPUSH", "w:src", "job"]), V::Int(1), "{io}");
        let mut first = master.conn();
        let mut batch = request(&["BRPOPLPUSH", "w:wait", "w:first", "0"]);
        batch.extend(request(&["WAIT", "2", "0"]));
        first.writer.write_all(&batch).unwrap();
        wait_blocked(&mut ctl, 1);
        let mut second = master.conn();
        second.send(&["BLPOP", "w:wait", "0"]);
        wait_blocked(&mut ctl, 2);

        for (setting, value) in [("maxmemory-policy", "noeviction"), ("maxmemory", "1")] {
            assert_eq!(ctl.cmd(&["CONFIG", "SET", setting, value]), s("OK"), "{io}");
        }
        assert_eq!(ctl.cmd(&["RENAME", "w:src", "w:wait"]), s("OK"), "{io}");
        // The first client's OOM is not read: its replies go out together
        // once its batch is done, and the WAIT in it does not end.
        second
            .reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut line = String::new();
        let got = second.reader.read_line(&mut line);
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "maxmemory", "0"]),
            s("OK"),
            "{io}"
        );
        assert!(
            got.is_ok_and(|n| n > 0),
            "{io}: the client behind was not woken while the WAIT waited; w:wait holds {:?}",
            ctl.cmd(&["LRANGE", "w:wait", "0", "-1"])
        );
        assert_eq!(second.read(), s("w:wait"), "{io}");
        assert_eq!(second.read(), s("job"), "{io}");
    }
}

// ── A push and the clients it wakes (#42) ─────────────────────────────────────

/// A push that wakes a blocked client replies once that client has popped,
/// as in Redis: `LLEN` sent behind it in one packet finds the list empty. A
/// chain too: `BRPOPLPUSH a b` woken by the push, whose push to `b` wakes a
/// `BLPOP b`, is done before the first push replies.
#[test]
fn a_push_replies_after_the_clients_it_woke_have_popped() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        for round in 0..20 {
            let key = format!("w:{round}");
            let mut popper = server.conn();
            popper.send(&["BLPOP", &key, "0"]);
            wait_blocked(&mut ctl, 1);
            let mut batch = request(&["LPUSH", &key, "job"]);
            batch.extend(request(&["LLEN", &key]));
            ctl.writer.write_all(&batch).unwrap();
            assert_eq!(ctl.read(), V::Int(1), "{io}");
            assert_eq!(
                ctl.read(),
                V::Int(0),
                "{io} {round}: LLEN ran before the BLPOP popped"
            );
            assert_eq!(popper.read(), strs(&[&key, "job"]), "{io}");
        }

        let mut mover = server.conn();
        mover.send(&["BRPOPLPUSH", "c:a", "c:b", "0"]);
        wait_blocked(&mut ctl, 1);
        let mut popper = server.conn();
        popper.send(&["BLPOP", "c:b", "0"]);
        wait_blocked(&mut ctl, 2);
        let mut batch = request(&["LPUSH", "c:a", "job"]);
        batch.extend(request(&["LLEN", "c:a"]));
        batch.extend(request(&["LLEN", "c:b"]));
        ctl.writer.write_all(&batch).unwrap();
        assert_eq!(ctl.read(), V::Int(1), "{io}");
        assert_eq!(ctl.read(), V::Int(0), "{io}");
        assert_eq!(ctl.read(), V::Int(0), "{io}: the chain was not done");
        assert_eq!(mover.read(), s("job"), "{io}");
        assert_eq!(popper.read(), strs(&["c:b", "job"]), "{io}");
    }
}

/// The client a push wakes has gone, closed just before the push: the push
/// is not held for it. The client behind it takes the element, and has
/// taken it by the time the push replies.
#[test]
fn a_push_whose_woken_client_has_gone_is_not_held_for_it() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        for round in 0..20 {
            let key = format!("g:{round}");
            let gone = blocked_client(&server, &mut ctl, "gone", &["BLPOP", &key, "0"]);
            let mut behind = server.conn();
            behind.send(&["BLPOP", &key, "0"]);
            wait_blocked(&mut ctl, 2);
            gone.close();
            // No pause: the push may find it still in line, and wake it.
            let started = Instant::now();
            let mut batch = request(&["LPUSH", &key, "job"]);
            batch.extend(request(&["LLEN", &key]));
            ctl.writer.write_all(&batch).unwrap();
            assert_eq!(ctl.read(), V::Int(1), "{io}");
            let left = ctl.read();
            let took = started.elapsed();
            assert!(took < AT_ONCE, "{io} {round}: the push took {took:?}");
            assert_eq!(behind.read(), strs(&[&key, "job"]), "{io} {round}");
            assert_eq!(
                left,
                V::Int(0),
                "{io} {round}: the push replied before the client behind popped"
            );
            assert!(leaves_within(&mut ctl, "gone", AT_ONCE), "{io} {round}");
        }
    }
}

/// The flake of #42, made deterministic: a `BLPOP` woken by an `LPUSH` from
/// another connection has popped, and been counted in
/// `rdb_changes_since_last_save`, by the time the `LPUSH` replies, as in
/// Redis. `INFO` sent in the same packet behind the push sees exactly two
/// more changes — the push and the pop — and `LLEN` an empty list. The woken
/// client used to be served on its own task after the push had replied, so
/// the `INFO` behind the push saw one change, and the next round's first
/// `INFO` the other.
#[test]
fn a_push_that_wakes_a_client_replies_after_its_pop_is_counted() {
    for io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let changes = |c: &mut Conn| info_field(c, "persistence", "rdb_changes_since_last_save");
        for round in 0..200 {
            let mut blocked = server.conn();
            blocked.send(&["BLPOP", "dirty", "0"]);
            wait_blocked(&mut ctl, 1);
            let before = changes(&mut ctl);
            let mut packet = request(&["LPUSH", "dirty", "a"]);
            packet.extend(request(&["INFO", "persistence"]));
            packet.extend(request(&["LLEN", "dirty"]));
            ctl.writer.write_all(&packet).unwrap();
            assert_eq!(ctl.read(), V::Int(1));
            let V::Str(info) = ctl.read() else {
                panic!("INFO is a bulk string");
            };
            let after: i64 = info
                .lines()
                .find_map(|line| {
                    line.trim()
                        .strip_prefix("rdb_changes_since_last_save:")?
                        .parse()
                        .ok()
                })
                .expect("rdb_changes_since_last_save");
            assert_eq!(
                after,
                before + 2,
                "{io}: round {round}: the pop was not counted before the push replied"
            );
            assert_eq!(
                ctl.read(),
                V::Int(0),
                "{io}: round {round}: LLEN saw the element"
            );
            assert_eq!(blocked.read(), strs(&["dirty", "a"]), "{io}");
        }
    }
}

/// A client that sends without reading while it waits is read ahead only so
/// far: `client-query-buffer-limit` holds what it keeps once. Sends adding
/// up under it are kept whole — it is still there — and it is closed once
/// what it holds passes the limit, not before. (The io_uring loop does not
/// read a client that waits: what it sends stays in the socket until it is
/// unblocked, so it is kept whatever it sends.)
#[test]
fn a_client_that_sends_without_reading_is_held_to_the_limit_once() {
    let limit = 1 << 20;
    let chunk_len = 64 * 1024;
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"]),
            s("OK")
        );
        let name = format!("sender-{io}");
        let c = blocked_client(&server, &mut ctl, &name, &["BLPOP", "hold", "0"]);
        let read_before = info_field(&mut ctl, "stats", "total_net_input_bytes");

        // `PING`s, 64KB at a time — what they say does not matter, only how
        // many the client is allowed to keep while it never reads a reply.
        // A write times out rather than block on a socket nobody reads.
        let mut writer = c.writer.try_clone().unwrap();
        writer
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let chunk: Vec<u8> = request(&["PING"])
            .iter()
            .copied()
            .cycle()
            .take(chunk_len)
            .collect();
        let sending = thread::spawn(move || while writer.write_all(&chunk).is_ok() {});

        // The client is under the limit for as long as it is listed.
        let left = leaves_within(&mut ctl, &name, Duration::from_secs(15));
        // What the server took in from it — `total_net_input_bytes` has the
        // control connection's chatter in it too, a few reads' worth.
        let accepted =
            (info_field(&mut ctl, "stats", "total_net_input_bytes") - read_before) as usize;
        drop(c);
        let _ = sending.join();

        if io == "tokio" {
            assert!(left, "{io}: a client holding past the limit was kept");
            assert!(
                accepted > limit,
                "{io}: closed having accepted only {accepted} bytes, under the limit"
            );
            assert!(
                accepted <= limit + 4 * chunk_len,
                "{io}: held {accepted} bytes before it was closed, past the limit"
            );
        } else {
            assert!(
                !left && listed(&mut ctl, &name) && accepted <= 4 * chunk_len,
                "{io}: a waiting client is not read, and stays (accepted {accepted})"
            );
        }
    }
}

/// The two halves of what a waiting client holds are bounded together, and
/// what has moved from one to the other is not counted twice: `carried`'s
/// prefix already moved into `buffer` is discounted, and the limit binds
/// `buffer`'s not-yet-run bytes with `carried`'s unmoved rest. A client
/// that parks again mid-replay — on a second blocking command inside what
/// it had sent, early enough that the moved prefix of `carried` is not yet
/// drained out of the vector — keeps a large unmoved `carried`; counted
/// once, it is kept until that truly passes the limit. (Counted as the
/// whole vector, moved prefix included, it was over the limit already and
/// the client was closed. The io_uring loop does not read a client that
/// waits, so there the sends stay in the socket and it is kept either
/// way.)
#[test]
fn what_a_waiting_client_holds_is_bounded_together() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"]),
            s("OK")
        );
        let name = format!("held-{io}");
        let mut c = blocked_client(&server, &mut ctl, &name, &["BLPOP", "hold", "0"]);

        // Behind the `BLPOP`: a 300KB request, a `BLPOP` of another (still
        // empty) list, and about 550KB more — under the limit as one
        // `carried`, so the wait reads them all ahead on tokio (on io_uring
        // they stay in the socket).
        let mut queued = request(&["SET", "a", &"x".repeat(300 * 1024)]);
        queued.extend_from_slice(&request(&["BLPOP", "hold2", "0"]));
        queued.extend_from_slice(&request(&["PING"]).repeat(34 * 1024));
        c.writer.write_all(&queued).unwrap();
        thread::sleep(Duration::from_millis(300));

        // Unblocked, the read-ahead replays: the second `BLPOP` is reached
        // with about 310KB moved out of 857KB — before the drain that cuts
        // the vector at its halfway point — and `hold2` still being empty
        // parks the client again, about 550KB still unmoved: under the
        // limit counted once. A send on top that crosses the limit only
        // with the moved part counted again, and the client is kept.
        assert_eq!(ctl.cmd(&["RPUSH", "hold", "v"]), V::Int(1));
        thread::sleep(Duration::from_millis(500));
        assert!(
            listed(&mut ctl, &name),
            "{io}: the second BLPOP never parked"
        );
        c.writer
            .write_all(&request(&["PING"]).repeat(20 * 1024))
            .unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(
            listed(&mut ctl, &name),
            "{io}: what had moved on was counted twice, and the client closed"
        );

        if io == "tokio" {
            // Enough more that unmoved plus the buffer's unread bytes pass
            // the limit: the client is closed.
            let mut writer = c.writer.try_clone().unwrap();
            writer
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let chunk = request(&["PING"]).repeat(4 * 1024);
            let flood = thread::spawn(move || while writer.write_all(&chunk).is_ok() {});
            assert!(
                leaves_within(&mut ctl, &name, Duration::from_secs(15)),
                "{io}: kept while holding past the limit"
            );
            drop(c);
            let _ = flood.join();
        } else {
            drop(c);
        }
    }
}

/// What was read ahead is replayed out of the allocation it was read into:
/// `carried`'s vector becomes the query buffer on release rather than the
/// held bytes being copied a read a turn into a second, doubling, one.
/// Parked again mid-replay, what the client then holds is about what it
/// still has to run — with the copy, the moved part sat in a second vector
/// on top of `carried`'s, and a client holding under a megabyte of requests
/// showed close to two. (On io_uring a parked client is not read, so what
/// was sent stays in the socket — there is no second allocation to show.)
#[test]
fn what_was_read_ahead_is_held_in_the_one_allocation() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let name = format!("held-one-{io}");
        let mut c = blocked_client(&server, &mut ctl, &name, &["BLPOP", "hold", "0"]);
        let before = info_field(&mut ctl, "memory", "used_memory");

        // Behind the `BLPOP`: a 300KB request, a `BLPOP` of another (still
        // empty) list, and about 550KB more — under the limit as one
        // `carried`, so the wait reads them all ahead on tokio (on io_uring
        // they stay in the socket).
        let mut queued = request(&["SET", "a", &"x".repeat(300 * 1024)]);
        queued.extend_from_slice(&request(&["BLPOP", "hold2", "0"]));
        queued.extend_from_slice(&request(&["PING"]).repeat(34 * 1024));
        c.writer.write_all(&queued).unwrap();
        thread::sleep(Duration::from_millis(300));

        // Unblocked, the read ahead replays and `hold2` still being empty
        // parks the client again with about half of it still to run. What
        // it holds on top of the stored value is then the one vector the
        // read ahead was read into — not a grown buffer's on top of a
        // still-holding `carried`'s.
        assert_eq!(ctl.cmd(&["RPUSH", "hold", "v"]), V::Int(1));
        thread::sleep(Duration::from_millis(500));
        assert!(
            listed(&mut ctl, &name),
            "{io}: the second BLPOP never parked"
        );

        let held = info_field(&mut ctl, "memory", "used_memory") - before;
        assert!(
            held < 1_650_000,
            "{io}: a client holding under a megabyte showed {held} — its read ahead was copied into a second allocation"
        );
        drop(c);
    }
}

/// What the read-ahead's vector becomes while it replays is given back when
/// the replay ends: it is the client's query buffer until then, and a
/// connection that runs small commands afterwards is not left holding a
/// large one. (Kept, a thousand released clients that had each sent a
/// megabyte showed hundreds of megabytes of `used_memory` after.)
#[test]
fn the_buffer_a_read_ahead_became_is_given_back() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let name = format!("give-back-{io}");
        let mut c = blocked_client(&server, &mut ctl, &name, &["BLPOP", "hold", "0"]);
        let before = info_field(&mut ctl, "memory", "used_memory");

        // About 860KB behind the `BLPOP`, all small requests — none marks
        // the buffer as its own — then released twice: the read-ahead's
        // vector becomes the query buffer on tokio and the replay runs it
        // to its end. (On io_uring a parked client is not read; what was
        // sent replays out of the socket the same way.)
        let mut queued = request(&["BLPOP", "hold2", "0"]);
        queued.extend_from_slice(&request(&["PING"]).repeat(57 * 1024));
        c.writer.write_all(&queued).unwrap();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(ctl.cmd(&["RPUSH", "hold", "v"]), V::Int(1));
        thread::sleep(Duration::from_millis(500));
        assert!(
            listed(&mut ctl, &name),
            "{io}: the second BLPOP never parked"
        );
        assert_eq!(ctl.cmd(&["RPUSH", "hold2", "v"]), V::Int(1));
        thread::sleep(Duration::from_millis(500));
        assert!(
            listed(&mut ctl, &name),
            "{io}: the client did not run its read-ahead out"
        );

        // Nothing of the requests is left but what has not been answered:
        // the query buffer the read-ahead became is small again. Kept, it
        // showed about a megabyte more.
        let held = info_field(&mut ctl, "memory", "used_memory") - before;
        assert!(
            held < 500_000,
            "{io}: the drained read-ahead's allocation stayed as the query buffer: {held}"
        );
        drop(c);
    }
}

/// A request that crosses what one read offered completes past it — as one
/// a read ends within did — and what it ran past is then run: nothing of
/// the offered tail is left still un-offered. (Counted as still held, the
/// tail the one request ran through was offered against the next read too:
/// a parked client that sent one big request and was released closed on
/// the turn after its request ran, its offered end wrapped — a panic on a
/// debug build, which is what CI runs.)
#[test]
fn a_request_that_ran_past_the_offer_is_not_still_held() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let name = format!("past-{io}");
        let mut c = blocked_client(&server, &mut ctl, &name, &["BLPOP", "hold", "0"]);

        // One big request behind the `BLPOP`: read ahead whole on tokio and
        // handed to the buffer once released, where the one request starts
        // inside the first offered part and runs the whole tail through.
        c.writer
            .write_all(&request(&["SET", "big", &"x".repeat(600 * 1024)]))
            .unwrap();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(ctl.cmd(&["RPUSH", "hold", "v"]), V::Int(1));

        // The blocked reply, then the request's, then one it is still there
        // to answer: the connection is not lost to its own replay.
        assert_eq!(c.read(), V::Arr(vec![s("hold"), s("v")]));
        assert_eq!(c.read(), s("OK"));
        assert_eq!(c.cmd(&["PING"]), s("PONG"));
        drop(c);
    }
}

/// While a read-ahead is still being offered a turn at a time, a reply that
/// must wait is written as any other is: the client is read meanwhile, or
/// its sends block against the replies it is not reading. (On io_uring the
/// write matched neither arm once the read-ahead was handed over —
/// `carried` empty, the tail not yet offered — and a client sending
/// against its stalled replies hung for as long as they did.)
#[test]
fn a_client_sends_while_its_replay_waits_to_be_written() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        // A value big enough that its `GET` cannot be written at once.
        assert_eq!(
            ctl.cmd(&["SET", "v", &"x".repeat(8 * 1024 * 1024)]),
            s("OK")
        );
        let name = format!("replay-write-{io}");
        let mut c = server.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", &name]), s("OK"));

        // `GET v` stalls the write. Behind it, enough small requests to
        // fill the early read and reach `carried`, then another `GET v`
        // and a tail of more: handed over on release, the second `GET v`'s
        // reply stalls while the tail is still to be offered.
        c.send(&["GET", "v"]);
        let mut queued = request(&["GET", "k"]).repeat(12 * 1024);
        queued.extend_from_slice(&request(&["GET", "v"]));
        queued.extend_from_slice(&request(&["GET", "k"]).repeat(20 * 1024));
        c.writer.write_all(&queued).unwrap();
        thread::sleep(Duration::from_millis(400));
        // Reading the stalled reply lets the write out and the replay in.
        assert_eq!(c.read(), V::Str("x".repeat(8 * 1024 * 1024)));
        thread::sleep(Duration::from_millis(400));

        // The client sends on, never reading: what it sends must keep being
        // read. Hung against the stalled write instead, its send stops once
        // the sockets' room is spent.
        let mut writer = c.writer.try_clone().unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let chunk = request(&["PING"]).repeat(8 * 1024);
            let mut sent = 0usize;
            while sent < 12 * 1024 * 1024 && writer.write_all(&chunk).is_ok() {
                sent += chunk.len();
            }
            let _ = done_tx.send(());
        });
        assert!(
            done_rx.recv_timeout(Duration::from_secs(15)).is_ok(),
            "{io}: the client's sends hung behind its stalled replies"
        );
        drop(c);
    }
}

/// What has already run is not held against a client that waits: a request
/// that completed in the same read the blocking command arrived in leaves
/// nothing to count, so the client stays — counted for what it still
/// holds, not for what it sent. (Counted with the run request's span, it
/// was closed once it had sent 450KB more; Redis keeps it.)
#[test]
fn what_already_ran_is_not_counted_against_a_waiting_client() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"]),
            s("OK")
        );
        let mut c = server.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", "ran"]), s("OK"));

        // A 700KB `SET` and the `BLPOP` after it in one write: the SET runs,
        // the wait begins, and what the SET's bytes were is done with.
        let filler = "x".repeat(700_000);
        let mut first = request(&["SET", "filler", &filler]);
        first.extend_from_slice(&request(&["BLPOP", "hold", "0"]));
        c.writer.write_all(&first).unwrap();
        wait_blocked(&mut ctl, 1);
        assert_eq!(ctl.cmd(&["EXISTS", "filler"]), V::Int(1));

        // 450KB more: past the limit only with the run request still
        // counted — the client is kept.
        c.writer
            .write_all(&request(&["PING"]).repeat(28 * 1024))
            .unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(
            listed(&mut ctl, "ran"),
            "{io}: closed for a request that already ran"
        );

        // Enough more that what it still holds is over the limit on its
        // own: now the client is closed. (The io_uring loop does not read a
        // waiting client, so there its sends stay in the socket.)
        if io == "tokio" {
            let mut writer = c.writer.try_clone().unwrap();
            writer
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let chunk = request(&["PING"]).repeat(4 * 1024);
            let flood = thread::spawn(move || while writer.write_all(&chunk).is_ok() {});
            assert!(
                leaves_within(&mut ctl, "ran", Duration::from_secs(15)),
                "{io}: kept while holding past the limit"
            );
            drop(c);
            let _ = flood.join();
        }
    }
}

/// What a client that sends while its replies wait to be written is held
/// to: the parse buffer's unread part counts with `carried`, not `carried`
/// alone. On io_uring the read the stalled write is raced with lands in
/// the parse buffer itself — a request whose head has parsed reserves the
/// buffer for its declared bulk, and that read fills it. Under a 1MB
/// limit a client holding about 800KB of a still-incomplete request,
/// split between the parse buffer and `carried`, is closed once it has
/// sent 330KB more; counted on `carried` alone, as before, it was kept.
/// (On the tokio loop the read ahead always lands in `carried`, so the
/// same sends close it under either accounting.)
#[test]
fn what_a_stalled_write_reads_into_the_buffer_is_bounded_too() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        // A value whose `GET` answers with more than a socket holds: the
        // client's replies stall on it, and what it sends meanwhile is
        // read ahead.
        assert_eq!(ctl.cmd(&["SET", "v", &"x".repeat(8 << 20)]), s("OK"));
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"]),
            s("OK")
        );
        let name = format!("stalled-{io}");
        let mut c = server.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", &name]), s("OK"));

        // `GET v`, then a `SET` declaring the longest bulk the limit allows,
        // of which only its head and about 800KB of body are sent: the
        // request is still incomplete. The write stalls and the read it is
        // raced with pulls part of those 800KB into the parse buffer (on
        // io_uring, where the buffer is sized for the declared bulk) or into
        // `carried`; the rest follows into `carried` while the write waits.
        let body = "y".repeat((1 << 20) - 2);
        let full = request(&["SET", "k", &body]);
        let mut first = request(&["GET", "v"]);
        first.extend_from_slice(&full[..800 * 1024]);
        c.writer.write_all(&first).unwrap();

        // 330KB more, the rest of the body and `PING`s: past the limit
        // counted with the parse buffer's part — buffer and `carried`
        // together hold everything sent after the `GET`, wherever each read
        // landed — under it counted on `carried` alone on io_uring.
        thread::sleep(Duration::from_millis(500));
        let more: Vec<u8> = full[800 * 1024..]
            .iter()
            .chain(request(&["PING"]).iter().cycle())
            .copied()
            .take(330 * 1024)
            .collect();
        c.writer.write_all(&more).unwrap();

        assert!(
            leaves_within(&mut ctl, &name, Duration::from_secs(15)),
            "{io}: a client holding past the limit was kept"
        );
        drop(c);
    }
}

/// A client that keeps sending while it never reads a reply is read ahead
/// while its replies wait to be written — `read_while_writing`, on either
/// loop — and the same `client-query-buffer-limit` binds what it holds.
#[test]
fn a_client_that_sends_past_replies_it_never_reads_is_held_to_the_limit() {
    for &io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        assert_eq!(
            ctl.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"]),
            s("OK")
        );
        assert_eq!(ctl.cmd(&["SET", "big", &"x".repeat(512 * 1024)]), s("OK"));
        let mut c = server.conn();
        assert_eq!(c.cmd(&["CLIENT", "SETNAME", "piler"]), s("OK"));

        // `GET`s of a half-megabyte value — replies the client never reads,
        // so its writes stall and the sends behind them are read ahead —
        // then sends past the limit, in the same stream.
        let mut writer = c.writer.try_clone().unwrap();
        writer
            .set_write_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut bytes = request(&["GET", "big"]).repeat(10);
        bytes.extend_from_slice(&request(&["SET", "pad", &"y".repeat(256 * 1024)]).repeat(5));
        let ping_chunk = request(&["PING"]).repeat(64 * 1024);
        let sending = thread::spawn(move || {
            if writer.write_all(&bytes).is_err() {
                return;
            }
            while writer.write_all(&ping_chunk).is_ok() {}
        });
        assert!(
            leaves_within(&mut ctl, "piler", Duration::from_secs(20)),
            "{io}: a client read ahead past the limit was kept"
        );
        drop(c);
        let _ = sending.join();
    }
}

/// The id `CLIENT ID` gives `c`, as `CLIENT UNBLOCK` takes it.
fn client_id(c: &mut Conn) -> String {
    let V::Int(id) = c.cmd(&["CLIENT", "ID"]) else {
        panic!("CLIENT ID is a number");
    };
    id.to_string()
}

/// A client whose blocking pop ends with nothing — `CLIENT UNBLOCK`, here,
/// or its timeout — wakes nobody behind it: it took nothing, and there is
/// nothing for them to look at. It used to wake the client next in line,
/// which left its wait only to find nothing and wait again, and was not
/// listed as blocked meanwhile: a `CLIENT UNBLOCK` for it then was answered
/// 0, and it stayed blocked. Redis's unit/pause unblocks two `BLPOP`s on
/// one key one after the other. The test build holds every wait, on
/// `KIVIDB_TEST_PARK_DELAY_MS`, before its client is listed: a client woken
/// for nothing is off the list for that long.
#[test]
fn a_pop_that_ends_with_nothing_wakes_nobody_behind_it() {
    for &io in io_models() {
        for how in ["TIMEOUT", "ERROR"] {
            let server =
                Server::start_with_env(io, 4, &[], &[("KIVIDB_TEST_PARK_DELAY_MS", "500")]);
            let mut ctl = server.conn();
            let mut first = server.conn();
            let first_id = client_id(&mut first);
            first.send(&["BLPOP", "k", "0"]);
            wait_blocked(&mut ctl, 1);
            let mut second = server.conn();
            let second_id = client_id(&mut second);
            second.send(&["BLPOP", "k", "0"]);
            wait_blocked(&mut ctl, 2);
            assert_eq!(
                ctl.cmd(&["CLIENT", "UNBLOCK", &first_id, how]),
                V::Int(1),
                "{io} {how}"
            );
            // Written once the dispatch that ended it is over, wake-ups and
            // all. A client woken then would be in the half second's hold
            // for the next tenth of a second at least.
            match (how, first.read()) {
                ("TIMEOUT", V::Nil) => {}
                ("ERROR", V::Err(e)) if e.starts_with("UNBLOCKED") => {}
                (_, reply) => panic!("{io} {how}: {reply:?}"),
            }
            thread::sleep(Duration::from_millis(100));
            assert_eq!(
                ctl.cmd(&["CLIENT", "UNBLOCK", &second_id, "TIMEOUT"]),
                V::Int(1),
                "{io} {how}: the client behind was not listed as blocked"
            );
            assert_eq!(second.read(), V::Nil, "{io} {how}");
        }
    }
}

/// A `CLIENT UNBLOCK` that lands as the client's wait ends otherwise — woken
/// by a push that someone else's pop then took — is answered 1, and is done:
/// the client is answered as it says, not left blocked after finding
/// nothing. The test build holds a woken client, on
/// `KIVIDB_TEST_WOKEN_DELAY_MS`, before it is taken off the list.
#[test]
fn an_unblock_as_the_client_is_woken_is_not_lost() {
    for &io in io_models() {
        for how in ["TIMEOUT", "ERROR"] {
            let server =
                Server::start_with_env(io, 4, &[], &[("KIVIDB_TEST_WOKEN_DELAY_MS", "500")]);
            let mut ctl = server.conn();
            let mut c = server.conn();
            let id = client_id(&mut c);
            c.send(&["BLPOP", "k", "0"]);
            wait_blocked(&mut ctl, 1);
            // Pushed and popped in one go: the client is woken for an
            // element that is gone by the time it looks. The reply waits
            // for it to look, a tenth of a second at most: it is held for
            // half a second, and is still waiting when the unblock lands.
            assert_eq!(ctl.cmd(&["MULTI"]), s("OK"));
            assert_eq!(ctl.cmd(&["LPUSH", "k", "x"]), s("QUEUED"));
            assert_eq!(ctl.cmd(&["LPOP", "k"]), s("QUEUED"));
            assert_eq!(ctl.cmd(&["EXEC"]), V::Arr(vec![V::Int(1), s("x")]), "{io}");
            assert_eq!(
                ctl.cmd(&["CLIENT", "UNBLOCK", &id, how]),
                V::Int(1),
                "{io} {how}"
            );
            match (how, c.read()) {
                ("TIMEOUT", V::Nil) => {}
                ("ERROR", V::Err(e)) if e.starts_with("UNBLOCKED") => {}
                (_, reply) => panic!("{io} {how}: {reply:?}"),
            }
            wait_blocked(&mut ctl, 0);
        }
    }
}

/// A `BLPOP` inside `MULTI`, which cannot wait, on an empty key that a
/// client is blocked on, takes nothing and wakes nobody: the blocked client
/// stays listed, and `CLIENT UNBLOCK` reaches it. The test build holds every
/// wait, on `KIVIDB_TEST_PARK_DELAY_MS`: a client woken for nothing would be
/// off the list for that long.
#[test]
fn a_pop_in_multi_that_finds_nothing_wakes_nobody() {
    for &io in io_models() {
        let server = Server::start_with_env(io, 4, &[], &[("KIVIDB_TEST_PARK_DELAY_MS", "500")]);
        let mut ctl = server.conn();
        let mut c = server.conn();
        let id = client_id(&mut c);
        c.send(&["BLPOP", "k", "0"]);
        wait_blocked(&mut ctl, 1);
        assert_eq!(ctl.cmd(&["MULTI"]), s("OK"));
        assert_eq!(ctl.cmd(&["BLPOP", "k", "0"]), s("QUEUED"));
        assert_eq!(ctl.cmd(&["EXEC"]), V::Arr(vec![V::Nil]), "{io}");
        thread::sleep(Duration::from_millis(100));
        assert_eq!(
            ctl.cmd(&["CLIENT", "UNBLOCK", &id, "TIMEOUT"]),
            V::Int(1),
            "{io}: the blocked client was not listed as blocked"
        );
        assert_eq!(c.read(), V::Nil, "{io}");
    }
}

/// A client woken by a push and unblocked before it looks leaves the
/// element to the client behind it: `ERROR` takes nothing and passes the
/// turn on, `TIMEOUT` either takes it or passes it on. Either way the
/// element goes to exactly one of them. The test build holds a woken
/// client, on `KIVIDB_TEST_WOKEN_DELAY_MS`, before it is taken off the list.
#[test]
fn a_client_unblocked_as_a_push_wakes_it_leaves_the_element_to_the_next() {
    for &io in io_models() {
        for how in ["ERROR", "TIMEOUT"] {
            let server =
                Server::start_with_env(io, 4, &[], &[("KIVIDB_TEST_WOKEN_DELAY_MS", "500")]);
            let mut ctl = server.conn();
            let mut first = server.conn();
            let first_id = client_id(&mut first);
            first.send(&["BLPOP", "k", "0"]);
            wait_blocked(&mut ctl, 1);
            let mut second = server.conn();
            let second_id = client_id(&mut second);
            second.send(&["BLPOP", "k", "0"]);
            wait_blocked(&mut ctl, 2);
            // The reply waits a tenth of a second at most for the woken
            // client to look; it is held for half a second.
            assert_eq!(ctl.cmd(&["LPUSH", "k", "x"]), V::Int(1), "{io} {how}");
            assert_eq!(
                ctl.cmd(&["CLIENT", "UNBLOCK", &first_id, how]),
                V::Int(1),
                "{io} {how}"
            );
            let first_got = first.read();
            let started = Instant::now();
            match (how, first_got) {
                ("ERROR", V::Err(e)) if e.starts_with("UNBLOCKED") => {
                    assert_eq!(second.read(), strs(&["k", "x"]), "{io} {how}");
                }
                ("TIMEOUT", V::Nil) => {
                    assert_eq!(second.read(), strs(&["k", "x"]), "{io} {how}");
                }
                ("TIMEOUT", got) if got == strs(&["k", "x"]) => {
                    // Taken by the first: the second is still waiting.
                    assert_eq!(
                        ctl.cmd(&["CLIENT", "UNBLOCK", &second_id, "TIMEOUT"]),
                        V::Int(1),
                        "{io} {how}"
                    );
                    assert_eq!(second.read(), V::Nil, "{io} {how}");
                }
                (_, got) => panic!("{io} {how}: {got:?}"),
            }
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "{io} {how}: the element waited {:?}",
                started.elapsed()
            );
            assert_eq!(ctl.cmd(&["LLEN", "k"]), V::Int(0), "{io} {how}");
        }
    }
}
