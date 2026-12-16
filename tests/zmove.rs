#![allow(clippy::disallowed_methods)]
// tests/zmove.rs
//
// ZMOVE, BZMOVE and ZMOVEMEMBER, over the wire. The replies, errors and
// propagation are the ones Redis 8.12 gives (recorded against a running 8.12
// before the commands were written).
//
// One server is shared by every test in this file (each uses its own key
// names), plus a master/replica pair for the tests about propagation.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

// ── RESP client ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum V {
    Simple(String),
    Bulk(String),
    Err(String),
    Int(i64),
    Arr(Vec<V>),
    Nil,
}

impl V {
    fn s(&self) -> &str {
        match self {
            V::Simple(s) | V::Bulk(s) | V::Err(s) => s,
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
        matches!(self, V::Simple(s) if s == "OK")
    }
    fn err(&self) -> &str {
        match self {
            V::Err(e) => e,
            other => panic!("not an error: {other:?}"),
        }
    }
    fn strings(&self) -> Vec<String> {
        self.arr().iter().map(|v| v.s().to_string()).collect()
    }
    /// A reply of `[member, score]` pairs, as `member:score` strings.
    fn pairs(&self) -> Vec<String> {
        self.arr()
            .iter()
            .map(|p| format!("{}:{}", p.arr()[0].s(), p.arr()[1].s()))
            .collect()
    }
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => {
                    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
                    let writer = s.try_clone().unwrap();
                    return Self {
                        reader: BufReader::new(s),
                        writer,
                    };
                }
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
                Err(e) => panic!("could not connect to port {port}: {e}"),
            }
        }
    }

    fn send(&mut self, args: &[&str]) {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        self.send(args);
        self.read()
    }

    fn read(&mut self) -> V {
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("reply");
        let line = line.trim_end_matches(['\r', '\n']);
        let (kind, rest) = line.split_at(1);
        match kind {
            "+" => V::Simple(rest.to_string()),
            "-" => V::Err(rest.to_string()),
            ":" => V::Int(rest.parse().unwrap()),
            "," => V::Bulk(rest.to_string()),
            "_" => V::Nil,
            "$" => {
                let len: i64 = rest.parse().unwrap();
                if len < 0 {
                    return V::Nil;
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                V::Bulk(String::from_utf8_lossy(&data).into_owned())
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
                V::Arr((0..n * 2).map(|_| self.read()).collect())
            }
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        }
    }

    /// The reply, or `None` when none arrives within `wait`.
    fn read_within(&mut self, wait: Duration) -> Option<V> {
        self.writer.set_read_timeout(Some(wait)).unwrap();
        let mut probe = [0u8; 1];
        let got = self.reader.get_ref().peek(&mut probe);
        self.writer
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        match got {
            Ok(n) if n > 0 => Some(self.read()),
            _ => None,
        }
    }
}

// ── Servers ───────────────────────────────────────────────────────────────────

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

fn start(port: u16, replicaof: Option<u16>) {
    thread::spawn(move || {
        kividb::run_for_test(kividb::config::Config {
            port,
            bind: "127.0.0.1".to_string(),
            threads: 2,
            loglevel: "error".to_string(),
            io_model: kividb::config::IoModel::Tokio,
            replicaof: replicaof.map(|p| vec!["127.0.0.1".to_string(), p.to_string()]),
            configfile: "./kividb.conf".to_string(),
            enable_debug_command: kividb::config::DebugCommand::Yes,
            ..Default::default()
        });
    });
    for _ in 0..200 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("server on port {port} did not start");
}

fn conn() -> Conn {
    static PORT: OnceLock<u16> = OnceLock::new();
    let port = *PORT.get_or_init(|| {
        let port = free_port();
        start(port, None);
        port
    });
    Conn::connect(port)
}

fn wait_until(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if pred() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for: {what}");
}

/// A connection named `name` that has sent `args` and is blocked on them: it is
/// waited for in `CLIENT LIST` (by its name, so that other tests' clients on
/// the shared server do not count) before the caller goes on.
fn blocked_client(port_of: &mut Conn, name: &str, args: &[&str]) -> Conn {
    let mut client = conn();
    assert!(client.cmd(&["CLIENT", "SETNAME", name]).ok());
    client.send(args);
    let tag = format!("name={name} ");
    wait_until(&format!("{name} to block"), || {
        port_of
            .cmd(&["CLIENT", "LIST"])
            .s()
            .lines()
            .any(|line| line.contains(&tag) && line.contains("flags=b"))
    });
    client
}

