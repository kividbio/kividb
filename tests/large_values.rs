#![allow(clippy::disallowed_methods)]
// tests/large_values.rs
//
// Strings of tens of megabytes. A GET's reply is written from the value
// itself (`big_reply`): its bytes are those of the moment the GET ran,
// whatever is done to the key before the client has read them; they count
// against `client-output-buffer-limit`; a client that is killed or goes lets
// go of them; and other clients of the same thread are served meanwhile.
// A SET's value is read into the block the key keeps (`big_argument`): it is
// what was sent however it was cut into reads, a length alone takes no memory,
// and what is logged and sent to replicas is the value.
// Real `kividb` processes, each on both I/O models; one test at a time, for
// the memory they take.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MB: usize = 1 << 20;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// `len` bytes that differ from place to place and from one `seed` to
/// another, line ends among them.
fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// A request, as a client sends it.
fn encode(args: &[&[u8]]) -> Vec<u8> {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        buf.extend_from_slice(a);
        buf.extend_from_slice(b"\r\n");
    }
    buf
}

/// A bulk string, as the server sends it.
fn bulk(data: &[u8]) -> Vec<u8> {
    let mut out = format!("${}\r\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn send(&mut self, args: &[&[u8]]) {
        self.writer.write_all(&encode(args)).unwrap();
    }

    /// Read exactly `want`, and say where it differs if it does.
    fn expect(&mut self, want: &[u8], what: &str) {
        let mut got = vec![0u8; want.len()];
        self.reader
            .read_exact(&mut got)
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        if got != want {
            let at = got.iter().zip(want).position(|(a, b)| a != b).unwrap();
            let end = (at + 40).min(want.len());
            panic!(
                "{what}: differs at {at} of {}: {:?}, not {:?}",
                want.len(),
                String::from_utf8_lossy(&got[at..end]),
                String::from_utf8_lossy(&want[at..end])
            );
        }
    }

    /// Send, and expect this very reply.
    fn gives(&mut self, args: &[&[u8]], want: &[u8]) {
        self.send(args);
        self.expect(want, &String::from_utf8_lossy(args[0]));
    }

    fn ok(&mut self, args: &[&[u8]]) {
        self.gives(args, b"+OK\r\n");
    }

    /// A reply of one line, or a bulk string's text.
    fn text(&mut self, args: &[&str]) -> String {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.send(&args);
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end();
        match line.strip_prefix('$') {
            Some(len) => {
                let mut data = vec![0u8; len.parse::<usize>().unwrap() + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(data.len() - 2);
                String::from_utf8_lossy(&data).into_owned()
            }
            None => line.to_string(),
        }
    }

    /// How many bytes came before the server closed the connection; `None`
    /// if it did not within `time`.
    fn read_until_closed(&mut self, time: Duration) -> Option<usize> {
        if self.writer.set_read_timeout(Some(time)).is_err() {
            return Some(0);
        }
        let mut sink = vec![0u8; MB];
        let mut total = 0;
        loop {
            match self.reader.read(&mut sink) {
                Ok(0) => return Some(total),
                Ok(n) => total += n,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => return Some(total),
                Err(_) => return None,
            }
        }
    }
}

struct Server {
    port: u16,
    child: Child,
    dir: std::path::PathBuf,
}

fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    }
}

impl Server {
    /// One worker thread, so that every connection is that thread's.
    fn start(io_model: &str, extra: &[&str]) -> Self {
        Self::start_in(tempfile::tempdir().unwrap().keep(), io_model, extra)
    }

