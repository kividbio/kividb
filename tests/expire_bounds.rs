// tests/expire_bounds.rs
//
// A time to live or a Unix time past the latest deadline Redis allows is
// refused with Redis's `ERR invalid expire time in '<command>' command`, by
// every command that sets one, and the connection and the server go on.
// Some of them added it to the clock with `+`, which panics past what the
// clock holds: the connection died. Others took it, and the key read back a
// negative `PEXPIRETIME`.
//
// Real `kividb` processes, on both I/O models: a panic is the point of
// interest, and it is the I/O loop that meets it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{restart_verified, start_verified};

#[derive(Debug, Clone, PartialEq)]
enum V {
    Str(Vec<u8>),
    Err(String),
    Int(i64),
    Arr(Vec<V>),
    Nil,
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
        let raw: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.raw(&raw)
            .unwrap_or_else(|| panic!("the connection closed on {args:?}"))
    }

    /// `None` when the connection is closed.
    fn raw(&mut self, args: &[&[u8]]) -> Option<V> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a);
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
        self.read()
    }

    /// `None` when the connection is closed.
    fn read(&mut self) -> Option<V> {
        let mut line = String::new();
        if self.reader.read_line(&mut line).unwrap_or(0) == 0 {
            return None;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        let (kind, rest) = line.split_at(1);
        Some(match kind {
            "+" => V::Str(rest.as_bytes().to_vec()),
            "-" => V::Err(rest.to_string()),
            ":" => V::Int(rest.parse().unwrap()),
            "$" => {
                let len: i64 = rest.parse().unwrap();
                if len < 0 {
                    return Some(V::Nil);
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                V::Str(data)
            }
            "*" => {
                let n: i64 = rest.parse().unwrap();
                if n < 0 {
                    return Some(V::Nil);
                }
                V::Arr((0..n).map(|_| self.read().unwrap()).collect())
            }
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        })
    }
}

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
    model: Option<String>,
    extra: Vec<String>,
}

impl Server {
    /// `model` is the I/O model; `None` is the platform's default.
    fn start(model: Option<&str>) -> Self {
        Self::start_in(tempfile::tempdir().unwrap().keep(), model, &[])
    }

    /// Started in `dir`, which may already hold files for it to load.
    fn start_in(dir: PathBuf, model: Option<&str>, extra: &[&str]) -> Self {
        // Verified to be the process started: see tests/common/mod.rs.
        let (child, port) = start_verified(|port| kividb(&dir, port, model, extra));
        let server = Server {
            port,
            dir,
            child,
            model: model.map(str::to_string),
            extra: extra.iter().map(|s| s.to_string()).collect(),
        };
        server.wait_up();
        server
    }