fn zrange(c: &mut Conn, key: &str) -> Vec<String> {
    c.cmd(&["ZRANGE", key, "0", "-1", "WITHSCORES"]).strings()
}

// ── ZMOVE ─────────────────────────────────────────────────────────────────────

#[test]
fn zmove_min_and_max_reply_with_pairs_in_the_order_they_were_taken() {
    let mut c = conn();
    c.cmd(&["ZADD", "zm1:s", "1", "a", "2", "b", "3", "c", "4", "d"]);
    // MIN takes the lowest first, MAX the highest first; the default count is 1.
    assert_eq!(c.cmd(&["ZMOVE", "zm1:s", "zm1:d", "MIN"]).pairs(), ["a:1"]);
    assert_eq!(c.cmd(&["ZMOVE", "zm1:s", "zm1:d", "MAX"]).pairs(), ["d:4"]);
    assert_eq!(
        c.cmd(&["ZMOVE", "zm1:s", "zm1:d", "MAX", "COUNT", "5"])
            .pairs(),
        ["c:3", "b:2"]
    );
    // The source is gone once it is empty; the destination holds all four.
    assert_eq!(c.cmd(&["EXISTS", "zm1:s"]).i(), 0);
    assert_eq!(
        zrange(&mut c, "zm1:d"),
        ["a", "1", "b", "2", "c", "3", "d", "4"]
    );
    // Nothing to move: a null array.
    assert_eq!(c.cmd(&["ZMOVE", "zm1:s", "zm1:d", "MIN"]), V::Nil);
}

#[test]
fn zmove_byscore_takes_a_range_in_ascending_order() {
    let mut c = conn();
    c.cmd(&[
        "ZADD", "zm2:s", "1", "a", "2", "b", "3", "c", "4", "d", "5", "e",
    ]);
    assert_eq!(
        c.cmd(&["ZMOVE", "zm2:s", "zm2:d", "BYSCORE", "(1", "4"])
            .pairs(),
        ["b:2", "c:3", "d:4"]
    );
    // COUNT limits a range.
    assert_eq!(
        c.cmd(&[
            "ZMOVE", "zm2:s", "zm2:d", "BYSCORE", "-inf", "+inf", "COUNT", "1"
        ])
        .pairs(),
        ["a:1"]
    );
    assert_eq!(zrange(&mut c, "zm2:s"), ["e", "5"]);
    // A range without members is a null array.
    assert_eq!(
        c.cmd(&["ZMOVE", "zm2:s", "zm2:d", "BYSCORE", "100", "200"]),
        V::Nil
    );
}

#[test]
fn zmove_gives_the_destination_the_source_score_and_keeps_its_ttl() {
    let mut c = conn();
    c.cmd(&["ZADD", "zm3:d", "9", "a", "7", "z"]);
    c.cmd(&["EXPIRE", "zm3:d", "1000"]);
    c.cmd(&["ZADD", "zm3:s", "1", "a", "2", "b"]);
    c.cmd(&["EXPIRE", "zm3:s", "2000"]);
    assert_eq!(
        c.cmd(&["ZMOVE", "zm3:s", "zm3:d", "MIN", "COUNT", "1"])
            .pairs(),
        ["a:1"]
    );
    assert_eq!(c.cmd(&["ZSCORE", "zm3:d", "a"]).s(), "1");
    let ttl = c.cmd(&["TTL", "zm3:d"]).i();
    assert!((900..=1000).contains(&ttl), "destination ttl {ttl}");
    // A source that keeps members keeps its TTL; a new destination has none.
    let ttl = c.cmd(&["TTL", "zm3:s"]).i();
    assert!((1900..=2000).contains(&ttl), "source ttl {ttl}");
    c.cmd(&["ZMOVE", "zm3:s", "zm3:fresh", "MIN"]);
    assert_eq!(c.cmd(&["TTL", "zm3:fresh"]).i(), -1);
}