    fn start_in(dir: std::path::PathBuf, io_model: &str, extra: &[&str]) -> Self {
        let (child, port) = common::start_verified(|port| {
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("server.log"))
                .unwrap();
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(&dir)
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--io-model", io_model, "--threads", "1"])
                .args(extra)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(log)
                .spawn()
                .expect("could not start kividb")
        });
        Server { port, child, dir }
    }

    fn conn(&self) -> Conn {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream.set_nodelay(true).unwrap();
        Conn {
            writer: stream.try_clone().unwrap(),
            reader: BufReader::new(stream),
        }
    }

    fn info(&self, name: &str) -> u64 {
        let info = self.conn().text(&["INFO", "everything"]);
        info.lines()
            .find_map(|l| l.strip_prefix(&format!("{name}:")))
            .unwrap_or_else(|| panic!("no {name} in INFO"))
            .trim()
            .parse()
            .unwrap()
    }

    /// Wait until `true`, for ten seconds.
    fn until(&self, what: &str, mut done: impl FnMut(&Server) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The most output any client has waiting (`omem`).
    fn waiting(&self) -> usize {
        self.conn()
            .text(&["CLIENT", "LIST"])
            .split_whitespace()
            .filter_map(|word| word.strip_prefix("omem=")?.parse().ok())
            .max()
            .unwrap_or(0)
    }

    /// A client that has asked for `key`, of `len` bytes, and reads nothing:
    /// its reply is under way.
    fn asked_for(&self, key: &str, len: usize) -> Conn {
        let mut c = self.conn();
        c.send(&[b"GET", key.as_bytes()]);
        self.until("a reply under way", |s| s.waiting() >= len);
        c
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const SIZES: &[usize] = &[
    1,
    4095,
    32 * 1024,
    64 * 1024 - 1,
    64 * 1024,
    64 * 1024 + 1,
    128 * 1024 - 1,
    128 * 1024,
    256 * 1024,
    MB - 9,
    MB,
    MB + 1,
    4 * MB + 3,
    32 * MB + 5,
];

/// Every size comes back as it was sent, alone, over itself with another
/// value of the same length, and with the time to live a `SET` gives it.
#[test]
fn every_size_reads_back_byte_for_byte() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        for (i, &len) in SIZES.iter().enumerate() {
            for round in 0..3 {
                let value = bytes((i * 10 + round) as u64, len);
                if round == 2 {
                    c.ok(&[b"SET", b"k", &value, b"PX", b"600000"]);
                    assert!(c.text(&["PTTL", "k"]).trim_start_matches(':') > "0");
                } else {
                    c.ok(&[b"SET", b"k", &value]);
                }
                c.gives(&[b"GET", b"k"], &bulk(&value));
                c.gives(&[b"STRLEN", b"k"], format!(":{len}\r\n").as_bytes());
            }
        }
        // RESP3 replies the same bulk string.
        let value = bytes(77, 3 * MB);
        c.ok(&[b"SET", b"k", &value]);
        let mut three = server.conn();
        three.send(&[b"HELLO", b"3"]);
        three.send(&[b"PING"]);
        let mut line = String::new();
        while line != "+PONG\r\n" {
            line.clear();
            three.reader.read_line(&mut line).unwrap();
        }
        three.gives(&[b"GET", b"k"], &bulk(&value));
        three.gives(&[b"GET", b"none"], b"_\r\n");
    }
}

/// Replies come in the order of the requests, large and small, whichever
/// command and however they are written; read as they come, and only once
/// all has been sent.
#[test]
fn a_pipeline_of_large_and_small_replies_keeps_its_order() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let a = bytes(1, 5 * MB + 1);
        let b = bytes(2, 64 * 1024);
        let d = bytes(3, 300_000);
        c.ok(&[b"SET", b"a", &a]);
        c.ok(&[b"SET", b"b", &b]);
        c.ok(&[b"SET", b"s", b"small"]);
        c.gives(&[b"HSET", b"h", b"f", &d], b":1\r\n");
        let mut requests = Vec::new();
        let mut replies = Vec::new();
        let mut add = |args: &[&[u8]], reply: &[u8]| {
            requests.extend_from_slice(&encode(args));
            replies.extend_from_slice(reply);
        };
        for round in 0..4 {
            add(&[b"GET", b"s"], b"$5\r\nsmall\r\n");
            add(&[b"GET", b"a"], &bulk(&a));
            add(&[b"GET", b"b"], &bulk(&b));
            add(&[b"INCR", b"n"], format!(":{}\r\n", round + 1).as_bytes());
            add(&[b"MGET", b"b", b"none", b"a"], &{
                let mut out = b"*3\r\n".to_vec();
                out.extend_from_slice(&bulk(&b));
                out.extend_from_slice(b"$-1\r\n");
                out.extend_from_slice(&bulk(&a));
                out
            });
            add(&[b"HGET", b"h", b"f"], &bulk(&d));
            add(
                &[b"GETRANGE", b"a", b"3", b"400002"],
                &bulk(&a[3..=400_002]),
            );
            add(&[b"MULTI"], b"+OK\r\n");
            add(&[b"GET", b"a"], b"+QUEUED\r\n");
            add(&[b"INCR", b"m"], b"+QUEUED\r\n");
            add(&[b"EXEC"], &{
                let mut out = b"*2\r\n".to_vec();
                out.extend_from_slice(&bulk(&a));
                out.extend_from_slice(format!(":{}\r\n", round + 1).as_bytes());
                out
            });
            add(&[b"SET", b"c", &d], b"+OK\r\n");
            add(&[b"GET", b"c"], &bulk(&d));
            add(&[b"LLEN", b"a"], WRONG);
            #[cfg(feature = "lua")]
            add(
                &[b"EVAL", b"return redis.call('GET', KEYS[1])", b"1", b"a"],
                &bulk(&a),
            );
        }
        // Read while it is sent.
        let mut writer = c.writer.try_clone().unwrap();
        let sent = requests.clone();
        let sender = std::thread::spawn(move || writer.write_all(&sent).unwrap());
        c.expect(&replies, "read as it came");
        sender.join().unwrap();
        // And only once all of it is sent.
        c.gives(&[b"DEL", b"n", b"m"], b":2\r\n");
        c.writer.write_all(&requests).unwrap();
        c.expect(&replies, "sent whole, then read");
        // A client that has sent all it will still gets its replies.
        c.gives(&[b"DEL", b"n", b"m"], b":2\r\n");
        c.writer.write_all(&requests).unwrap();
        c.writer.shutdown(std::net::Shutdown::Write).unwrap();
        c.expect(&replies, "sent whole, and no more to come");
    }
}