    fn wait_up(&self) {
        let port = self.port;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let up = TcpStream::connect(("127.0.0.1", port)).and_then(|mut s| {
                s.set_read_timeout(Some(Duration::from_secs(10)))?;
                s.write_all(b"*1\r\n$4\r\nPING\r\n")?;
                let mut reply = [0u8; 7];
                s.read_exact(&mut reply)?;
                Ok(&reply == b"+PONG\r\n")
            });
            if up.unwrap_or(false) {
                return;
            }
            assert!(Instant::now() < deadline, "the server did not come up");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Killed, and started again on the same port and directory.
    fn restart(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let extra: Vec<&str> = self.extra.iter().map(String::as_str).collect();
        // On the same port if it is still free, and on another if a test of
        // another process has taken it in the gap (the data directory is what
        // matters): `self.port` is the one it is on.
        let (child, port, _) = restart_verified(
            |port| kividb(&self.dir, port, self.model.as_deref(), &extra),
            self.port,
        );
        self.child = child;
        self.port = port;
        self.wait_up();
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

fn kividb(dir: &Path, port: u16, model: Option<&str>, extra: &[&str]) -> Child {
    let log = std::fs::File::create(dir.join("server.log")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kividb"));
    command.current_dir(dir).args([
        "--port",
        &port.to_string(),
        "--bind",
        "127.0.0.1",
        "--threads",
        "2",
    ]);
    let model = model
        .map(str::to_string)
        .or_else(|| std::env::var("KIVIDB_TEST_IO_MODEL").ok());
    if let Some(model) = model {
        command.args(["--io-model", &model]);
    }
    command
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

fn invalid(command: &str) -> V {
    V::Err(format!("ERR invalid expire time in '{command}' command"))
}

fn syntax() -> V {
    V::Err("ERR syntax error".into())
}

/// Redis's reply to a number past a `long long`, which it reads times as.
fn not_int() -> V {
    V::Err("ERR value is not an integer or out of range".into())
}

/// Each command is refused as Redis refuses it; the connection answers the
/// next command, and nothing was set.
fn refuses_past_the_latest_deadline(model: Option<&str>) {
    let server = Server::start(model);
    let mut c = server.conn();
    let u64_max = u64::MAX.to_string();
    let i64_max = i64::MAX.to_string();
    // One second past the latest Unix time in seconds, one millisecond past
    // the latest in milliseconds.
    let secs_past = (i64::MAX / 1000 + 1).to_string();
    let ms_past = (i64::MAX as u64 + 1).to_string();
    let latest_secs = (i64::MAX / 1000).to_string();
    let past_u64 = "99999999999999999999";

    let cases: Vec<(Vec<&str>, V)> = vec![
        (vec!["SET", "k", "v", "EXAT", &u64_max], not_int()),
        (vec!["SET", "k", "v", "EXAT", &secs_past], invalid("set")),
        (vec!["SET", "k", "v", "PXAT", &u64_max], not_int()),
        (vec!["SET", "k", "v", "PXAT", &ms_past], not_int()),
        (vec!["SET", "k", "v", "EX", &i64_max], invalid("set")),
        (vec!["SET", "k", "v", "PX", &i64_max], invalid("set")),
        (vec!["GETEX", "g", "EXAT", &u64_max], not_int()),
        (vec!["GETEX", "g", "EXAT", &secs_past], invalid("getex")),
        (vec!["GETEX", "g", "PXAT", &ms_past], not_int()),
        (vec!["GETEX", "g", "EX", &i64_max], invalid("getex")),
        (vec!["SETEX", "k", &u64_max, "v"], not_int()),
        (vec!["SETEX", "k", &i64_max, "v"], invalid("setex")),
        (vec!["PSETEX", "k", &u64_max, "v"], not_int()),
        (vec!["PSETEX", "k", &i64_max, "v"], invalid("psetex")),
        (vec!["MSETEX", "1", "k", "v", "EX", &u64_max], not_int()),
        (
            vec!["MSETEX", "1", "k", "v", "EX", &i64_max],
            invalid("msetex"),
        ),
        (
            vec!["MSETEX", "1", "k", "v", "PX", &i64_max],
            invalid("msetex"),
        ),
        (vec!["MSETEX", "1", "k", "v", "EXAT", &u64_max], not_int()),
        (vec!["MSETEX", "1", "k", "v", "PXAT", &ms_past], not_int()),
        (vec!["EXPIRE", "g", &i64_max], invalid("expire")),
        (vec!["PEXPIRE", "g", &i64_max], invalid("pexpire")),
        (vec!["EXPIREAT", "g", &secs_past], invalid("expireat")),
        (vec!["PEXPIREAT", "g", &ms_past], not_int()),
        // Not an integer, or past one: that, before any bound (#561).
        (vec!["SET", "k", "v", "EX", "abc"], not_int()),
        (vec!["SET", "k", "v", "EXAT", "abc"], not_int()),
        (vec!["SET", "k", "v", "PXAT", past_u64], not_int()),
        (vec!["GETEX", "g", "EXAT", "abc"], not_int()),
        (vec!["SETEX", "k", "abc", "v"], not_int()),
        (vec!["SETEX", "k", past_u64, "v"], not_int()),
        (vec!["PSETEX", "k", "abc", "v"], not_int()),
        (vec!["MSETEX", "1", "k", "v", "EXAT", "abc"], not_int()),
        (vec!["MSETEX", "1", "k", "v", "PXAT", past_u64], not_int()),
        (vec!["EXPIRE", "g", "abc"], not_int()),
        (vec!["EXPIRE", "g", &ms_past], not_int()),
        (vec!["PEXPIRE", "g", &ms_past], not_int()),
        (vec!["EXPIREAT", "g", &ms_past], not_int()),
        (vec!["PEXPIREAT", "g", "abc"], not_int()),
        // A Unix time of 0, or a time to live of 0 or less.
        (vec!["SET", "k", "v", "EXAT", "0"], invalid("set")),
        (vec!["SET", "k", "v", "PXAT", "0"], invalid("set")),
        (vec!["SET", "k", "v", "EXAT", "-1"], invalid("set")),
        (vec!["GETEX", "g", "EXAT", "0"], invalid("getex")),
        (vec!["GETEX", "g", "PXAT", "0"], invalid("getex")),
        (
            vec!["MSETEX", "1", "k", "v", "EXAT", "0"],
            invalid("msetex"),
        ),
        (
            vec!["MSETEX", "1", "k", "v", "PXAT", "0"],
            invalid("msetex"),
        ),
        (vec!["SETEX", "k", "0", "v"], invalid("setex")),
        (vec!["PSETEX", "k", "-1", "v"], invalid("psetex")),
        // Two units, or a unit with KEEPTTL.
        (vec!["SET", "k", "v", "KEEPTTL", "EX", "10"], syntax()),
        (vec!["SET", "k", "v", "EX", "10", "KEEPTTL"], syntax()),
        (vec!["SET", "k", "v", "EX", "10", "PX", "10"], syntax()),
        (vec!["SET", "k", "v", "EX", "abc", "FOO"], syntax()),
        (vec!["GETEX", "g", "EX", "10", "PX", "10"], syntax()),
        (vec!["GETEX", "g", "PERSIST", "EX", "10"], syntax()),
        (
            vec!["MSETEX", "1", "k", "v", "EX", "10", "PX", "10"],
            syntax(),
        ),
        (
            vec!["MSETEX", "1", "k", "v", "KEEPTTL", "EX", "10"],
            syntax(),
        ),
        (vec!["MSETEX", "1", "k", "v", "NX", "XX"], syntax()),
        (vec!["INCREX", "n", "EX", &latest_secs], invalid("increx")),
        (vec!["INCREX", "n", "PX", &i64_max], invalid("increx")),
        (
            vec!["HEXPIRE", "h", &i64_max, "FIELDS", "1", "f"],
            invalid("hexpire"),
        ),
        (
            vec!["HPEXPIRE", "h", &i64_max, "FIELDS", "1", "f"],
            invalid("hpexpire"),
        ),
        (
            vec!["HEXPIREAT", "h", &i64_max, "FIELDS", "1", "f"],
            invalid("hexpireat"),
        ),
        (
            vec!["HPEXPIREAT", "h", &i64_max, "FIELDS", "1", "f"],
            invalid("hpexpireat"),
        ),
        (
            vec!["HGETEX", "h", "EX", &i64_max, "FIELDS", "1", "f"],
            invalid("hgetex"),
        ),
        (
            vec!["HGETEX", "h", "PX", &i64_max, "FIELDS", "1", "f"],
            invalid("hgetex"),
        ),
        (
            vec!["HSETEX", "h", &i64_max, "FIELDS", "1", "f", "v"],
            invalid("hsetex"),
        ),
        (
            vec!["HSETEX", "h", "EX", &i64_max, "FIELDS", "1", "f", "v"],
            invalid("hsetex"),
        ),
        (
            vec!["HSETEX", "h", "PX", &i64_max, "FIELDS", "1", "f", "v"],
            invalid("hsetex"),
        ),
    ];
    assert_eq!(c.cmd(&["HSET", "h", "f", "1"]), V::Int(1));
    for (args, want) in cases {
        // `g` is set again each time: a command that took its time to live
        // shows in its `PTTL` below.
        assert_eq!(c.cmd(&["SET", "g", "1"]), V::Str(b"OK".to_vec()));
        assert_eq!(c.cmd(&args), want, "{args:?}");
        assert_eq!(c.cmd(&["EXISTS", "k"]), V::Int(0), "{args:?} set k");
        assert_eq!(c.cmd(&["PING"]), V::Str(b"PONG".to_vec()), "after {args:?}");
        assert_eq!(c.cmd(&["PTTL", "g"]), V::Int(-1), "after {args:?}");
        assert_eq!(
            c.cmd(&["HPTTL", "h", "FIELDS", "1", "f"]),
            V::Arr(vec![V::Int(-1)]),
            "after {args:?}"
        );
    }
    // Another client is served too.
    assert_eq!(server.conn().cmd(&["PING"]), V::Str(b"PONG".to_vec()));
}

#[test]
fn a_deadline_past_the_latest_is_refused_on_the_default_io_model() {
    refuses_past_the_latest_deadline(None);
}

#[test]
fn a_deadline_past_the_latest_is_refused_on_tokio() {
    refuses_past_the_latest_deadline(Some("tokio"));
}

/// The latest deadline Redis allows is taken, and reads back as itself:
/// never negative, as one past `i64::MAX` milliseconds did. Not on Windows,
/// whose clock ends long before `i64::MAX` milliseconds: there it is refused.
#[cfg(not(windows))]
#[test]
fn the_latest_deadline_is_taken_and_reads_back_as_itself() {
    let server = Server::start(None);
    let mut c = server.conn();
    let i64_max = i64::MAX.to_string();
    let latest_secs = (i64::MAX / 1000).to_string();

    assert_eq!(
        c.cmd(&["SET", "k", "v", "PXAT", &i64_max]),
        V::Str(b"OK".to_vec())
    );
    assert_eq!(c.cmd(&["PEXPIRETIME", "k"]), V::Int(i64::MAX));
    // Rounded to the nearest second, as Redis 8.10 has it.
    assert_eq!(c.cmd(&["EXPIRETIME", "k"]), V::Int(9223372036854776));
    let V::Int(left) = c.cmd(&["PTTL", "k"]) else {
        panic!("no PTTL")
    };
    assert!(left > 0, "PTTL {left}");

    assert_eq!(c.cmd(&["SET", "k2", "v"]), V::Str(b"OK".to_vec()));
    assert_eq!(c.cmd(&["EXPIREAT", "k2", &latest_secs]), V::Int(1));
    assert_eq!(
        c.cmd(&["PEXPIRETIME", "k2"]),
        V::Int(i64::MAX / 1000 * 1000)
    );
    assert_eq!(c.cmd(&["PEXPIREAT", "k2", &i64_max]), V::Int(1));
    assert_eq!(c.cmd(&["PEXPIRETIME", "k2"]), V::Int(i64::MAX));

    // `RESTORE` with a time to live that ends past the latest: kept as the
    // latest, which reads back as itself, where it read back negative.
    let Some(V::Str(payload)) = c.raw(&[b"DUMP", b"k2"]) else {
        panic!("no DUMP of k2")
    };
    let restored = c.raw(&[b"RESTORE", b"r", i64_max.as_bytes(), &payload]);
    assert_eq!(restored, Some(V::Str(b"OK".to_vec())));
    assert_eq!(c.cmd(&["PEXPIRETIME", "r"]), V::Int(i64::MAX));

    // A hash field: 2^46 - 1 ms after the epoch, Redis's latest.
    let latest_field = ((1i64 << 46) - 1).to_string();
    assert_eq!(c.cmd(&["HSET", "h", "f", "1"]), V::Int(1));
    assert_eq!(
        c.cmd(&["HPEXPIREAT", "h", &latest_field, "FIELDS", "1", "f"]),
        V::Arr(vec![V::Int(1)])
    );
    assert_eq!(
        c.cmd(&["HPEXPIRETIME", "h", "FIELDS", "1", "f"]),
        V::Arr(vec![V::Int((1i64 << 46) - 1)])
    );
}

/// The options as Redis 8.10 reads them: the same unit given again replaces
/// the first, and only the last time is read; `GETEX` on a key that is not
/// there is nil whatever the time.
#[test]
fn the_options_are_read_as_redis_reads_them() {
    let server = Server::start(None);
    let mut c = server.conn();
    let ok = V::Str(b"OK".to_vec());
    let ttl = |c: &mut Conn, key: &str| match c.cmd(&["TTL", key]) {
        V::Int(n) => n,
        other => panic!("TTL {key}: {other:?}"),
    };

    assert_eq!(c.cmd(&["SET", "a", "v", "EX", "10", "EX", "20"]), ok);
    assert_eq!(ttl(&mut c, "a"), 20);
    assert_eq!(c.cmd(&["SET", "b", "v", "EX", "abc", "EX", "30"]), ok);
    assert_eq!(ttl(&mut c, "b"), 30);
    assert_eq!(c.cmd(&["SET", "c", "v", "KEEPTTL", "KEEPTTL"]), ok);
    assert_eq!(
        c.cmd(&["GETEX", "a", "EX", "40", "EX", "50"]),
        V::Str(b"v".to_vec())
    );
    assert_eq!(ttl(&mut c, "a"), 50);
    assert_eq!(c.cmd(&["GETEX", "a", "EX", "10", "EX", "abc"]), not_int());
    assert_eq!(
        c.cmd(&["GETEX", "c", "PERSIST", "PERSIST"]),
        V::Str(b"v".to_vec())
    );
    assert_eq!(
        c.cmd(&["MSETEX", "1", "d", "v", "EX", "abc", "EX", "60"]),
        V::Int(1)
    );
    assert_eq!(ttl(&mut c, "d"), 60);
    assert_eq!(
        c.cmd(&["MSETEX", "1", "d", "v", "XX", "XX", "KEEPTTL", "KEEPTTL"]),
        V::Int(1)
    );
    assert_eq!(ttl(&mut c, "d"), 60);

    // A key that is not there: nil, before the time is read.
    for args in [
        &["GETEX", "nosuch", "EX", "abc"][..],
        &["GETEX", "nosuch", "EX", "0"],
        &["GETEX", "nosuch", "EXAT", "0"],
        &["GETEX", "nosuch", "PXAT", "99999999999999999999"],
    ] {
        assert_eq!(c.cmd(args), V::Nil, "{args:?}");
    }
    assert_eq!(c.cmd(&["GETEX", "nosuch", "FOO"]), syntax());
    // One of another type: WRONGTYPE, before the time.
    assert_eq!(c.cmd(&["LPUSH", "l", "x"]), V::Int(1));
    assert!(matches!(c.cmd(&["GETEX", "l", "EX", "abc"]), V::Err(e) if e.starts_with("WRONGTYPE")));
}

/// What 1.2.0 wrote to its AOF, replayed: a deadline past the latest (it
/// wrote `SET … PXAT` up to `u64::MAX` for a large `SETEX`), a `PEXPIREAT`
/// past it, and a Unix time of 0. The keys are kept, with the latest
/// deadline, where refusing the commands lost them; a Unix time of 0 is
/// still a time that has passed, as it was.
#[test]
fn an_aof_written_by_1_2_0_with_far_deadlines_keeps_its_keys() {
    let dir = tempfile::tempdir().unwrap().keep();
    let u64_max = u64::MAX.to_string();
    let ms_past = (i64::MAX as u64 + 1).to_string();
    let secs_past = (i64::MAX / 1000 + 1).to_string();
    let soon = (unix_ms_now() + 3_600_000).to_string();
    let records: Vec<Vec<&str>> = vec![
        vec!["SELECT", "0"],
        vec!["SET", "a", "1", "PXAT", &u64_max],
        vec!["SET", "b", "2", "PXAT", &ms_past],
        vec!["SET", "c", "3"],
        vec!["PEXPIREAT", "c", &u64_max],
        vec!["SET", "d", "4"],
        vec!["EXPIREAT", "d", &secs_past],
        vec!["SET", "e", "5", "EXAT", "0"],
        vec!["SET", "e", "6"],
        vec!["SET", "f", "7", "EXAT", "0"],
        vec!["MSETEX", "1", "g", "8", "PXAT", &u64_max],
        // Two time options, as 1.2.0 logged `SET k v EX 10 EX 20` (the
        // first made `PXAT`): the last one is taken, as 1.2.0 took it.
        vec!["SET", "h", "9", "PXAT", &soon, "EX", "2000"],
        vec!["SET", "i", "10", "PXAT", &soon, "PX", "2000000"],
        vec!["SET", "j", "11", "EXAT", "4102444800", "PXAT", &soon],
    ];
    let mut aof = Vec::new();
    for record in &records {
        aof.extend_from_slice(format!("*{}\r\n", record.len()).as_bytes());
        for part in record {
            aof.extend_from_slice(format!("${}\r\n{part}\r\n", part.len()).as_bytes());
        }
    }
    std::fs::write(dir.join("appendonly.aof"), aof).unwrap();
    let server = Server::start_in(dir, None, &["--aof"]);
    let mut c = server.conn();
    for (key, value) in [("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("g", "8")] {
        assert_eq!(
            c.cmd(&["GET", key]),
            V::Str(value.as_bytes().to_vec()),
            "{key}"
        );
        assert_eq!(c.cmd(&["PEXPIRETIME", key]), V::Int(i64::MAX), "{key}");
    }
    for key in ["h", "i"] {
        let left = ttl(&mut c, key);
        assert!((1990..=2000).contains(&left), "TTL {key} {left}");
    }
    assert_eq!(c.cmd(&["GET", "j"]), V::Str(b"11".to_vec()));
    assert_eq!(c.cmd(&["PEXPIRETIME", "j"]), V::Int(soon.parse().unwrap()));
    assert_eq!(c.cmd(&["GET", "e"]), V::Str(b"6".to_vec()));
    assert_eq!(c.cmd(&["PTTL", "e"]), V::Int(-1));
    assert_eq!(c.cmd(&["GET", "f"]), V::Nil);
}

fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn ttl(c: &mut Conn, key: &str) -> i64 {
    match c.cmd(&["TTL", key]) {
        V::Int(n) => n,
        other => panic!("TTL {key}: {other:?}"),
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The time option that took effect is what reaches the AOF and a replica:
/// the last of two (`EX 10 EX 2000`), for `SET`, `MSETEX` and `GETEX`; and a
/// time that has come, given to `GETEX`, deletes the key everywhere. The
/// first was sent, or the command went out with both and was refused there:
/// the key was lost on the replica and after a restart.
#[test]
fn a_repeated_time_option_reaches_the_aof_and_a_replica_as_it_took_effect() {
    let mut master = Server::start_in(tempfile::tempdir().unwrap().keep(), None, &["--aof"]);
    let master_port = master.port.to_string();
    let replica = Server::start_in(
        tempfile::tempdir().unwrap().keep(),
        None,
        &["--replicaof", "127.0.0.1", &master_port],
    );
    let mut r = replica.conn();
    wait_until("the replica's link", || {
        matches!(r.cmd(&["INFO", "replication"]), V::Str(info)
            if String::from_utf8_lossy(&info).contains("master_link_status:up"))
    });

    let mut m = master.conn();
    let ok = V::Str(b"OK".to_vec());
    assert_eq!(m.cmd(&["SET", "a", "v", "EX", "10", "EX", "2000"]), ok);
    assert_eq!(
        m.cmd(&["MSETEX", "1", "b", "v", "EX", "10", "EX", "2000"]),
        V::Int(1)
    );
    assert_eq!(m.cmd(&["SET", "c", "v"]), ok);
    assert_eq!(
        m.cmd(&["GETEX", "c", "EX", "40", "EX", "3000"]),
        V::Str(b"v".to_vec())
    );
    assert_eq!(m.cmd(&["SET", "d", "v", "EX", "100"]), ok);
    assert_eq!(m.cmd(&["GETEX", "d", "PXAT", "1"]), V::Str(b"v".to_vec()));
    assert_eq!(m.cmd(&["EXISTS", "d"]), V::Int(0));
    assert_eq!(m.cmd(&["SET", "e", "v", "EX", "100"]), ok);
    assert_eq!(m.cmd(&["GETEX", "e", "PERSIST"]), V::Str(b"v".to_vec()));
    assert_eq!(m.cmd(&["SET", "marker", "1"]), ok);
    wait_until("the replica to catch up", || {
        r.cmd(&["GET", "marker"]) == V::Str(b"1".to_vec())
    });

    let check = |c: &mut Conn, who: &str| {
        for (key, want) in [("a", 2000), ("b", 2000), ("c", 3000)] {
            let left = ttl(c, key);
            assert!(
                (want - 10..=want).contains(&left),
                "{who}: TTL {key} {left}"
            );
        }
        assert_eq!(c.cmd(&["EXISTS", "d"]), V::Int(0), "{who}: d");
        assert_eq!(c.cmd(&["TTL", "e"]), V::Int(-1), "{who}: e");
    };
    check(&mut m, "master");
    check(&mut r, "replica");
    drop(r);
    drop(replica);
    master.restart();
    let mut m = master.conn();
    check(&mut m, "master after a restart");
}

/// `GETEX` says what it did, as Redis: `del` for a time that has come, and
/// nothing for `PERSIST` on a key with no time to live.
#[test]
fn getex_notifies_what_it_did() {
    let server = Server::start(None);
    let mut c = server.conn();
    let ok = V::Str(b"OK".to_vec());
    assert_eq!(
        c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "KEA"]),
        ok
    );
    assert_eq!(c.cmd(&["SET", "nottl", "1"]), ok);
    assert_eq!(c.cmd(&["SET", "past", "1"]), ok);
    let mut sub = server.conn();
    assert!(matches!(
        sub.cmd(&["PSUBSCRIBE", "__keyevent@0__:*"]),
        V::Arr(_)
    ));
    assert_eq!(c.cmd(&["GETEX", "nottl", "PERSIST"]), V::Str(b"1".to_vec()));
    assert_eq!(
        c.cmd(&["GETEX", "past", "PXAT", "1"]),
        V::Str(b"1".to_vec())
    );
    assert_eq!(c.cmd(&["EXISTS", "past"]), V::Int(0));
    assert_eq!(c.cmd(&["SET", "marker", "1"]), ok);
    let mut events = Vec::new();
    loop {
        let Some(V::Arr(message)) = sub.read() else {
            panic!("no message")
        };
        let text = |v: &V| match v {
            V::Str(s) => String::from_utf8_lossy(s).into_owned(),
            other => panic!("{other:?}"),
        };
        let event = text(&message[2])
            .trim_start_matches("__keyevent@0__:")
            .to_string();
        let key = text(&message[3]);
        let done = key == "marker";
        events.push((event, key));
        if done {
            break;
        }
    }
    assert_eq!(
        events,
        vec![
            ("del".to_string(), "past".to_string()),
            ("set".to_string(), "marker".to_string())
        ]
    );
}

/// An AOF holds the commands as clients typed them. A count, a time or a
/// number of keys written as `+5`, `007` or `-0` is read as a number when
/// the log is replayed, by every write command that takes one, and an `XADD`
/// threshold that is no number trims nothing.
#[test]
fn an_aof_with_plus_and_zero_forms_is_applied_in_full() {
    let dir = tempfile::tempdir().unwrap().keep();
    let records: Vec<Vec<&str>> = vec![
        vec!["SELECT", "0"],
        vec!["SET", "s1", "v", "EX", "+3600"],
        vec!["SETEX", "s2", "+3600", "v"],
        vec!["PSETEX", "s3", "+3600000", "v"],
        vec!["SET", "s4", "v", "EXAT", "+4102444800"],
        vec!["SET", "s5", "v", "PX", "03600000"],
        vec!["MSETEX", "+1", "s6", "v", "EX", "+3600"],
        vec!["SET", "e1", "v"],
        vec!["EXPIRE", "e1", "+3600"],
        vec!["SET", "e2", "v"],
        vec!["PEXPIRE", "e2", "+3600000"],
        vec!["SET", "e3", "v"],
        vec!["EXPIREAT", "e3", "+4102444800"],
        vec!["SET", "e4", "v"],
        vec!["PEXPIREAT", "e4", "+4102444800000"],
        vec!["RPUSH", "l", "a", "b", "c", "d", "e", "f"],
        vec!["LPOP", "l", "+1"],
        vec!["RPOP", "l", "01"],
        vec!["LREM", "l", "-0", "c"],
        vec!["LTRIM", "l", "+0", "+1"],
        vec!["LSET", "l", "01", "x"],
        vec!["LMOVEM", "l", "l2", "LEFT", "RIGHT", "COUNT", "+1", "OBO"],
        vec!["SET", "n", "1"],
        vec!["INCRBY", "n", "+5"],
        vec!["DECRBY", "n", "02"],
        vec!["HSET", "h", "f", "1", "g", "w"],
        vec!["HINCRBY", "h", "f", "+4"],
        vec!["HEXPIRE", "h", "+3600", "FIELDS", "+1", "f"],
        vec!["HPEXPIRE", "h", "03600000", "FIELDS", "01", "g"],
        vec!["HPERSIST", "h", "FIELDS", "01", "g"],
        vec!["HSETEX", "hs", "EX", "+3600", "FIELDS", "+1", "f", "v"],
        vec!["HSET", "hd", "f", "v", "g", "w"],
        vec!["HGETDEL", "hd", "FIELDS", "+1", "f"],
        vec!["SET", "sr", "abc"],
        vec!["SETRANGE", "sr", "+1", "x"],
        vec!["SET", "m", "v"],
        vec!["MOVE", "m", "01"],
        vec!["SET", "c1", "v"],
        vec!["COPY", "c1", "c2", "DB", "01"],
        vec!["RPUSH", "nums", "3", "1", "2"],
        vec!["SORT", "nums", "LIMIT", "+0", "01", "STORE", "sorted"],
        vec![
            "GEOADD",
            "g",
            "13.361389",
            "38.115556",
            "a",
            "15.087269",
            "37.502669",
            "b",
        ],
        vec![
            "GEOSEARCHSTORE",
            "dst",
            "g",
            "FROMLONLAT",
            "15",
            "37",
            "BYRADIUS",
            "200",
            "km",
            "COUNT",
            "+1",
        ],
        vec!["SETBIT", "bits", "+7", "01"],
        vec!["BITFIELD", "bf", "SET", "u+8", "+0", "+5"],
        vec!["BITFIELD", "bf", "INCRBY", "u08", "0", "007"],
        vec![
            "ZADD", "z", "1", "a", "2", "b", "3", "c", "4", "d", "5", "e", "6", "f",
        ],
        vec!["ZPOPMIN", "z", "+1"],
        vec!["ZPOPMAX", "z", "01"],
        vec!["ZREMRANGEBYRANK", "z", "+0", "+0"],
        // An index that is no number is 0.
        vec!["ZREMRANGEBYRANK", "z", "x", "0"],
        vec!["ZRANGESTORE", "zr", "z", "+0", "-0"],
        vec!["ZUNIONSTORE", "zu", "01", "z"],
        vec!["ZMPOP", "+1", "z", "MIN", "COUNT", "+1"],
        vec!["RPUSH", "lm", "a", "b", "c"],
        vec!["LMPOP", "+1", "lm", "LEFT", "COUNT", "+1"],
        // Thresholds: a number, and what is no number, which trims nothing.
        vec!["XADD", "x", "1-1", "f", "v"],
        vec!["XADD", "x", "MAXLEN", "+2", "2-1", "f", "v"],
        vec!["XADD", "x", "MAXLEN", "003", "3-1", "f", "v"],
        vec!["XADD", "x", "MAXLEN", "abc", "4-1", "f", "v"],
        vec!["XADD", "x", "MAXLEN", "-1", "5-1", "f", "v"],
        vec![
            "XADD",
            "x",
            "MAXLEN",
            "18446744073709551615",
            "6-1",
            "f",
            "v",
        ],
        vec!["XADD", "x", "MAXLEN", "~", "abc", "7-1", "f", "v"],
        vec!["XTRIM", "x", "MAXLEN", "+6"],
        vec!["XGROUP", "CREATE", "x", "g", "0", "ENTRIESREAD", "01"],
        vec!["XSETID", "x", "7-1", "ENTRIESADDED", "+10"],
        vec!["XACKDEL", "x", "g", "IDS", "+1", "3-1"],
        vec!["XDELEX", "x", "IDS", "01", "4-1"],
        vec![
            "XNACK",
            "x",
            "g",
            "SILENT",
            "IDS",
            "01",
            "5-1",
            "RETRYCOUNT",
            "+2",
        ],
        // A delivery count past `i64::MAX`, as the pending list's own
        // records give one.
        vec![
            "XCLAIM",
            "x",
            "g",
            "c2",
            "0",
            "6-1",
            "TIME",
            "0",
            "RETRYCOUNT",
            "9223372036854775808",
            "FORCE",
            "JUSTID",
        ],
    ];
    let mut aof = Vec::new();
    for record in &records {
        aof.extend_from_slice(format!("*{}\r\n", record.len()).as_bytes());
        for part in record {
            aof.extend_from_slice(format!("${}\r\n{part}\r\n", part.len()).as_bytes());
        }
    }
    std::fs::write(dir.join("appendonly.aof"), aof).unwrap();
    let server = Server::start_in(dir, None, &["--aof"]);
    let mut c = server.conn();

    for key in ["s1", "s2", "s6", "e1"] {
        let left = ttl(&mut c, key);
        assert!((3590..=3600).contains(&left), "TTL {key} {left}");
    }
    for key in ["s3", "s5", "e2"] {
        let left = ttl(&mut c, key);
        assert!((3590..=3600).contains(&left), "TTL {key} {left}");
    }
    for key in ["s4", "e3"] {
        assert_eq!(
            c.cmd(&["PEXPIRETIME", key]),
            V::Int(4_102_444_800_000),
            "{key}"
        );
    }
    assert_eq!(c.cmd(&["PEXPIRETIME", "e4"]), V::Int(4_102_444_800_000));
    let list = |c: &mut Conn, key: &str| c.cmd(&["LRANGE", key, "0", "-1"]);
    assert_eq!(list(&mut c, "l"), V::Arr(vec![V::Str(b"x".to_vec())]));
    assert_eq!(list(&mut c, "l2"), V::Arr(vec![V::Str(b"b".to_vec())]));
    assert_eq!(c.cmd(&["GET", "n"]), V::Str(b"4".to_vec()));
    assert_eq!(c.cmd(&["HGET", "h", "f"]), V::Str(b"5".to_vec()));
    assert!(
        matches!(c.cmd(&["HTTL", "h", "FIELDS", "1", "f"]), V::Arr(v) if matches!(v[0], V::Int(t) if (3590..=3600).contains(&t)))
    );
    assert_eq!(
        c.cmd(&["HTTL", "h", "FIELDS", "1", "g"]),
        V::Arr(vec![V::Int(-1)])
    );
    assert!(
        matches!(c.cmd(&["HTTL", "hs", "FIELDS", "1", "f"]), V::Arr(v) if matches!(v[0], V::Int(t) if (3590..=3600).contains(&t)))
    );
    assert_eq!(c.cmd(&["HEXISTS", "hd", "f"]), V::Int(0));
    assert_eq!(c.cmd(&["HEXISTS", "hd", "g"]), V::Int(1));
    assert_eq!(c.cmd(&["GET", "sr"]), V::Str(b"axc".to_vec()));
    assert_eq!(c.cmd(&["EXISTS", "m"]), V::Int(0));
    assert_eq!(list(&mut c, "sorted"), V::Arr(vec![V::Str(b"1".to_vec())]));
    assert_eq!(c.cmd(&["ZCARD", "dst"]), V::Int(1));
    assert_eq!(c.cmd(&["GETBIT", "bits", "7"]), V::Int(1));
    assert_eq!(
        c.cmd(&["BITFIELD", "bf", "GET", "u8", "0"]),
        V::Arr(vec![V::Int(12)])
    );
    let names = |c: &mut Conn, key: &str| c.cmd(&["ZRANGE", key, "0", "-1"]);
    assert_eq!(names(&mut c, "z"), V::Arr(vec![V::Str(b"e".to_vec())]));
    assert_eq!(names(&mut c, "zr"), V::Arr(vec![V::Str(b"d".to_vec())]));
    assert_eq!(
        names(&mut c, "zu"),
        V::Arr(vec![V::Str(b"d".to_vec()), V::Str(b"e".to_vec())])
    );
    assert_eq!(
        list(&mut c, "lm"),
        V::Arr(vec![V::Str(b"b".to_vec()), V::Str(b"c".to_vec())])
    );
    // Streams: seven entries came in, no threshold trimmed any; `XTRIM`
    // left six, and `XDELEX` took one more.
    assert_eq!(c.cmd(&["XLEN", "x"]), V::Int(5));
    assert!(matches!(c.cmd(&["XPENDING", "x", "g"]), V::Arr(v) if v[0] == V::Int(1)));
    assert_eq!(
        c.cmd(&["XGROUP", "CREATE", "x", "g", "0"]),
        V::Err("BUSYGROUP Consumer Group name already exists".into())
    );
    // The other database.
    assert_eq!(c.cmd(&["SELECT", "1"]), V::Str(b"OK".to_vec()));
    assert_eq!(c.cmd(&["GET", "m"]), V::Str(b"v".to_vec()));
    assert_eq!(c.cmd(&["GET", "c2"]), V::Str(b"v".to_vec()));
}