#[test]
fn zmove_errors_match_redis() {
    let mut c = conn();
    c.cmd(&["ZADD", "zm4:s", "1", "a"]);
    c.cmd(&["SET", "zm4:str", "x"]);
    assert_eq!(
        c.cmd(&["ZMOVE", "zm4:s", "zm4:d", "SIDEWAYS"]).err(),
        "ERR syntax error"
    );
    for bad in ["0", "-1", "x", "+1", "1.5", "99999999999999999999"] {
        assert_eq!(
            c.cmd(&["ZMOVE", "zm4:s", "zm4:d", "MIN", "COUNT", bad])
                .err(),
            "ERR count should be greater than 0",
            "COUNT {bad}"
        );
    }
    assert_eq!(
        c.cmd(&["ZMOVE", "zm4:s", "zm4:d", "BYSCORE", "x", "2"])
            .err(),
        "ERR min or max is not a float"
    );
    assert_eq!(
        c.cmd(&["ZMOVE", "zm4:s", "zm4:d", "BYSCORE", "1"]).err(),
        "ERR wrong number of arguments for 'zmove' command"
    );
    // A key of another type on either side is refused, even when nothing would move.
    assert!(
        c.cmd(&["ZMOVE", "zm4:str", "zm4:d", "MIN"])
            .err()
            .starts_with("WRONGTYPE")
    );
    assert!(
        c.cmd(&["ZMOVE", "zm4:str", "zm4:str", "MIN"])
            .err()
            .starts_with("WRONGTYPE")
    );
    assert!(
        c.cmd(&["ZMOVE", "zm4:s", "zm4:str", "MIN"])
            .err()
            .starts_with("WRONGTYPE")
    );
    assert!(
        c.cmd(&["ZMOVE", "zm4:s", "zm4:str", "BYSCORE", "5", "6"])
            .err()
            .starts_with("WRONGTYPE")
    );
    // Nothing was taken from the source.
    assert_eq!(zrange(&mut c, "zm4:s"), ["a", "1"]);
    // A source that is not there is a null array, whatever the destination holds.
    assert_eq!(c.cmd(&["ZMOVE", "zm4:none", "zm4:d", "MIN"]), V::Nil);
    assert_eq!(c.cmd(&["ZMOVE", "zm4:none", "zm4:str", "MIN"]), V::Nil);
}

#[test]
fn zmove_on_one_key_moves_nothing() {
    let mut c = conn();
    c.cmd(&["ZADD", "zm5:s", "1", "a", "2", "b"]);
    assert_eq!(c.cmd(&["ZMOVE", "zm5:s", "zm5:s", "MIN"]), V::Nil);
    assert_eq!(zrange(&mut c, "zm5:s"), ["a", "1", "b", "2"]);
}

#[test]
fn zmove_replies_nested_pairs_in_resp3() {
    let mut c = conn();
    c.cmd(&["HELLO", "3"]);
    c.cmd(&["ZADD", "zm6:s", "1.5", "a"]);
    let r = c.cmd(&["ZMOVE", "zm6:s", "zm6:d", "MIN"]);
    assert_eq!(r.arr().len(), 1);
    assert_eq!(r.arr()[0].arr()[0].s(), "a");
    assert_eq!(r.arr()[0].arr()[1].s(), "1.5");
    assert_eq!(c.cmd(&["ZMOVE", "zm6:s", "zm6:d", "MIN"]), V::Nil);
}

#[test]
fn zmove_inside_multi_runs_as_it_does_outside() {
    let mut c = conn();
    c.cmd(&["ZADD", "zm7:s", "1", "a", "2", "b"]);
    c.cmd(&["MULTI"]);
    c.cmd(&["ZMOVE", "zm7:s", "zm7:d", "MIN"]);
    c.cmd(&["ZMOVEMEMBER", "zm7:s", "zm7:d", "MEMBERS", "1", "b"]);
    c.cmd(&["BZMOVE", "zm7:s", "zm7:d", "MIN", "0"]);
    let done = c.cmd(&["EXEC"]);
    let done = done.arr();
    assert_eq!(done[0].pairs(), ["a:1"]);
    assert_eq!(done[1].pairs(), ["b:2"]);
    // A transaction never blocks: the empty source answers at once.
    assert_eq!(done[2], V::Nil);
}