const WRONG: &[u8] = b"-WRONGTYPE Operation against a key holding the wrong kind of value\r\n";

/// What a client is sent is the value as it was when its GET ran, though the
/// key is written over, changed in place, deleted, expired or flushed before
/// the client reads it; and the key is what those made it.
#[test]
fn a_reply_under_way_keeps_the_bytes_it_began_with() {
    let _turn = serial();
    const LEN: usize = 24 * MB;
    type Change = (&'static str, fn(&mut Conn, &mut Vec<u8>));
    let changes: &[Change] = &[
        ("SET of the same length", |c, v| {
            *v = bytes(9, v.len());
            c.ok(&[b"SET", b"k", v]);
        }),
        ("SET of another length", |c, v| {
            *v = bytes(9, v.len() / 2);
            c.ok(&[b"SET", b"k", v]);
        }),
        ("APPEND", |c, v| {
            v.extend_from_slice(b"tail");
            c.gives(
                &[b"APPEND", b"k", b"tail"],
                format!(":{}\r\n", v.len()).as_bytes(),
            );
        }),
        ("SETRANGE", |c, v| {
            let at = v.len() - 100;
            v[at..at + 5].copy_from_slice(b"patch");
            c.gives(
                &[b"SETRANGE", b"k", at.to_string().as_bytes(), b"patch"],
                format!(":{}\r\n", v.len()).as_bytes(),
            );
        }),
        ("SETBIT", |c, v| {
            let at = v.len() - 7;
            let was = v[at] & 1;
            v[at] ^= 1;
            c.gives(
                &[
                    b"SETBIT",
                    b"k",
                    (at * 8 + 7).to_string().as_bytes(),
                    (1 - was).to_string().as_bytes(),
                ],
                format!(":{was}\r\n").as_bytes(),
            );
        }),
        ("BITFIELD", |c, v| {
            let at = v.len() - 9;
            v[at] = 200;
            c.send(&[b"BITFIELD_RO", b"k", b"GET", b"u8", b"0"]);
            c.expect(format!("*1\r\n:{}\r\n", v[0]).as_bytes(), "BITFIELD_RO");
            c.send(&[
                b"BITFIELD",
                b"k",
                b"SET",
                b"u8",
                (at * 8).to_string().as_bytes(),
                b"200",
                b"GET",
                b"u8",
                b"8",
            ]);
            let mut line = String::new();
            c.reader.read_line(&mut line).unwrap();
            assert_eq!(line, "*2\r\n");
            line.clear();
            c.reader.read_line(&mut line).unwrap();
            c.expect(format!(":{}\r\n", v[1]).as_bytes(), "BITFIELD GET");
        }),
        ("DEL", |c, v| {
            v.clear();
            c.gives(&[b"DEL", b"k"], b":1\r\n");
        }),
        ("expiry", |c, v| {
            v.clear();
            c.gives(&[b"PEXPIRE", b"k", b"1"], b":1\r\n");
            std::thread::sleep(Duration::from_millis(20));
        }),
        ("RENAME over it", |c, v| {
            *v = b"other".to_vec();
            c.ok(&[b"SET", b"other", b"other"]);
            c.ok(&[b"RENAME", b"other", b"k"]);
        }),
        ("FLUSHALL", |c, v| {
            v.clear();
            c.ok(&[b"FLUSHALL"]);
        }),
    ];
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        for (what, change) in changes {
            let mut value = bytes(5, LEN);
            let before = bulk(&value);
            c.ok(&[b"SET", b"k", &value]);
            let mut slow = server.asked_for("k", LEN);
            let mut slower = server.asked_for("k", LEN);
            change(&mut c, &mut value);
            let now = if value.is_empty() {
                b"$-1\r\n".to_vec()
            } else {
                bulk(&value)
            };
            c.gives(&[b"GET", b"k"], &now);
            slow.expect(&before, &format!("{model}: a reply under way at {what}"));
            slower.expect(&before, &format!("{model}: another at {what}"));
            slow.gives(&[b"GET", b"k"], &now);
        }
    }
}

/// At `maxmemory`, a value evicted while a reply holds it is still sent
/// whole.
#[test]
fn a_value_evicted_under_a_reply_is_sent_whole() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &["--maxmemory-policy", "allkeys-lru"]);
        let mut c = server.conn();
        let value = bytes(5, 16 * MB);
        c.ok(&[b"SET", b"k", &value]);
        let mut slow = server.asked_for("k", 16 * MB);
        let limit = server.info("used_memory") + 4 * MB as u64;
        c.ok(&[
            b"CONFIG",
            b"SET",
            b"maxmemory",
            limit.to_string().as_bytes(),
        ]);
        let other = bytes(6, 2 * MB);
        let mut n = 0;
        server.until("the value evicted", |_| {
            n += 1;
            c.send(&[b"SET", format!("o{n}").as_bytes(), &other]);
            let mut line = String::new();
            c.reader.read_line(&mut line).unwrap();
            assert!(
                line.starts_with("+OK") || line.starts_with("-OOM"),
                "{line}"
            );
            c.text(&["EXISTS", "k"]) == ":0"
        });
        slow.expect(&bulk(&value), "a value evicted under its reply");
    }
}

