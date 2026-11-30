#![allow(clippy::disallowed_methods)]
// tests/quoted_inline.rs
//
// An inline request with quoted arguments (`SET "a b" 'c'`) is put into the
// other form where it stands in the query buffer, before it is read: a
// count, and each argument with its length. That form is longer, or with
// escapes shorter, than the line it replaces, and what follows the request
// in the buffer moves with it. Every request that has arrived runs, and is
// answered, without the client sending anything more (#1099): one after
// another quoted, mixed with RESP, a thousand in one write as
// `redis-cli --pipe` sends them, and while a pause holds one.
//
// Every test runs a real `kividb` on each I/O model there is: tokio
// everywhere, and io_uring as well on Linux.

use std::io::{BufRead, BufReader, Read, Write};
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

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                // Long enough for anything that has arrived to be answered,
                // short enough that a reply that waits for more input fails
                // the test rather than hanging it.
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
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

    /// `bytes`, in one write.
    fn write(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        self.write(&request(args));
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

    /// The next `n` replies.
    fn replies(&mut self, n: usize) -> Vec<V> {
        (0..n).map(|_| self.read()).collect()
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
    fn start(io: &str) -> Self {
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

// ── Tests ─────────────────────────────────────────────────────────────────────

/// The request the issue gives: a quoted `SET` and a `GET` behind it, sent
/// together, are both answered.
#[test]
fn a_quoted_set_and_a_get_in_one_write_are_both_answered() {
    for io in io_models() {
        let server = Server::start(io);
        let mut c = server.conn();
        c.write(b"SET \"k\" \"v\"\r\nGET k\r\n");
        assert_eq!(c.replies(2), vec![s("OK"), s("v")], "{io}");
        // With bare `\n`, as `redis-cli --pipe` ends lines.
        c.write(b"SET 'k2' \"v 2\"\nGET k2\n");
        assert_eq!(c.replies(2), vec![s("OK"), s("v 2")], "{io}");
    }
}

/// Each quoted request moves the ones behind it again.
#[test]
fn quoted_requests_one_after_another_in_one_write_are_all_answered() {
    for io in io_models() {
        let server = Server::start(io);
        let mut c = server.conn();
        let mut sent = Vec::new();
        for i in 0..20 {
            sent.extend_from_slice(format!("SET \"key {i}\" 'value {i}'\r\n").as_bytes());
        }
        for i in 0..20 {
            sent.extend_from_slice(format!("GET \"key {i}\"\r\n").as_bytes());
        }
        c.write(&sent);
        let mut want = vec![s("OK"); 20];
        want.extend((0..20).map(|i| s(&format!("value {i}"))));
        assert_eq!(c.replies(40), want, "{io}");
    }
}

/// Quoted inline requests, plain inline ones and RESP ones, in turn.
#[test]
fn quoted_requests_mixed_with_resp_requests_are_all_answered() {
    for io in io_models() {
        let server = Server::start(io);
        let mut c = server.conn();
        let mut sent = Vec::new();
        sent.extend_from_slice(&request(&["SET", "a", "1"]));
        sent.extend_from_slice(b"SET \"b\" \"2\"\r\n");
        sent.extend_from_slice(&request(&["INCR", "a"]));
        sent.extend_from_slice(b"APPEND 'b' \"x y\"\r\n");
        sent.extend_from_slice(b"GET a\r\n");
        sent.extend_from_slice(&request(&["GET", "b"]));
        sent.extend_from_slice(b"ECHO \"last\"\r\n");
        c.write(&sent);
        assert_eq!(
            c.replies(7),
            vec![
                s("OK"),
                s("OK"),
                V::Int(2),
                V::Int(4),
                s("2"),
                s("2x y"),
                s("last"),
            ],
            "{io}"
        );
    }
}

/// With escapes the RESP form is shorter than the line: what follows moves
/// the other way, and is answered too.
#[test]
fn quoted_requests_whose_resp_form_is_shorter_are_all_answered() {
    for io in io_models() {
        let server = Server::start(io);
        let mut c = server.conn();
        // 200 escapes of four bytes, each one byte of the value.
        let escaped = "\\x41".repeat(200);
        let mut sent = Vec::new();
        for i in 0..5 {
            sent.extend_from_slice(format!("SET k{i} \"{escaped}\"\r\n").as_bytes());
        }
        sent.extend_from_slice(b"STRLEN k0\r\n");
        sent.extend_from_slice(&request(&["STRLEN", "k4"]));
        c.write(&sent);
        let mut want = vec![s("OK"); 5];
        want.extend([V::Int(200), V::Int(200)]);
        assert_eq!(c.replies(7), want, "{io}");
        assert_eq!(c.cmd(&["GET", "k2"]), s(&"A".repeat(200)), "{io}");
    }
}

/// The issue's bulk import: 1,000 quoted `SET`s in one stream, as
/// `redis-cli --pipe` sends them, are all applied and answered.
#[test]
fn a_thousand_quoted_sets_in_one_stream_are_all_applied() {
    for io in io_models() {
        let server = Server::start(io);
        let mut c = server.conn();
        let mut sent = Vec::new();
        for i in 0..1000 {
            sent.extend_from_slice(format!("SET \"key:{i}\" \"value {i}\"\n").as_bytes());
        }
        sent.extend_from_slice(b"DBSIZE\n");
        // Written from another thread: the replies come back while it is
        // still sending.
        let mut writer = c.writer.try_clone().unwrap();
        let sending = thread::spawn(move || writer.write_all(&sent).unwrap());
        let replies = c.replies(1001);
        sending.join().unwrap();
        assert!(replies[..1000].iter().all(|r| *r == s("OK")), "{io}");
        assert_eq!(replies[1000], V::Int(1000), "{io}");
        assert_eq!(c.cmd(&["GET", "key:999"]), s("value 999"), "{io}");
    }
}

/// A quoted write held by `CLIENT PAUSE`, with more sent behind it while it
/// waits: the client stays, and everything is answered once the pause ends.
#[test]
fn a_quoted_write_held_by_a_pause_with_more_sent_behind_it_is_answered() {
    for io in io_models() {
        let server = Server::start(io);
        let mut ctl = server.conn();
        let mut c = server.conn();
        assert_eq!(
            ctl.cmd(&["CLIENT", "PAUSE", "1000", "WRITE"]),
            s("OK"),
            "{io}"
        );
        c.write(b"SET \"held\" \"value\"\r\n");
        thread::sleep(Duration::from_millis(200));
        c.write(b"GET \"held\"\r\n");
        assert_eq!(c.replies(2), vec![s("OK"), s("value")], "{io}");
    }
}