// ── ZMOVEMEMBER ───────────────────────────────────────────────────────────────

#[test]
fn zmovemember_moves_named_members_in_argument_order() {
    let mut c = conn();
    c.cmd(&["ZADD", "zmm1:s", "1", "a", "2", "b", "3", "c"]);
    // Argument order, each member once, absent members left out.
    assert_eq!(
        c.cmd(&[
            "ZMOVEMEMBER",
            "zmm1:s",
            "zmm1:d",
            "MEMBERS",
            "4",
            "c",
            "nope",
            "a",
            "c"
        ])
        .pairs(),
        ["c:3", "a:1"]
    );
    assert_eq!(zrange(&mut c, "zmm1:s"), ["b", "2"]);
    assert_eq!(zrange(&mut c, "zmm1:d"), ["a", "1", "c", "3"]);
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm1:s", "zmm1:d", "MEMBERS", "1", "nope"]),
        V::Nil
    );
    // The last member empties the source.
    c.cmd(&["ZMOVEMEMBER", "zmm1:s", "zmm1:d", "MEMBERS", "1", "b"]);
    assert_eq!(c.cmd(&["EXISTS", "zmm1:s"]).i(), 0);
}

#[test]
fn zmovemember_nx_and_xx_look_at_the_destination() {
    let mut c = conn();
    c.cmd(&["ZADD", "zmm2:d", "9", "a"]);
    c.cmd(&["ZADD", "zmm2:s", "1", "a", "2", "b"]);
    // NX leaves members the destination has where they are.
    assert_eq!(
        c.cmd(&[
            "ZMOVEMEMBER",
            "zmm2:s",
            "zmm2:d",
            "NX",
            "MEMBERS",
            "2",
            "a",
            "b"
        ])
        .pairs(),
        ["b:2"]
    );
    assert_eq!(zrange(&mut c, "zmm2:s"), ["a", "1"]);
    assert_eq!(c.cmd(&["ZSCORE", "zmm2:d", "a"]).s(), "9");
    // XX moves only members the destination has.
    c.cmd(&["ZADD", "zmm2:s", "5", "q"]);
    assert_eq!(
        c.cmd(&[
            "ZMOVEMEMBER",
            "zmm2:s",
            "zmm2:d",
            "XX",
            "MEMBERS",
            "2",
            "a",
            "q"
        ])
        .pairs(),
        ["a:1"]
    );
    assert_eq!(zrange(&mut c, "zmm2:s"), ["q", "5"]);
    assert_eq!(c.cmd(&["ZSCORE", "zmm2:d", "a"]).s(), "1");
    // NX may follow the member list.
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm2:s", "zmm2:d", "MEMBERS", "1", "q", "NX"])
            .pairs(),
        ["q:5"]
    );
}

#[test]
fn zmovemember_errors_match_redis() {
    let mut c = conn();
    c.cmd(&["ZADD", "zmm3:s", "1", "a"]);
    c.cmd(&["SET", "zmm3:str", "x"]);
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:s", "zmm3:d", "MEMBERS", "0", "a"])
            .err(),
        "ERR Number of members must be a positive integer"
    );
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:s", "zmm3:d", "MEMBERS", "2", "a"])
            .err(),
        "ERR The `num-members` parameter must match the number of arguments"
    );
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:s", "zmm3:d", "MEMBERS", "1", "a", "b"])
            .err(),
        "ERR syntax error"
    );
    assert_eq!(
        c.cmd(&[
            "ZMOVEMEMBER",
            "zmm3:s",
            "zmm3:d",
            "NX",
            "XX",
            "MEMBERS",
            "1",
            "a"
        ])
        .err(),
        "ERR XX and NX options at the same time are not compatible"
    );
    assert_eq!(
        c.cmd(&[
            "ZMOVEMEMBER",
            "zmm3:s",
            "zmm3:d",
            "NX",
            "NX",
            "MEMBERS",
            "1",
            "a"
        ])
        .err(),
        "ERR syntax error"
    );
    assert!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:str", "zmm3:d", "MEMBERS", "1", "a"])
            .err()
            .starts_with("WRONGTYPE")
    );
    assert!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:s", "zmm3:str", "MEMBERS", "1", "a"])
            .err()
            .starts_with("WRONGTYPE")
    );
    assert_eq!(zrange(&mut c, "zmm3:s"), ["a", "1"]);
    // The same key: a source of another type is still refused.
    assert!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:str", "zmm3:str", "MEMBERS", "1", "a"])
            .err()
            .starts_with("WRONGTYPE")
    );
    for flag in [None, Some("NX"), Some("XX")] {
        let mut args = vec!["ZMOVEMEMBER", "zmm3:str", "zmm3:str"];
        args.extend(flag);
        args.extend(["MEMBERS", "1", "a"]);
        assert!(c.cmd(&args).err().starts_with("WRONGTYPE"), "{flag:?}");
    }
    // A key that is not there, or a sorted set, moved onto itself: nothing moves.
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:s", "zmm3:s", "MEMBERS", "1", "a"]),
        V::Nil
    );
    assert_eq!(
        c.cmd(&["ZMOVEMEMBER", "zmm3:none", "zmm3:none", "MEMBERS", "1", "a"]),
        V::Nil
    );
}