/// Where a client is held to an output limit, large replies count as any do:
/// all of those to what one read brought together, against the hard limit
/// before any is sent, against the soft limit for its seconds. With no limit
/// a pipeline of them holds one value at a time.
#[test]
fn a_large_reply_is_held_to_the_output_limits() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let value = bytes(5, 16 * MB);
        c.ok(&[b"SET", b"k", &value]);
        c.ok(&[b"SET", b"less", &value[..MB]]);
        let limit = |c: &mut Conn, value: &str| {
            c.ok(&[
                b"CONFIG",
                b"SET",
                b"client-output-buffer-limit",
                value.as_bytes(),
            ]);
        };
        let closed = || server.info("client_output_buffer_limit_disconnections");

        limit(&mut c, "normal 16777216 0 0");
        let mut over = server.conn();
        over.writer
            .write_all(&[encode(&[b"GET", b"less"]), encode(&[b"GET", b"k"])].concat())
            .unwrap();
        let got = over.read_until_closed(Duration::from_secs(10));
        assert_eq!(got, Some(0), "{model}: hard limit");
        assert_eq!(closed(), 1);

        // Just under it.
        limit(&mut c, "normal 16777300 0 0");
        c.gives(&[b"GET", b"k"], &bulk(&value));

        // Over the soft limit: sent to a client that reads, and one that does
        // not is closed after the seconds.
        limit(&mut c, "normal 0 1048576 1");
        c.gives(&[b"GET", b"k"], &bulk(&value));
        let mut slow = server.asked_for("k", 16 * MB);
        server.until("closed at the soft limit", |_| closed() == 2);
        let got = slow.read_until_closed(Duration::from_secs(10)).unwrap();
        assert!(got < 16 * MB, "{model}: {got} bytes came");

        // No limit: eight replies of 16 MB, none read, hold one value.
        limit(&mut c, "normal 0 0 0");
        let before = server.info("used_memory");
        let mut many = server.conn();
        many.writer
            .write_all(&encode(&[b"GET", b"k"]).repeat(8))
            .unwrap();
        server.until("a reply under way", |s| s.waiting() >= 16 * MB);
        let used = server.info("used_memory");
        assert!(used < before + 2 * MB as u64, "{model}: {used}, {before}");
        many.expect(&bulk(&value).repeat(8), "a pipeline of large replies");
        assert_eq!(closed(), 2);
    }
}

/// A client that is killed, or goes, with a large reply under way lets go of
/// the value: with its key deleted, the memory comes back.
#[test]
fn a_client_gone_lets_go_of_its_reply() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let value = bytes(5, 32 * MB);
        for how in ["killed", "closed", "reset"] {
            let start = server.info("used_memory");
            c.ok(&[b"SET", b"k", &value]);
            let mut slow = server.asked_for("k", 32 * MB);
            c.gives(&[b"DEL", b"k"], b":1\r\n");
            let held = server.info("used_memory");
            assert!(
                held > start + 30 * MB as u64,
                "{model}: {held} after {start}"
            );
            match how {
                "killed" => {
                    let list = c.text(&["CLIENT", "LIST"]);
                    let id = list
                        .lines()
                        .find(|l| l.contains(" cmd=get "))
                        .and_then(|l| l.strip_prefix("id=")?.split(' ').next())
                        .unwrap();
                    c.gives(&[b"CLIENT", b"KILL", b"ID", id.as_bytes()], b":1\r\n");
                    let got = slow.read_until_closed(Duration::from_secs(10)).unwrap();
                    assert!(got < 32 * MB, "{model}: {got} bytes came");
                }
                "closed" => {
                    // Having read some.
                    slow.expect(&bulk(&value)[..5 * MB], "the reply's beginning");
                }
                _ => {
                    let socket = socket2::SockRef::from(&slow.writer);
                    socket.set_linger(Some(Duration::ZERO)).unwrap();
                }
            }
            drop(slow);
            server.until("the value's memory back", |s| {
                s.info("used_memory") < start + 2 * MB as u64
            });
        }
        assert_eq!(c.text(&["PING"]), "+PONG");
    }
}

/// A connection that built a large reply before a large `GET` keeps no buffer
/// of that size once both are written.
#[test]
fn a_connection_keeps_no_large_buffer_after_a_large_reply() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let (a, b) = (bytes(1, 8 * MB), bytes(2, 100_000));
        c.ok(&[b"SET", b"a", &a]);
        c.ok(&[b"SET", b"b", &b]);
        let before = server.info("used_memory");
        let want = [&b"*2\r\n"[..], &bulk(&a), &bulk(&a), &bulk(&b)].concat();
        let idle: Vec<Conn> = (0..10)
            .map(|_| {
                let mut c = server.conn();
                let requests = [encode(&[b"MGET", b"a", b"a"]), encode(&[b"GET", b"b"])].concat();
                c.writer.write_all(&requests).unwrap();
                c.expect(&want, "MGET, then GET");
                c
            })
            .collect();
        server.until("their buffers given back", |s| {
            s.info("used_memory") < before + 8 * MB as u64
        });
        drop(idle);
    }
}

/// A large `GET` that a pause held and let go does not keep the pause, nor a
/// later one, from ending while its client reads the reply.
#[test]
fn a_reply_under_way_does_not_hold_a_pause() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let value = bytes(5, 32 * MB);
        c.ok(&[b"SET", b"k", &value]);
        let mut slow = server.conn();
        c.ok(&[b"CLIENT", b"PAUSE", b"100000", b"ALL"]);
        slow.send(&[b"GET", b"k"]);
        std::thread::sleep(Duration::from_millis(200));
        c.ok(&[b"CLIENT", b"UNPAUSE"]);
        server.until("its reply under way", |s| s.waiting() >= 32 * MB);
        std::thread::sleep(Duration::from_millis(300));
        let mut waits = Vec::new();
        for _ in 0..5 {
            c.ok(&[b"CLIENT", b"PAUSE", b"50000", b"ALL"]);
            c.ok(&[b"CLIENT", b"UNPAUSE"]);
            let asked = Instant::now();
            assert_eq!(c.text(&["ECHO", "x"]), "x");
            waits.push(asked.elapsed());
        }
        waits.sort();
        assert!(waits[2] < Duration::from_millis(60), "{model}: {waits:?}");
        slow.expect(&bulk(&value), "the reply");
    }
}

/// While a client takes its time over a large reply, and while others read
/// theirs as fast as they come, a client of the same thread is served.
#[test]
fn large_replies_do_not_hold_up_the_thread() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let value = bytes(5, 64 * MB);
        c.ok(&[b"SET", b"k", &value]);
        let _slow: Vec<Conn> = (0..3).map(|_| server.asked_for("k", 64 * MB)).collect();
        let started = Instant::now();
        for _ in 0..200 {
            assert_eq!(c.text(&["PING"]), "+PONG");
        }
        assert!(started.elapsed() < Duration::from_secs(5), "{model}");

        // In turn with a client that reads: some PINGs are answered while its
        // reply is on its way.
        let mut fast = server.conn();
        fast.writer
            .write_all(&encode(&[b"GET", b"k"]).repeat(8))
            .unwrap();
        let want = bulk(&value);
        let reading = std::thread::spawn(move || {
            for _ in 0..8 {
                fast.expect(&want, "read as fast as it comes");
            }
        });
        let mut pings = 0;
        while !reading.is_finished() {
            assert_eq!(c.text(&["PING"]), "+PONG");
            pings += 1;
        }
        reading.join().unwrap();
        assert!(pings > 16, "{model}: {pings} PINGs beside 8 replies");
    }
}

/// `CLIENT REPLY OFF` and `SKIP` drop a large reply as any other, and the
/// commands around it are counted, logged and shown as ever.
#[test]
fn a_large_reply_not_wanted_is_not_sent_and_counts_are_kept() {
    let _turn = serial();
    for model in io_models() {
        // With the slow log on, and off.
        for slower_than in ["0", "-1"] {
            let server = Server::start(model, &[]);
            let mut c = server.conn();
            c.ok(&[
                b"CONFIG",
                b"SET",
                b"slowlog-log-slower-than",
                slower_than.as_bytes(),
            ]);
            let value = bytes(5, 2 * MB);
            c.ok(&[b"SET", b"k", &value]);
            c.send(&[b"CLIENT", b"REPLY", b"SKIP"]);
            c.send(&[b"GET", b"k"]);
            c.gives(&[b"GET", b"k"], &bulk(&value));
            c.send(&[b"CLIENT", b"REPLY", b"OFF"]);
            c.send(&[b"GET", b"k"]);
            c.send(&[b"GET", b"k"]);
            c.ok(&[b"CLIENT", b"REPLY", b"ON"]);
            c.gives(&[b"GET", b"k"], &bulk(&value));
            let info = c.text(&["INFO", "commandstats"]);
            assert!(info.contains("cmdstat_get:calls=5,"), "{model}: {info}");
            assert!(server.info("total_net_output_bytes") > 4 * MB as u64);
            c.send(&[b"SLOWLOG", b"GET", b"100"]);
            c.send(&[b"PING"]);
            let mut log = Vec::new();
            while !log.ends_with(b"+PONG\r\n") {
                c.reader.read_until(b'\n', &mut log).unwrap();
            }
            let log = String::from_utf8_lossy(&log);
            let gets = log.matches("$3\r\nGET\r\n$1\r\nk\r\n").count();
            assert_eq!(gets, if slower_than == "0" { 5 } else { 0 }, "{model}");
        }
    }
}