// ── BZMOVE ────────────────────────────────────────────────────────────────────

#[test]
fn bzmove_moves_at_once_when_the_source_has_members() {
    let mut c = conn();
    c.cmd(&["ZADD", "bz1:s", "1", "a", "2", "b"]);
    assert_eq!(
        c.cmd(&["BZMOVE", "bz1:s", "bz1:d", "MAX", "1"]).pairs(),
        ["b:2"]
    );
    assert_eq!(
        c.cmd(&["BZMOVE", "bz1:s", "bz1:d", "MIN", "1", "COUNT", "3"])
            .pairs(),
        ["a:1"]
    );
    // Timeout: a null array.
    assert_eq!(c.cmd(&["BZMOVE", "bz1:s", "bz1:d", "MIN", "0.05"]), V::Nil);
}

#[test]
fn bzmove_parse_errors_match_redis() {
    let mut c = conn();
    assert_eq!(
        c.cmd(&["BZMOVE", "bz2:s", "bz2:d", "BYSCORE", "1"]).err(),
        "ERR syntax error"
    );
    assert_eq!(
        c.cmd(&["BZMOVE", "bz2:s", "bz2:d", "MIN", "-1"]).err(),
        "ERR timeout is negative"
    );
    assert_eq!(
        c.cmd(&["BZMOVE", "bz2:s", "bz2:d", "MIN", "x"]).err(),
        "ERR timeout is not a float or out of range"
    );
    assert_eq!(
        c.cmd(&["BZMOVE", "bz2:s", "bz2:d", "MIN", "1", "COUNT", "0"])
            .err(),
        "ERR count should be greater than 0"
    );
    // The same key never blocks.
    assert_eq!(c.cmd(&["BZMOVE", "bz2:s", "bz2:s", "MIN", "0"]), V::Nil);
}

#[test]
fn bzmove_waits_for_a_member_and_serves_blocked_clients_in_order() {
    let mut c = conn();
    let mut first = blocked_client(
        &mut c,
        "bz3-first",
        &["BZMOVE", "bz3:s", "bz3:d1", "MIN", "0"],
    );
    let mut second = blocked_client(&mut c, "bz3-second", &["BZPOPMIN", "bz3:s", "0"]);
    c.cmd(&["ZADD", "bz3:s", "1", "a", "2", "b"]);
    // The client that blocked first is served first, and the next one gets
    // what is left.
    assert_eq!(first.read().pairs(), ["a:1"]);
    let popped = second.read();
    assert_eq!(popped.strings(), ["bz3:s", "b", "2"]);
    assert_eq!(zrange(&mut c, "bz3:d1"), ["a", "1"]);
    assert_eq!(c.cmd(&["EXISTS", "bz3:s"]).i(), 0);
}

#[test]
fn bzmove_wakes_a_client_waiting_on_the_destination() {
    let mut c = conn();
    let mut popper = blocked_client(&mut c, "bz4-popper", &["BZPOPMIN", "bz4:mid", "0"]);
    let mut mover = blocked_client(
        &mut c,
        "bz4-mover",
        &["BZMOVE", "bz4:s", "bz4:mid", "MIN", "0"],
    );
    c.cmd(&["ZADD", "bz4:s", "3", "m"]);
    assert_eq!(mover.read().pairs(), ["m:3"]);
    assert_eq!(popper.read().strings(), ["bz4:mid", "m", "3"]);
}