/// The time a piece of a request is given to arrive on its own.
const APART: Duration = Duration::from_millis(30);

/// A SET's value is what was sent, wherever its bytes were cut into reads and
/// whatever options follow it.
#[test]
fn a_value_sent_in_pieces_is_kept_whole() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let len = 3 * MB + 1;
        let mut seed = 0;
        let mut value = || {
            seed += 1;
            bytes(seed, len)
        };
        // Where the first piece ends: inside each line of the head, at the
        // value's beginning, within it, at its end, inside the line end.
        let head = encode(&[b"SET", b"key", &vec![0; len]]).len() - len - 2;
        let cuts = [
            1,
            6,
            head - 12,
            head - 1,
            head,
            head + 1,
            head + 40_000,
            head + 200_000,
            head + len - 1,
            head + len,
            head + len + 1,
        ];
        for at in cuts {
            let v = value();
            let request = encode(&[b"SET", b"key", &v]);
            assert_eq!(request.len(), head + len + 2);
            c.writer.write_all(&request[..at]).unwrap();
            std::thread::sleep(APART);
            c.writer.write_all(&request[at..]).unwrap();
            c.expect(b"+OK\r\n", "SET in two pieces");
            c.gives(&[b"GET", b"key"], &bulk(&v));
        }
        // Its client quiet for longer than a buffer's room is kept
        // (`query-buffer-idle-resize-after`), half way.
        let v = value();
        let request = encode(&[b"SET", b"key", &v]);
        c.writer.write_all(&request[..head + len / 2]).unwrap();
        std::thread::sleep(Duration::from_millis(2300));
        c.writer.write_all(&request[head + len / 2..]).unwrap();
        c.expect(b"+OK\r\n", "SET after a rest");
        c.gives(&[b"GET", b"key"], &bulk(&v));
        // Many pieces, and the options after the value apart from it.
        let old = value();
        c.ok(&[b"SET", b"key", &old]);
        let v = value();
        let request = encode(&[b"set", b"key", &v, b"GET", b"EX", b"1000"]);
        for piece in request.chunks(700_001) {
            c.writer.write_all(piece).unwrap();
            std::thread::sleep(APART / 6);
        }
        c.expect(&bulk(&old), "SET GET");
        assert!(
            c.text(&["TTL", "key"])
                .trim_start_matches(':')
                .parse::<i64>()
                .unwrap()
                > 900
        );
        let tail = request.len() - 20;
        c.writer.write_all(&request[..tail]).unwrap();
        std::thread::sleep(APART);
        c.writer.write_all(&request[tail..]).unwrap();
        c.expect(&bulk(&v), "SET GET again");
        // Kept with KEEPTTL, taken away without.
        let v = value();
        c.ok(&[b"SET", b"key", &v, b"KEEPTTL"]);
        assert!(
            c.text(&["TTL", "key"])
                .trim_start_matches(':')
                .parse::<i64>()
                .unwrap()
                > 900
        );
        c.ok(&[b"SET", b"key", &v]);
        c.gives(&[b"TTL", b"key"], b":-1\r\n");
        // Not written: NX on a key there, a word that is no option.
        let other = value();
        c.gives(&[b"SET", b"key", &other, b"NX"], b"$-1\r\n");
        c.gives(&[b"SET", b"key", &other, b"SOON"], b"-ERR syntax error\r\n");
        c.gives(&[b"SET", b"none", &other, b"XX"], b"$-1\r\n");
        c.gives(&[b"GET", b"key"], &bulk(&v));
        // Over another type, and over a value of another length.
        c.gives(&[b"DEL", b"key"], b":1\r\n");
        c.gives(&[b"RPUSH", b"key", b"a"], b":1\r\n");
        c.ok(&[b"SET", b"key", &other]);
        c.ok(&[b"SET", b"key", &other[..100_000]]);
        c.gives(&[b"GET", b"key"], &bulk(&other[..100_000]));
        // An argument that is longer than the value.
        let was = bulk(&other[..100_000]);
        c.gives(
            &[b"SET", b"key", b"x", b"IFEQ", &other[..100_000], b"GET"],
            &was,
        );
        c.gives(&[b"GET", b"key"], b"$1\r\nx\r\n");
        c.ok(&[b"SET", b"key", &other, b"IFEQ", b"x"]);
        c.gives(&[b"SET", b"key", &v, b"IFEQ", &other], b"+OK\r\n");
        c.gives(&[b"GET", b"key"], &bulk(&v));
    }
}

/// Commands behind a large SET in the same pipeline run after it, on its
/// value, and what they do to it in place is theirs alone.
#[test]
fn commands_behind_a_large_set_see_its_value() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let a = bytes(1, 2 * MB);
        let b = bytes(2, 5 * MB + 3);
        let mut requests = Vec::new();
        let mut replies = Vec::new();
        let mut add = |args: &[&[u8]], reply: &[u8]| {
            requests.extend_from_slice(&encode(args));
            replies.extend_from_slice(reply);
        };
        for round in 0..3 {
            add(&[b"SET", b"a", &a], b"+OK\r\n");
            add(&[b"SET", b"b", &b], b"+OK\r\n");
            add(&[b"SETRANGE", b"a", b"5", b"HELLO"], b":2097152\r\n");
            add(&[b"APPEND", b"b", b"end"], b":5242886\r\n");
            let mut a = a.clone();
            a[5..10].copy_from_slice(b"HELLO");
            add(&[b"GET", b"a"], &bulk(&a));
            add(&[b"GET", b"b"], &bulk(&[&b[..], b"end"].concat()));
            add(&[b"SET", b"a", &b, b"GET"], &bulk(&a));
            add(&[b"INCR", b"n"], format!(":{}\r\n", round + 1).as_bytes());
            // Queued, and run by EXEC.
            add(&[b"MULTI"], b"+OK\r\n");
            add(&[b"SET", b"c", &b], b"+QUEUED\r\n");
            add(&[b"STRLEN", b"c"], b"+QUEUED\r\n");
            add(&[b"EXEC"], b"*2\r\n+OK\r\n:5242883\r\n");
            add(&[b"GET", b"c"], &bulk(&b));
            // Other commands with a large argument.
            add(&[b"SETEX", b"d", b"100", &a], b"+OK\r\n");
            add(&[b"MSET", b"e", &a, b"f", &b], b"+OK\r\n");
            add(
                &[b"HSET", b"h", b"f", &a],
                if round == 0 { b":1\r\n" } else { b":0\r\n" },
            );
            add(&[b"MGET", b"d", b"e", b"f"], &{
                [&b"*3\r\n"[..], &bulk(&a), &bulk(&a), &bulk(&b)].concat()
            });
            add(&[b"HGET", b"h", b"f"], &bulk(&a));
        }
        let mut writer = c.writer.try_clone().unwrap();
        let sender = std::thread::spawn(move || writer.write_all(&requests).unwrap());
        c.expect(&replies, "a pipeline of large SETs");
        sender.join().unwrap();
        assert_eq!(c.text(&["PING"]), "+PONG");
    }
}

/// A length that is only declared takes no memory to speak of; a client that
/// goes before its value has all come leaves nothing behind.
#[test]
fn memory_follows_what_has_arrived_of_a_value() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let start = server.info("used_memory");
        const EACH: usize = 100_000;
        let head = b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$536870912\r\n";
        let clients: Vec<Conn> = (0..20)
            .map(|i| {
                let mut c = server.conn();
                c.writer.write_all(head).unwrap();
                c.writer.write_all(&bytes(i, EACH)).unwrap();
                c
            })
            .collect();
        let held = |list: &str| -> usize {
            list.split_whitespace()
                .filter_map(|w| w.strip_prefix("qbuf=")?.parse::<usize>().ok())
                .sum()
        };
        server.until("what was sent read", |_| {
            held(&c.text(&["CLIENT", "LIST"])) >= 20 * EACH
        });
        let used = server.info("used_memory") - start;
        assert!(
            used < 20 * 34 * MB as u64,
            "{model}: {used} for 20 lengths of 512 MB declared"
        );
        if let Ok(status) = std::fs::read_to_string(format!("/proc/{}/status", server.child.id())) {
            let line = status.lines().find(|l| l.starts_with("VmRSS:")).unwrap();
            let kb: usize = line.split_whitespace().nth(1).unwrap().parse().unwrap();
            assert!(kb < 150 * 1024, "{model}: {kb} kB resident");
        }
        // Nor is the room for what has not come counted against `maxmemory`.
        let limit = (start + 60 * MB as u64).to_string();
        c.ok(&[b"CONFIG", b"SET", b"maxmemory", limit.as_bytes()]);
        c.ok(&[b"SET", b"small", b"v"]);
        c.ok(&[b"CONFIG", b"SET", b"maxmemory", b"0"]);
        c.gives(&[b"DEL", b"small"], b":1\r\n");
        for (i, client) in clients.into_iter().enumerate() {
            if i % 2 == 0 {
                let socket = socket2::SockRef::from(&client.writer);
                socket.set_linger(Some(Duration::ZERO)).unwrap();
            }
        }
        server.until("their memory back", |s| {
            s.info("used_memory") < start + 2 * MB as u64
        });
        c.gives(&[b"GET", b"k"], b"$-1\r\n");

        // Killed inside its value.
        let mut slow = server.conn();
        slow.writer.write_all(head).unwrap();
        slow.writer.write_all(&bytes(1, 30 * MB)).unwrap();
        server.until("some of it read", |_| {
            held(&c.text(&["CLIENT", "LIST"])) >= 30 * MB
        });
        assert_eq!(c.text(&["CLIENT", "KILL", "TYPE", "normal"]), ":1");
        assert!(slow.read_until_closed(Duration::from_secs(10)).is_some());
        server.until("its memory back", |s| {
            s.info("used_memory") < start + 2 * MB as u64
        });
    }
}