#[test]
fn bzmove_into_a_wrong_type_leaves_the_member_in_the_source() {
    let mut c = conn();
    let mut waiting = blocked_client(
        &mut c,
        "bz5-waiting",
        &["BZMOVE", "bz5:s", "bz5:str", "MIN", "0"],
    );
    c.cmd(&["SET", "bz5:str", "x"]);
    c.cmd(&["ZADD", "bz5:s", "1", "a"]);
    assert!(waiting.read().err().starts_with("WRONGTYPE"));
    assert_eq!(zrange(&mut c, "bz5:s"), ["a", "1"]);
}

/// Both keys become strings while a client waits: it stays blocked. Once the
/// source is a sorted set with a member again, the destination's type is the
/// error it gets, and the member stays in the source (Redis 8.12.2 does the same).
#[test]
fn bzmove_waits_on_when_both_keys_become_other_types() {
    let mut c = conn();
    let mut waiting = blocked_client(
        &mut c,
        "bz7-waiting",
        &["BZMOVE", "bz7:s", "bz7:d", "MIN", "0"],
    );
    c.cmd(&["SET", "bz7:d", "x"]);
    c.cmd(&["SET", "bz7:s", "x"]);
    assert!(waiting.read_within(Duration::from_millis(300)).is_none());
    c.cmd(&["DEL", "bz7:s"]);
    c.cmd(&["ZADD", "bz7:s", "5", "e"]);
    assert!(waiting.read().err().starts_with("WRONGTYPE"));
    assert_eq!(zrange(&mut c, "bz7:s"), ["e", "5"]);
}

#[test]
fn bzmove_stays_blocked_when_the_source_becomes_another_type() {
    let mut c = conn();
    let mut waiting = blocked_client(
        &mut c,
        "bz6-waiting",
        &["BZMOVE", "bz6:s", "bz6:d", "MIN", "0"],
    );
    c.cmd(&["SET", "bz6:s", "text"]);
    assert!(waiting.read_within(Duration::from_millis(300)).is_none());
    c.cmd(&["DEL", "bz6:s"]);
    c.cmd(&["ZADD", "bz6:s", "4", "z"]);
    assert_eq!(waiting.read().pairs(), ["z:4"]);
}

// ── Events, WATCH ─────────────────────────────────────────────────────────────

fn subscribe_events(port_conn: &mut Conn, patterns: &[&str]) {
    let mut args = vec!["PSUBSCRIBE"];
    args.extend_from_slice(patterns);
    port_conn.send(&args);
    for _ in 0..patterns.len() {
        port_conn.read();
    }
}

#[test]
fn zmove_notifies_the_source_the_emptied_source_and_the_destination() {
    let mut c = conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "KEAzg"])
            .ok()
    );
    let mut sub = conn();
    subscribe_events(&mut sub, &["__keyspace@0__:ev:*"]);
    c.cmd(&["ZADD", "ev:s", "1", "a", "2", "b"]);
    sub.read(); // the ZADD
    c.cmd(&["ZMOVE", "ev:s", "ev:d", "MIN"]);
    let mut seen = Vec::new();
    for _ in 0..2 {
        let m = sub.read();
        seen.push(format!("{}={}", m.arr()[2].s(), m.arr()[3].s()));
    }
    assert_eq!(
        seen,
        ["__keyspace@0__:ev:s=zpopmin", "__keyspace@0__:ev:d=zadd"]
    );
    c.cmd(&["ZMOVE", "ev:s", "ev:d", "MAX"]);
    let mut seen = Vec::new();
    for _ in 0..3 {
        let m = sub.read();
        seen.push(format!("{}={}", m.arr()[2].s(), m.arr()[3].s()));
    }
    assert_eq!(
        seen,
        [
            "__keyspace@0__:ev:s=zpopmax",
            "__keyspace@0__:ev:s=del",
            "__keyspace@0__:ev:d=zadd"
        ]
    );
    // ZMOVEMEMBER reports `zrem` on the source.
    c.cmd(&["ZADD", "ev:s", "1", "q", "2", "r"]);
    sub.read();
    c.cmd(&["ZMOVEMEMBER", "ev:s", "ev:d", "MEMBERS", "1", "q"]);
    assert_eq!(sub.read().arr()[3].s(), "zrem");
    assert_eq!(sub.read().arr()[3].s(), "zadd");
    // Nothing moved, nothing announced: the next event is the one below.
    c.cmd(&["ZMOVE", "ev:none", "ev:d", "MIN"]);
    c.cmd(&["ZADD", "ev:probe", "1", "p"]);
    assert_eq!(sub.read().arr()[2].s(), "__keyspace@0__:ev:probe");
    c.cmd(&["CONFIG", "SET", "notify-keyspace-events", ""]);
}