/// While one client's value arrives, a little at a time or as fast as it can,
/// others of the thread are served.
#[test]
fn a_value_arriving_does_not_hold_up_the_thread() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        let v = bytes(3, 64 * MB);
        let request = encode(&[b"SET", b"k", &v]);
        let mut slow = server.conn();
        slow.writer.write_all(&request[..MB]).unwrap();
        for _ in 0..200 {
            assert_eq!(c.text(&["PING"]), "+PONG");
        }
        let mut fast = server.conn();
        let sender = std::thread::spawn(move || {
            for _ in 0..6 {
                fast.writer.write_all(&request).unwrap();
                fast.expect(b"+OK\r\n", "SET");
            }
            slow.writer.write_all(&request[MB..]).unwrap();
            slow.expect(b"+OK\r\n", "SET");
        });
        let mut pings = 0;
        while !sender.is_finished() {
            assert_eq!(c.text(&["PING"]), "+PONG");
            pings += 1;
        }
        sender.join().unwrap();
        assert!(pings > 16, "{model}: {pings} PINGs beside 7 SETs");
        c.gives(&[b"GET", b"k"], &bulk(&v));
    }
}

/// A SET held by `CLIENT PAUSE` runs with its value once the pause ends; the
/// slow log shows it.
#[test]
fn a_large_set_held_by_a_pause_keeps_its_value() {
    let _turn = serial();
    for model in io_models() {
        let server = Server::start(model, &[]);
        let mut c = server.conn();
        c.ok(&[b"CONFIG", b"SET", b"slowlog-log-slower-than", b"0"]);
        let v: Vec<u8> = (0..2 * MB).map(|i| b'a' + (i % 23) as u8).collect();
        c.ok(&[b"CLIENT", b"PAUSE", b"10000", b"WRITE"]);
        let mut held = server.conn();
        held.send(&[b"SET", b"k", &v]);
        held.send(&[b"STRLEN", b"k"]);
        std::thread::sleep(Duration::from_millis(200));
        c.gives(&[b"EXISTS", b"k"], b":0\r\n");
        c.ok(&[b"CLIENT", b"UNPAUSE"]);
        held.expect(b"+OK\r\n:2097152\r\n", "SET held");
        c.gives(&[b"GET", b"k"], &bulk(&v));
        c.send(&[b"SLOWLOG", b"GET", b"100"]);
        c.send(&[b"PING"]);
        let mut log = Vec::new();
        while !log.ends_with(b"+PONG\r\n") {
            c.reader.read_until(b'\n', &mut log).unwrap();
        }
        let log = String::from_utf8_lossy(&log);
        let shown = String::from_utf8_lossy(&v[..100]).into_owned();
        assert!(log.contains(&shown), "{model}: {log}");
    }
}

/// Large values reach the AOF and a replica as they were sent, options and
/// all, and come back after a restart.
#[test]
fn large_values_are_logged_and_replicated_whole() {
    let _turn = serial();
    for model in io_models() {
        let mut master = Server::start(model, &["--appendonly", "yes"]);
        let port = master.port.to_string();
        let replica = Server::start(model, &["--replicaof", "127.0.0.1", &port]);
        let mut c = master.conn();
        replica.until("its master", |r| {
            r.conn()
                .text(&["INFO", "replication"])
                .contains("master_link_status:up")
        });
        let sizes = [64 * 1024, 300_001, MB, 9 * MB + 7, 33 * MB];
        let value = |i: usize, round: u64| bytes(i as u64 * 7 + round, sizes[i]);
        for round in 0..2 {
            for i in 0..sizes.len() {
                let key = format!("k{i}");
                if i % 2 == 0 {
                    c.ok(&[b"SET", key.as_bytes(), &value(i, round)]);
                } else {
                    c.ok(&[b"SET", key.as_bytes(), &value(i, round), b"EX", b"5000"]);
                }
            }
        }
        // Changed in place while the record of the SET may still be written.
        c.gives(&[b"SETRANGE", b"k4", b"0", b"first"], b":34603008\r\n");
        let check = |server: &Server, who: &str| {
            let mut c = server.conn();
            for i in 0..sizes.len() {
                let mut v = value(i, 1);
                if i == 4 {
                    v[..5].copy_from_slice(b"first");
                }
                c.send(&[b"GET", format!("k{i}").as_bytes()]);
                c.expect(&bulk(&v), &format!("{model}: k{i} on {who}"));
                let ttl = c.text(&["TTL", &format!("k{i}")]);
                assert_eq!(ttl == ":-1", i % 2 == 0, "{ttl}");
            }
        };
        check(&master, "the master");
        assert_eq!(c.text(&["WAIT", "1", "20000"]), ":1");
        check(&replica, "the replica");
        drop(replica);
        let _ = master.child.kill();
        let _ = master.child.wait();
        let dir = std::mem::take(&mut master.dir);
        std::mem::forget(master);
        let again = Server::start_in(dir, model, &["--appendonly", "yes"]);
        check(&again, "the master restarted");
    }
}