#[test]
fn watch_on_a_destination_that_did_not_change_does_not_abort() {
    let mut c = conn();
    let mut w = conn();
    c.cmd(&["ZADD", "wt:d", "1", "a"]);
    c.cmd(&["ZADD", "wt:s", "1", "a"]);
    w.cmd(&["WATCH", "wt:d"]);
    // The destination already holds the member with the same score.
    c.cmd(&["ZMOVE", "wt:s", "wt:d", "MIN"]);
    w.cmd(&["MULTI"]);
    w.cmd(&["PING"]);
    assert_eq!(w.cmd(&["EXEC"]).arr().len(), 1);
    // A source that changes aborts a transaction watching it.
    c.cmd(&["ZADD", "wt:s", "1", "a"]);
    w.cmd(&["WATCH", "wt:s"]);
    c.cmd(&["ZMOVE", "wt:s", "wt:d", "MIN"]);
    w.cmd(&["MULTI"]);
    w.cmd(&["PING"]);
    assert_eq!(w.cmd(&["EXEC"]), V::Nil);
}

// ── ACL ───────────────────────────────────────────────────────────────────────

#[test]
fn acl_checks_the_source_for_read_and_write_and_the_destination_for_write() {
    let mut c = conn();
    let set = |c: &mut Conn, user: &str, rules: &[&str]| {
        let mut args = vec!["ACL", "SETUSER", user, "on", "nopass", "+@all"];
        args.extend_from_slice(rules);
        assert!(c.cmd(&args).ok());
    };
    set(&mut c, "zm_a", &["resetkeys", "%R~acl:s", "%W~acl:d"]);
    set(&mut c, "zm_b", &["resetkeys", "%RW~acl:s", "%R~acl:d"]);
    set(&mut c, "zm_c", &["resetkeys", "%RW~acl:s", "%W~acl:d"]);
    for (user, cmd) in [
        ("zm_a", ["ZMOVE", "acl:s", "acl:d", "MIN"].as_slice()),
        ("zm_b", ["ZMOVE", "acl:s", "acl:d", "MIN"].as_slice()),
        ("zm_a", ["BZMOVE", "acl:s", "acl:d", "MIN", "1"].as_slice()),
        (
            "zm_b",
            ["ZMOVEMEMBER", "acl:s", "acl:d", "MEMBERS", "1", "a"].as_slice(),
        ),
    ] {
        let mut args = vec!["ACL", "DRYRUN", user];
        args.extend_from_slice(cmd);
        let r = c.cmd(&args);
        assert!(
            r.s().contains("has no permissions to access"),
            "{user} {cmd:?}: {r:?}"
        );
    }
    for cmd in [
        ["ZMOVE", "acl:s", "acl:d", "MIN"].as_slice(),
        ["BZMOVE", "acl:s", "acl:d", "MIN", "1"].as_slice(),
        ["ZMOVEMEMBER", "acl:s", "acl:d", "MEMBERS", "1", "a"].as_slice(),
    ] {
        let mut args = vec!["ACL", "DRYRUN", "zm_c"];
        args.extend_from_slice(cmd);
        assert!(c.cmd(&args).ok(), "{cmd:?}");
    }
    // A command-level denial.
    assert!(
        c.cmd(&[
            "ACL", "SETUSER", "zm_d", "on", "nopass", "+@all", "-@write", "~*"
        ])
        .ok()
    );
    let r = c.cmd(&["ACL", "DRYRUN", "zm_d", "ZMOVE", "acl:s", "acl:d", "MIN"]);
    assert!(r.s().contains("no permissions to run"), "{r:?}");
    for user in ["zm_a", "zm_b", "zm_c", "zm_d"] {
        c.cmd(&["ACL", "DELUSER", user]);
    }
}

// ── Command table ─────────────────────────────────────────────────────────────

#[test]
fn command_info_and_getkeys_report_two_keys() {
    let mut c = conn();
    for (name, arity) in [("zmove", -4), ("bzmove", -5), ("zmovemember", -6)] {
        let info = c.cmd(&["COMMAND", "INFO", name]);
        let entry = &info.arr()[0];
        assert_eq!(entry.arr()[1].i(), arity, "{name}");
        // first key 1, last key 2, step 1
        assert_eq!(entry.arr()[3].i(), 1, "{name}");
        assert_eq!(entry.arr()[4].i(), 2, "{name}");
    }
    assert_eq!(
        c.cmd(&["COMMAND", "GETKEYS", "ZMOVE", "s", "d", "MIN"])
            .strings(),
        ["s", "d"]
    );
    assert_eq!(
        c.cmd(&["COMMAND", "GETKEYS", "BZMOVE", "s", "d", "MIN", "0"])
            .strings(),
        ["s", "d"]
    );
    assert_eq!(
        c.cmd(&[
            "COMMAND",
            "GETKEYS",
            "ZMOVEMEMBER",
            "s",
            "d",
            "MEMBERS",
            "1",
            "m"
        ])
        .strings(),
        ["s", "d"]
    );
}

// ── Propagation to a replica ──────────────────────────────────────────────────

#[test]
fn moves_reach_a_replica_with_the_same_members_and_scores() {
    let master_port = free_port();
    start(master_port, None);
    let replica_port = free_port();
    start(replica_port, Some(master_port));
    let mut m = Conn::connect(master_port);
    let mut r = Conn::connect(replica_port);
    wait_until("the replica to sync", || {
        r.cmd(&["INFO", "replication"])
            .s()
            .contains("master_link_status:up")
    });

    m.cmd(&[
        "ZADD", "rp:s", "1", "a", "2", "b", "3", "c", "4", "d", "5", "e",
    ]);
    m.cmd(&["ZADD", "rp:d", "9", "a"]);
    m.cmd(&["ZMOVE", "rp:s", "rp:d", "MIN"]);
    m.cmd(&["ZMOVE", "rp:s", "rp:d", "BYSCORE", "(2", "4", "COUNT", "1"]);
    m.cmd(&[
        "ZMOVEMEMBER",
        "rp:s",
        "rp:d",
        "NX",
        "MEMBERS",
        "2",
        "d",
        "e",
    ]);
    m.cmd(&["BZMOVE", "rp:s", "rp:d", "MAX", "1"]);
    // A move that finds nothing is not sent.
    m.cmd(&["ZMOVE", "rp:none", "rp:d", "MIN"]);

    // BZMOVE served after it blocked.
    let mut waiting = Conn::connect(master_port);
    assert!(waiting.cmd(&["CLIENT", "SETNAME", "rp-waiting"]).ok());
    waiting.send(&["BZMOVE", "rp:w", "rp:wd", "MIN", "0", "COUNT", "2"]);
    wait_until("rp-waiting to block", || {
        m.cmd(&["CLIENT", "LIST"])
            .s()
            .lines()
            .any(|line| line.contains("name=rp-waiting ") && line.contains("flags=b"))
    });
    m.cmd(&["ZADD", "rp:w", "1", "x", "2", "y", "3", "z"]);
    assert_eq!(waiting.read().pairs(), ["x:1", "y:2"]);

    assert_eq!(m.cmd(&["WAIT", "1", "5000"]).i(), 1);
    for key in ["rp:s", "rp:d", "rp:w", "rp:wd"] {
        assert_eq!(zrange(&mut m, key), zrange(&mut r, key), "{key}");
    }
    assert_eq!(zrange(&mut r, "rp:wd"), ["x", "1", "y", "2"]);
    assert_eq!(zrange(&mut r, "rp:w"), ["z", "3"]);
}
