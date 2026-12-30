// tests/on_disk_demotion.rs
//
// Values that go to disk by themselves while memory is short
// (`store::demote`): the least used go, no value is ever other than what was
// written, and nobody is told. `DEBUG TIER KEEP` (debug builds only) says how
// much memory to stay under.
#![cfg(debug_assertions)]
#![allow(clippy::disallowed_methods)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Conn(BufReader<TcpStream>);

impl Conn {
    fn send(&mut self, line: &str) {
        let args: Vec<&str> = line.split_whitespace().collect();
        let mut out = format!("*{}\r\n", args.len());
        for arg in args {
            out += &format!("${}\r\n{arg}\r\n", arg.len());
        }
        self.0.get_mut().write_all(out.as_bytes()).unwrap();
    }

    /// The next reply, on one line: a list as `[a b]`.
    fn read(&mut self) -> String {
        let mut line = String::new();
        assert!(self.0.read_line(&mut line).unwrap() > 0, "closed");
        let (kind, rest) = line.trim_end().split_at(1);
        match kind {
            "$" if rest == "-1" => "(nil)".into(),
            "$" => {
                let mut bytes = vec![0; rest.parse::<usize>().unwrap() + 2];
                self.0.read_exact(&mut bytes).unwrap();
                bytes.truncate(bytes.len() - 2);
                String::from_utf8(bytes).unwrap()
            }
            "*" if rest == "-1" => "(nil)".into(),
            "*" => {
                let n = rest.parse::<usize>().unwrap();
                let items: Vec<String> = (0..n).map(|_| self.read()).collect();
                format!("[{}]", items.join(" "))
            }
            _ => line.trim_end().trim_start_matches(['+', ':']).into(),
        }
    }

    /// A command whose arguments may have spaces.
    fn args(&mut self, args: &[&str]) -> String {
        let mut out = format!("*{}\r\n", args.len());
        for arg in args {
            out += &format!("${}\r\n{arg}\r\n", arg.len());
        }
        self.0.get_mut().write_all(out.as_bytes()).unwrap();
        self.read()
    }

    fn cmd(&mut self, line: &str) -> String {
        self.send(line);
        self.read()
    }
}

impl Server {
    fn start(io: &str, extra: &[&str]) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = common::start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--enable-debug-command", "yes", "--threads", "3"])
                .args(["--io-model", io])
                .args(extra)
                .current_dir(dir.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        });
        Server {
            child,
            port,
            _dir: dir,
        }
    }

    fn conn(&self) -> Conn {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        Conn(BufReader::new(stream))
    }
}

fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["uring", "tokio"]
    } else {
        &["tokio"]
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < until, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn number(conn: &mut Conn, line: &str) -> i64 {
    let reply = conn.cmd(line);
    reply.parse().unwrap_or_else(|_| panic!("{line}: {reply}"))
}

fn info(conn: &mut Conn, name: &str) -> i64 {
    let all = conn.cmd("INFO all");
    let line = all.lines().find_map(|line| line.strip_prefix(name));
    line.unwrap_or_else(|| panic!("no {name}")).parse().unwrap()
}

/// Until the round under way has ended, and with it what goes.
fn rest(conn: &mut Conn) {
    wait_until("the last round to end", || {
        number(conn, "DEBUG TIER BUSY") == 0
    });
}

/// Databases that change places and back while their keys' values go: each
/// value is read back as it was written.
#[test]
fn values_go_while_databases_change_places() {
    const KEYS: usize = 3000;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        conn.cmd("SELECT 2");
        for i in 0..KEYS {
            conn.send(&format!("SET k{i} {}", value(i)));
        }
        for _ in 0..KEYS {
            assert_eq!(conn.read(), "OK");
        }
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        let until = Instant::now() + Duration::from_secs(20);
        while number(&mut conn, "DEBUG TIER DEMOTED") < KEYS as i64 && Instant::now() < until {
            for _ in 0..50 {
                conn.send("SWAPDB 2 3");
                conn.send("SWAPDB 2 3");
            }
            for _ in 0..100 {
                assert_eq!(conn.read(), "OK");
            }
        }
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        rest(&mut conn);
        assert!(number(&mut conn, "DEBUG TIER DEMOTED") > 500, "{io}");
        for i in 0..KEYS {
            assert_eq!(conn.cmd(&format!("GET k{i}")), value(i), "{io}");
        }
    }
}

/// Key `i`'s value: its own, and longer than what stays in memory.
fn value(i: usize) -> String {
    format!("{i}:{}", "v".repeat(1000 + i % 100))
}

/// With more in memory than is to be kept, values go until there is not: those
/// that were not used, and not those that are.
#[test]
fn the_values_nobody_uses_go() {
    const KEYS: usize = 20_000;
    const USED: usize = 1000;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        // Their use is recorded from here on.
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        for i in 0..KEYS {
            conn.send(&format!("SET k{i} {}", value(i)));
        }
        for _ in 0..KEYS {
            assert_eq!(conn.read(), "OK");
        }
        conn.cmd("SET small v");
        conn.cmd("RPUSH list a b c");
        // Their clock counts seconds.
        std::thread::sleep(Duration::from_millis(2100));
        for i in 0..USED {
            assert_eq!(conn.cmd(&format!("GET k{i}")), value(i));
        }
        // Until most are on disk, and few of the keys looked at can still go.
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        wait_until("values to go", || {
            number(&mut conn, "DEBUG TIER DEMOTED") >= KEYS as i64 * 4 / 5
        });
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        rest(&mut conn);

        let before = number(&mut conn, "DEBUG TIER READS");
        for i in 0..USED {
            assert_eq!(conn.cmd(&format!("GET k{i}")), value(i));
        }
        let read = number(&mut conn, "DEBUG TIER READS") - before;
        assert!(read <= USED as i64 / 20, "{io}: {read} of the used went");
        for i in 0..KEYS {
            conn.send(&format!("GET k{i}"));
        }
        for i in 0..KEYS {
            assert_eq!(conn.read(), value(i), "{io}");
        }
        assert_eq!(conn.cmd("GET small"), "v");
        assert_eq!(conn.cmd("LRANGE list 0 -1"), "[a b c]");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 0, "{io}");
    }
}

/// A random number, the same each run for the same `seed`.
fn next(seed: &mut u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 11) as usize
}

/// One client, on keys of its own: what it is answered is what the values it
/// wrote say, while they go to disk and come back under it.
fn write_and_check(conn: &mut Conn, who: usize, until: Instant) -> usize {
    const KEYS: usize = 40;
    let mut held: Vec<Option<String>> = vec![None; KEYS];
    let mut seed = 0x9e37_79b9_7f4a_7c15 ^ ((who as u64 + 1) << 32);
    let mut steps = 0;
    let shown = |value: &Option<String>| value.clone().unwrap_or("(nil)".into());
    while Instant::now() < until {
        steps += 1;
        let (a, b) = (next(&mut seed) % KEYS, next(&mut seed) % KEYS);
        let (ka, kb) = (format!("c{who}:{a}"), format!("c{who}:{b}"));
        let new = format!("{steps}-{}", "x".repeat(64 + next(&mut seed) % 900));
        match next(&mut seed) % 12 {
            0 | 1 => {
                assert_eq!(conn.cmd(&format!("SET {ka} {new}")), "OK");
                held[a] = Some(new);
            }
            2 => {
                let old = conn.cmd(&format!("SET {ka} {new} GET"));
                assert_eq!(old, shown(&held[a]), "{ka}");
                held[a] = Some(new);
            }
            3 => {
                let text = held[a].get_or_insert_default();
                text.push_str("tail");
                let len = conn.cmd(&format!("APPEND {ka} tail"));
                assert_eq!(len, text.len().to_string(), "{ka}");
            }
            4 => {
                let there = held[a].take().is_some() as i64;
                let name = ["DEL", "UNLINK"][steps % 2];
                assert_eq!(number(conn, &format!("{name} {ka}")), there, "{ka}");
            }
            5 if a != b && held[a].is_some() => {
                assert_eq!(conn.cmd(&format!("RENAME {ka} {kb}")), "OK");
                held[b] = held[a].take();
            }
            6 => {
                let want = format!("[{} {}]", shown(&held[a]), shown(&held[b]));
                assert_eq!(conn.cmd(&format!("MGET {ka} {kb}")), want);
            }
            7 => {
                conn.cmd("MULTI");
                conn.cmd(&format!("GET {ka}"));
                conn.cmd(&format!("SET {kb} {new}"));
                conn.cmd(&format!("STRLEN {ka}"));
                let was = shown(&held[a]);
                held[b] = Some(new);
                let len = held[a].as_ref().map_or(0, String::len);
                assert_eq!(conn.cmd("EXEC"), format!("[{was} OK {len}]"), "{ka}");
            }
            #[cfg(feature = "lua")]
            8 => {
                let script = "EVAL redis.call('APPEND',KEYS[1],'s');\
                              return(redis.call('GET',KEYS[1])) 1";
                held[a].get_or_insert_default().push('s');
                assert_eq!(conn.cmd(&format!("{script} {ka}")), shown(&held[a]));
            }
            9 => {
                let old = conn.cmd(&format!("GETDEL {ka}"));
                assert_eq!(old, shown(&held[a]), "{ka}");
                held[a] = None;
            }
            10 if held[a].is_some() => {
                // `COPY`, and its source as it was.
                let copied = (a != b) as i64;
                if copied == 1 {
                    let line = format!("COPY {ka} {kb} REPLACE");
                    assert_eq!(number(conn, &line), 1, "{ka}");
                    held[b] = held[a].clone();
                }
            }
            _ => assert_eq!(conn.cmd(&format!("GET {ka}")), shown(&held[a]), "{ka}"),
        }
    }
    for (i, value) in held.iter().enumerate() {
        assert_eq!(conn.cmd(&format!("GET c{who}:{i}")), shown(value));
        conn.cmd(&format!("DEL c{who}:{i}"));
    }
    steps
}

/// Every value goes as soon as it can, under clients that write them. A replica
/// and the log have what the master has.
#[test]
fn values_go_under_writers_and_none_is_other_than_written() {
    for io in io_models() {
        let server = Server::start(io, &["--appendonly", "yes"]);
        let replica = Server::start(io, &[]);
        let mut conn = server.conn();
        let mut copy = replica.conn();
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        wait_until("the replica to be in step", || {
            copy.cmd("INFO replication")
                .contains("master_link_status:up")
        });
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        let until = Instant::now() + Duration::from_secs(8);
        let steps: usize = std::thread::scope(|scope| {
            let clients: Vec<_> = (0..6)
                .map(|who| {
                    let mut conn = server.conn();
                    scope.spawn(move || write_and_check(&mut conn, who, until))
                })
                .collect();
            clients.into_iter().map(|c| c.join().unwrap()).sum()
        });
        let went = number(&mut conn, "DEBUG TIER DEMOTED");
        let back = number(&mut conn, "DEBUG TIER PROMOTED");
        assert!(went > 500 && back > 200, "{io}: {steps}, {went}, {back}");
        // Every key is gone, and its record with it.
        assert_eq!(conn.cmd("DBSIZE"), "0");
        wait_until("the records to go", || {
            number(&mut conn, "DEBUG TIER RECORDS") == 0
        });
        conn.cmd("SET last v");
        wait_until("the replica to have the last", || {
            copy.cmd("GET last") == "v"
        });
        assert_eq!(copy.cmd("DBSIZE"), "1", "{io}");
    }
}

/// A value that goes is no write: a watch holds, nothing is announced, the
/// time to live stays, and a key past its time goes with its record.
#[test]
fn a_value_that_goes_is_no_write() {
    for io in io_models() {
        let server = Server::start(io, &["--notify-keyspace-events", "KEA"]);
        let mut conn = server.conn();
        let mut hears = server.conn();
        assert_eq!(conn.cmd(&format!("SET a {} PX 8000", value(1))), "OK");
        assert_eq!(conn.cmd(&format!("SET b {}", value(2))), "OK");
        hears.cmd("PSUBSCRIBE __key*__:*");
        for line in ["WATCH a b", "MULTI", "STRLEN b"] {
            conn.cmd(line);
        }
        let mut other = server.conn();
        let changes = info(&mut other, "rdb_changes_since_last_save:");
        assert_eq!(other.cmd("DEBUG TIER KEEP 0"), "OK");
        wait_until("both to go", || {
            number(&mut other, "DEBUG TIER DEMOTED") == 2
        });
        assert_eq!(other.cmd("DEBUG TIER KEEP -1"), "OK");
        rest(&mut other);
        assert_eq!(info(&mut other, "rdb_changes_since_last_save:"), changes);
        let left = number(&mut other, "PTTL a");
        assert!(left > 0 && left <= 8000, "{io}: {left}");
        assert_eq!(conn.cmd("EXEC"), format!("[{}]", value(2).len()), "{io}");
        wait_until("the first to expire", || {
            number(&mut other, "DEBUG TIER RECORDS") == 0
        });
        assert_eq!(other.cmd("EXISTS a b"), "1", "{io}");
        // The first thing heard of is the expiry.
        assert!(hears.read().contains(":a expired]"), "{io}");
    }
}

/// Clients that write `keys` each, in the ways `line` says.
fn fill(server: &Server, clients: usize, keys: usize, line: fn(usize, &str, &str) -> Vec<String>) {
    std::thread::scope(|scope| {
        for who in 0..clients {
            let mut conn = server.conn();
            scope.spawn(move || {
                for i in 0..keys {
                    let n = who * keys + i;
                    let (key, value) = (format!("k{n}"), value(n));
                    for line in line(n, &key, &value) {
                        let reply = conn.cmd(&line);
                        assert!(!reply.starts_with('-'), "{key}: {reply}");
                    }
                }
            });
        }
    });
}

/// Far more is written than `maxmemory`: values go to disk to make room, no
/// write is refused and no key is evicted, whatever writes, and each is read
/// back as it was written.
#[test]
fn more_than_maxmemory_is_written() {
    const EACH: usize = 6000;
    for io in io_models() {
        for policy in ["noeviction", "allkeys-lru"] {
            let server = Server::start(io, &["--maxmemory-policy", policy]);
            let mut conn = server.conn();
            assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
            let limit = info(&mut conn, "used_memory:") + (12 << 20);
            assert_eq!(conn.cmd(&format!("CONFIG SET maxmemory {limit}")), "OK");
            fill(&server, 4, EACH, |n, key, value| match n % 3 {
                0 => vec![format!("SET {key} {value}")],
                1 => vec!["MULTI".into(), format!("SET {key} {value}"), "EXEC".into()],
                #[cfg(feature = "lua")]
                _ => {
                    let script = "return(redis.call('SET',KEYS[1],ARGV[1]))";
                    vec![format!("EVAL {script} 1 {key} {value}")]
                }
                #[cfg(not(feature = "lua"))]
                _ => vec![format!("APPEND {key} {value}")],
            });
            assert_eq!(info(&mut conn, "evicted_keys:"), 0, "{io}, {policy}");
            assert_eq!(number(&mut conn, "DBSIZE"), 4 * EACH as i64, "{io}");
            for n in 0..4 * EACH {
                assert_eq!(conn.cmd(&format!("GET k{n}")), value(n), "{io}, {policy}");
            }
            assert_eq!(info(&mut conn, "evicted_keys:"), 0, "{io}, {policy}");
        }
    }
}

/// When nothing can go to disk, the policy has its way, at once: a write is
/// refused, or keys are evicted.
#[test]
fn the_policy_decides_when_nothing_can_go() {
    for io in io_models() {
        for policy in ["noeviction", "allkeys-lru"] {
            let server = Server::start(io, &["--maxmemory-policy", policy]);
            let mut conn = server.conn();
            assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
            let limit = info(&mut conn, "used_memory:") + (2 << 20);
            assert_eq!(conn.cmd(&format!("CONFIG SET maxmemory {limit}")), "OK");
            let began = Instant::now();
            let mut refused = 0;
            for i in 0..60_000 {
                conn.send(&format!("SET small{i} v"));
                if i % 100 == 99 {
                    for _ in 0..100 {
                        refused += conn.read().starts_with("-OOM") as i64;
                    }
                }
            }
            let took = began.elapsed();
            assert!(took < Duration::from_secs(20), "{io}, {policy}: {took:?}");
            let evicted = info(&mut conn, "evicted_keys:");
            match policy {
                "noeviction" => assert!(refused > 100 && evicted == 0, "{io}: {refused}"),
                _ => assert!(evicted > 100 && refused == 0, "{io}: {refused}, {evicted}"),
            }
            // Reads are answered all the same.
            assert_eq!(conn.cmd("ECHO here"), "here");
        }
    }
}

/// A server with `keys` text values of 1 KB, that may use `more` bytes besides.
fn at_the_limit(io: &str, policy: &str, keys: usize, more: i64) -> (Server, Conn) {
    let server = Server::start(io, &["--maxmemory-policy", policy]);
    let mut conn = server.conn();
    assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
    for i in 0..keys {
        conn.send(&format!("SET k{i} {}", value(i)));
    }
    for _ in 0..keys {
        assert_eq!(conn.read(), "OK");
    }
    let limit = info(&mut conn, "used_memory:") + more;
    assert_eq!(conn.cmd(&format!("CONFIG SET maxmemory {limit}")), "OK");
    (server, conn)
}

/// Hashes under `h` stay in memory from here on: an index covers them.
fn hashes_stay(conn: &mut Conn) {
    let made = conn.cmd("FT.CREATE stay ON HASH PREFIX 1 h SCHEMA none TAG");
    assert_eq!(made, "OK");
}

/// Whether the servers' values go to files, and not to the stand-in in memory.
fn on_files() -> bool {
    std::env::var("KIVIDB_TEST_TIER").is_ok_and(|tier| tier == "disk")
}

/// Says stop when it goes, however that is.
struct Stops<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// What gives memory back does not wait for room: with everything over the limit
/// and values still going, keys are deleted at once.
#[test]
fn a_deletion_does_not_wait_for_room() {
    for io in io_models() {
        let (_server, mut conn) = at_the_limit(io, "noeviction", 30_000, 1 << 20);
        let limit = info(&mut conn, "used_memory:") - (28 << 20);
        assert_eq!(conn.cmd(&format!("CONFIG SET maxmemory {limit}")), "OK");
        let mut most = Duration::ZERO;
        for i in 0..200 {
            let began = Instant::now();
            assert_eq!(conn.cmd(&format!("DEL k{i}")), "1", "{io}");
            most = most.max(began.elapsed());
        }
        assert!(most < Duration::from_millis(300), "{io}: {most:?}");
    }
}

/// A limit put below what is in use, and a sketch that takes most of what is
/// left: values go to disk for them, and no key is evicted.
#[test]
fn room_is_made_on_disk_for_whatever_needs_it() {
    for io in io_models() {
        for policy in ["noeviction", "allkeys-lru"] {
            let (_server, mut conn) = at_the_limit(io, policy, 20_000, -(10 << 20));
            wait_until("values to go for the lower limit", || {
                number(&mut conn, "DEBUG TIER DEMOTED") >= 9000
            });
            assert_eq!(conn.cmd("BF.RESERVE sketch 0.001 3000000"), "OK", "{io}");
            // A disk that stops for two seconds has keys evicted, where they may be.
            if policy == "noeviction" || !on_files() {
                assert_eq!(info(&mut conn, "evicted_keys:"), 0, "{io}, {policy}");
                assert_eq!(number(&mut conn, "DBSIZE"), 20_001, "{io}, {policy}");
            }
        }
    }
}

/// A sync that takes seconds has a write wait where no key may be evicted, and is
/// no reason to refuse it.
#[test]
fn a_disk_that_stops_for_seconds_refuses_no_write() {
    for io in io_models() {
        let (server, mut conn) = at_the_limit(io, "noeviction", 20_000, -(2 << 20));
        assert_eq!(conn.cmd("DEBUG TIER SYNC 3000"), "OK");
        let began = Instant::now();
        let mut other = server.conn();
        conn.send("BF.RESERVE sketch 0.001 3000000");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(other.cmd("DEBUG TIER SYNC 0"), "OK");
        assert_eq!(other.cmd("ECHO here"), "here", "{io}");
        let took = began.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "{io}: others waited {took:?}"
        );
        assert_eq!(conn.read(), "OK", "{io}");
        assert!(began.elapsed() > Duration::from_secs(2), "{io}: no wait");
        assert_eq!(number(&mut conn, "DBSIZE"), 20_001, "{io}");
    }
}

/// Nor where every sync takes seconds: there are few of them.
#[test]
fn a_disk_that_takes_seconds_over_every_sync_makes_room() {
    // It is about how many values share a sync. A real disk would add to the time.
    if on_files() {
        return;
    }
    for io in io_models() {
        let (_server, mut conn) = at_the_limit(io, "noeviction", 20_000, -(2 << 20));
        assert_eq!(conn.cmd("DEBUG TIER SYNC 1500"), "OK");
        assert_eq!(conn.cmd("BF.RESERVE sketch 0.001 3000000"), "OK", "{io}");
    }
}

/// On a disk that syncs slowly, as many values share a sync as it takes to make
/// room in time.
#[test]
fn a_slow_sync_makes_room_in_time() {
    for io in io_models() {
        let (_server, mut conn) = at_the_limit(io, "noeviction", 20_000, -(2 << 20));
        assert_eq!(conn.cmd("DEBUG TIER SYNC 60"), "OK");
        assert_eq!(conn.cmd("BF.RESERVE sketch 0.001 3000000"), "OK", "{io}");
        assert_eq!(number(&mut conn, "DBSIZE"), 20_001, "{io}");
        // And back to few where it is quick.
        assert_eq!(conn.cmd("DEBUG TIER SYNC 0"), "OK");
    }
}

/// Scripts write what cannot go to disk, while a few values can: they are
/// refused once there is no room, and do not go past the limit.
#[cfg(feature = "lua")]
#[test]
fn scripts_are_held_to_the_limit() {
    for io in io_models() {
        let (server, mut conn) = at_the_limit(io, "noeviction", 500, 4 << 20);
        hashes_stay(&mut conn);
        let before = info(&mut conn, "used_memory:");
        let stop = std::sync::atomic::AtomicBool::new(false);
        let refused: usize = std::thread::scope(|scope| {
            let _stops = Stops(&stop);
            scope.spawn(|| {
                let mut conn = server.conn();
                let mut i = 0;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    conn.cmd(&format!("GET k{}", i % 500));
                    i += 1;
                }
            });
            let writers: Vec<_> = (0..8)
                .map(|who| {
                    let mut conn = server.conn();
                    scope.spawn(move || -> usize {
                        let script = "EVAL return(redis.call('HSET',KEYS[1],'f',ARGV[1])) 1";
                        let big = "x".repeat(100_000);
                        let refused = |i: usize| {
                            let reply = conn.cmd(&format!("{script} h{who}:{i} {big}"));
                            assert!(reply == "1" || reply.contains("OOM"), "{reply}");
                            (reply != "1") as usize
                        };
                        (0..60).map(refused).sum()
                    })
                })
                .collect();
            writers.into_iter().map(|w| w.join().unwrap()).sum()
        });
        // 48 MB were asked for, and 4 are there.
        let more = info(&mut conn, "used_memory:") - before;
        assert!(refused > 300, "{io}: {refused} refused");
        assert!(more < 12 << 20, "{io}: {more} bytes more");
    }
}

/// Memory is full of what cannot go, but for a few values that are read all the
/// time, and so come back as fast as they go. Writes are not made to wait for
/// them for long.
#[test]
fn values_that_come_back_at_once_are_not_waited_for() {
    for io in io_models() {
        let (server, mut conn) = at_the_limit(io, "noeviction", 2000, 64 << 10);
        hashes_stay(&mut conn);
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut took: Vec<Duration> = std::thread::scope(|scope| {
            let _stops = Stops(&stop);
            for who in 0..2 {
                let (server, stop) = (&server, &stop);
                scope.spawn(move || {
                    let mut conn = server.conn();
                    let mut i = who * 1000;
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        conn.cmd(&format!("GET k{}", i % 2000));
                        i += 1;
                    }
                });
            }
            let write = |i: usize| {
                let began = Instant::now();
                conn.cmd(&format!("HSET h{i} f {}", "x".repeat(20_000)));
                began.elapsed()
            };
            (0..400).map(write).collect()
        });
        took.sort();
        let (half, most) = (took[200], took[399]);
        assert!(half < Duration::from_millis(20), "{io}: {half:?}");
        assert!(most < Duration::from_millis(1500), "{io}: {most:?}");
    }
}

/// Commands that name many keys, most of them on disk, and more between them
/// than there is memory for: each is answered, with every value.
#[test]
fn commands_of_many_keys_are_answered_at_the_limit() {
    const KEYS: usize = 20_000;
    // Thousands of reads: a small disk that others use takes a while over them.
    let longest = Duration::from_secs(if on_files() { 25 } else { 5 });
    for io in io_models() {
        let (server, mut conn) = at_the_limit(io, "noeviction", KEYS, -(16 << 20));
        wait_until("values to go for the lower limit", || {
            number(&mut conn, "DEBUG TIER DEMOTED") >= 14_000
        });
        for (clients, of, times) in [(16, 100, 20), (2, 6000, 2)] {
            std::thread::scope(|scope| {
                for who in 0..clients {
                    let mut conn = server.conn();
                    scope.spawn(move || {
                        let mut seed = 0x1234_5678_9abc ^ ((who as u64 + 1) << 40);
                        for _ in 0..times {
                            let keys: Vec<usize> =
                                (0..of).map(|_| next(&mut seed) % KEYS).collect();
                            let names: Vec<String> = keys.iter().map(|i| format!("k{i}")).collect();
                            let values: Vec<String> = keys.iter().map(|&i| value(i)).collect();
                            let began = Instant::now();
                            let reply = conn.cmd(&format!("MGET {}", names.join(" ")));
                            assert_eq!(reply, format!("[{}]", values.join(" ")));
                            let took = began.elapsed();
                            assert!(took < longest, "{of} keys: {took:?}");
                        }
                    });
                }
            });
        }
        assert_eq!(info(&mut conn, "evicted_keys:"), 0, "{io}");
    }
}

/// Values that are only read go again without being written. One that is written,
/// or whose key gets another time to live, goes as it is then.
#[test]
fn an_unchanged_value_goes_without_being_written() {
    const KEYS: usize = 2000;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        for i in 0..KEYS {
            assert_eq!(conn.cmd(&format!("SET k{i} {}", value(i))), "OK");
        }
        let all_go = |conn: &mut Conn| {
            assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
            wait_until("all to go", || {
                number(conn, "DEBUG TIER RECORDS") == KEYS as i64
            });
            assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
            rest(conn);
        };
        all_go(&mut conn);
        assert_eq!(number(&mut conn, "DEBUG TIER UNWRITTEN"), 0, "{io}");
        let mut now: Vec<String> = (0..KEYS).map(value).collect();
        for round in 1..=3 {
            for (i, now) in now.iter().enumerate() {
                assert_eq!(conn.cmd(&format!("GET k{i}")), *now, "{io}, {round}");
            }
            // Some change, each in a way of its own.
            for i in (0..KEYS).step_by(10) {
                let line = match i / 10 % 5 {
                    0 => {
                        now[i] = format!("{round}{}", value(i));
                        format!("SET k{i} {}", now[i])
                    }
                    1 => {
                        now[i].push('+');
                        format!("APPEND k{i} +")
                    }
                    2 => {
                        now[i].replace_range(0..1, "#");
                        format!("SETRANGE k{i} 0 #")
                    }
                    3 => format!("PEXPIRE k{i} {}", 1_000_000 + round),
                    _ => format!("RENAME k{i} k{i}"),
                };
                let reply = conn.cmd(&line);
                assert!(!reply.starts_with('-'), "{line}: {reply}");
            }
            all_go(&mut conn);
        }
        // Nine in ten, three times over.
        let unwritten = number(&mut conn, "DEBUG TIER UNWRITTEN");
        let least = 3 * (KEYS as i64 * 9 / 10);
        assert!(unwritten >= least, "{io}: {unwritten}");
        for (i, now) in now.iter().enumerate() {
            assert_eq!(conn.cmd(&format!("GET k{i}")), *now, "{io}");
        }
        assert!(number(&mut conn, "PTTL k30") > 900_000, "{io}");
        // And nothing is left of what was kept, once the keys are gone.
        assert_eq!(conn.cmd("FLUSHALL"), "OK");
        wait_until("the records to go", || {
            number(&mut conn, "DEBUG TIER RECORDS") == 0
        });
        assert_eq!(number(&mut conn, "DEBUG TIER CLEAN"), 0, "{io}");
    }
}

/// Active defrag moves values that were read back, and what is kept of them is
/// not in its way.
#[test]
fn values_read_back_are_compacted() {
    const KEYS: usize = 30_000;
    for io in io_models() {
        let server = Server::start(io, &["--activedefrag", "no"]);
        let mut conn = server.conn();
        let value = |i: usize| format!("{i}:{}", "v".repeat(400));
        let mut all = |lines: &mut dyn Iterator<Item = String>| -> Vec<String> {
            let mut replies = Vec::new();
            let lines: Vec<String> = lines.collect();
            for some in lines.chunks(500) {
                some.iter().for_each(|line| conn.send(line));
                replies.extend(some.iter().map(|_| conn.read()));
            }
            replies
        };
        all(&mut (0..KEYS).map(|i| format!("SET k{i} {}", value(i))));
        let mut other = server.conn();
        assert_eq!(other.cmd("DEBUG TIER KEEP 0"), "OK");
        wait_until("all to go", || {
            number(&mut other, "DEBUG TIER RECORDS") == KEYS as i64
        });
        assert_eq!(other.cmd("DEBUG TIER KEEP -1"), "OK");
        rest(&mut other);
        all(&mut (0..KEYS).map(|i| format!("GET k{i}")));
        assert_eq!(number(&mut other, "DEBUG TIER CLEAN"), KEYS as i64, "{io}");
        let gone = |i: &usize| !i.is_multiple_of(5);
        all(&mut (0..KEYS).filter(gone).map(|i| format!("DEL k{i}")));
        for line in [
            "CONFIG SET active-defrag-ignore-bytes 1mb",
            "CONFIG SET activedefrag yes",
        ] {
            assert_eq!(other.cmd(line), "OK");
        }
        wait_until("values to move", || {
            info(&mut other, "active_defrag_hits:") >= KEYS as i64 / 20
        });
        let left: Vec<usize> = (0..KEYS).filter(|i| !gone(i)).collect();
        let read = all(&mut left.iter().map(|i| format!("GET k{i}")));
        for (i, read) in left.iter().zip(read) {
            assert_eq!(read, value(*i), "{io}");
        }
        assert_eq!(other.cmd("FLUSHALL"), "OK");
        wait_until("what is kept to go", || {
            number(&mut other, "DEBUG TIER CLEAN") == 0
        });
        assert_eq!(number(&mut other, "DEBUG TIER RECORDS"), 0, "{io}");
    }
}

/// One client, on collections of its own: every answer is what a model of them
/// says, while they go to disk and come back under it.
fn collections_against_a_model(conn: &mut Conn, who: usize, until: Instant) -> usize {
    use std::collections::{BTreeSet, VecDeque};
    const KEYS: usize = 6;
    let mut lists: Vec<VecDeque<String>> = vec![VecDeque::new(); KEYS];
    let mut sets: Vec<BTreeSet<String>> = vec![BTreeSet::new(); KEYS];
    let mut scores: Vec<BTreeSet<(usize, String)>> = vec![BTreeSet::new(); KEYS];
    let mut streams: Vec<usize> = vec![0; KEYS];
    let mut hashes: Vec<std::collections::BTreeMap<String, String>> =
        vec![Default::default(); KEYS];
    let mut documents: Vec<Vec<usize>> = vec![Vec::new(); KEYS];
    let mut seed = 0x51_7c_c1_b7_27_22_0a_95 ^ ((who as u64 + 1) << 32);
    let mut steps = 0;
    let shown = |items: Vec<&String>| {
        let items: Vec<&str> = items.into_iter().map(String::as_str).collect();
        format!("[{}]", items.join(" "))
    };
    while Instant::now() < until {
        steps += 1;
        let k = next(&mut seed) % KEYS;
        let new = format!("{steps}-{}", "y".repeat(20 + next(&mut seed) % 60));
        let (h, j) = (format!("h{who}:{k}"), format!("j{who}:{k}"));
        let (l, s, z, x) = (
            format!("l{who}:{k}"),
            format!("s{who}:{k}"),
            format!("z{who}:{k}"),
            format!("x{who}:{k}"),
        );
        match next(&mut seed) % 20 {
            0 | 1 => {
                lists[k].push_back(new.clone());
                let len = number(conn, &format!("RPUSH {l} {new}"));
                assert_eq!(len, lists[k].len() as i64, "{l}");
            }
            2 => {
                let first = lists[k].pop_front().unwrap_or("(nil)".into());
                assert_eq!(conn.cmd(&format!("LPOP {l}")), first, "{l}");
            }
            3 if !lists[k].is_empty() => {
                let at = next(&mut seed) % lists[k].len();
                lists[k][at] = new.clone();
                assert_eq!(conn.cmd(&format!("LSET {l} {at} {new}")), "OK");
            }
            4 => {
                let all = conn.cmd(&format!("LRANGE {l} 0 -1"));
                assert_eq!(all, shown(lists[k].iter().collect()), "{l}");
            }
            5 | 6 => {
                sets[k].insert(new.clone());
                assert_eq!(number(conn, &format!("SADD {s} {new}")), 1, "{s}");
                // Half of them have deadlines of their own.
                if k % 2 == 1 {
                    let set = conn.cmd(&format!("SEXPIRE {s} 100000 MEMBERS 1 {new}"));
                    assert_eq!(set, "[1]", "{s}");
                }
            }
            7 if !sets[k].is_empty() => {
                let gone = sets[k].pop_first().unwrap();
                assert_eq!(number(conn, &format!("SREM {s} {gone}")), 1, "{s}");
            }
            8 => {
                let count = number(conn, &format!("SCARD {s}"));
                assert_eq!(count, sets[k].len() as i64, "{s}");
                if let Some(one) = sets[k].last() {
                    assert_eq!(number(conn, &format!("SISMEMBER {s} {one}")), 1, "{s}");
                }
            }
            9 => {
                scores[k].insert((steps, new.clone()));
                assert_eq!(number(conn, &format!("ZADD {z} {steps} {new}")), 1);
            }
            10 => {
                conn.cmd("MULTI");
                conn.cmd(&format!("ZPOPMIN {z}"));
                conn.cmd(&format!("ZCARD {z}"));
                let first = match scores[k].pop_first() {
                    Some((score, member)) => format!("[{member} {score}]"),
                    None => "[]".into(),
                };
                let left = scores[k].len();
                assert_eq!(conn.cmd("EXEC"), format!("[{first} {left}]"), "{z}");
            }
            11 => {
                let all = conn.cmd(&format!("ZRANGE {z} 0 -1"));
                assert_eq!(
                    all,
                    shown(scores[k].iter().map(|(_, m)| m).collect()),
                    "{z}"
                );
            }
            #[cfg(feature = "lua")]
            12 => {
                let script = "EVAL redis.call('RPUSH',KEYS[1],ARGV[1]);\
                              return(redis.call('LLEN',KEYS[1])) 1";
                lists[k].push_back(new.clone());
                let len = number(conn, &format!("{script} {l} {new}"));
                assert_eq!(len, lists[k].len() as i64, "{l}");
            }
            13 | 14 => {
                let field = format!("f{}", next(&mut seed) % 40);
                let is_new = hashes[k].insert(field.clone(), new.clone()).is_none() as i64;
                assert_eq!(
                    number(conn, &format!("HSET {h} {field} {new}")),
                    is_new,
                    "{h}"
                );
                if k % 2 == 1 {
                    let set = conn.cmd(&format!("HEXPIRE {h} 100000 FIELDS 1 {field}"));
                    assert_eq!(set, "[1]", "{h}");
                }
            }
            15 => {
                let field = format!("f{}", next(&mut seed) % 40);
                let value = hashes[k].get(&field).cloned().unwrap_or("(nil)".into());
                assert_eq!(conn.cmd(&format!("HGET {h} {field}")), value, "{h}");
                assert_eq!(number(conn, &format!("HLEN {h}")), hashes[k].len() as i64);
            }
            16 if !hashes[k].is_empty() => {
                let (field, _) = hashes[k].pop_first().unwrap();
                assert_eq!(number(conn, &format!("HDEL {h} {field}")), 1, "{h}");
            }
            17 | 18 => {
                if documents[k].is_empty() {
                    assert_eq!(conn.cmd(&format!("JSON.SET {j} $ {{\"n\":[]}}")), "OK");
                }
                documents[k].push(steps);
                let len = conn.cmd(&format!("JSON.ARRAPPEND {j} $.n {steps}"));
                assert_eq!(len, format!("[{}]", documents[k].len()), "{j}");
            }
            19 if !documents[k].is_empty() => {
                let all: Vec<String> = documents[k].iter().map(usize::to_string).collect();
                let all = format!("[[{}]]", all.join(","));
                assert_eq!(conn.cmd(&format!("JSON.GET {j} $.n")), all, "{j}");
            }
            _ => {
                streams[k] += 1;
                conn.cmd(&format!("XADD {x} * f {new}"));
                assert_eq!(number(conn, &format!("XLEN {x}")), streams[k] as i64, "{x}");
            }
        }
        if lists[k].len() > 60 {
            assert_eq!(conn.cmd(&format!("LTRIM {l} 40 -1")), "OK");
            lists[k].drain(..40);
        }
    }
    for k in 0..KEYS {
        let all = conn.cmd(&format!("LRANGE l{who}:{k} 0 -1"));
        assert_eq!(all, shown(lists[k].iter().collect()));
        let all = conn.cmd(&format!("ZRANGE z{who}:{k} 0 -1"));
        assert_eq!(all, shown(scores[k].iter().map(|(_, m)| m).collect()));
        assert_eq!(
            number(conn, &format!("SCARD s{who}:{k}")),
            sets[k].len() as i64
        );
        assert_eq!(number(conn, &format!("XLEN x{who}:{k}")), streams[k] as i64);
        for (field, value) in &hashes[k] {
            assert_eq!(conn.cmd(&format!("HGET h{who}:{k} {field}")), *value);
        }
        assert_eq!(
            number(conn, &format!("HLEN h{who}:{k}")),
            hashes[k].len() as i64
        );
    }
    steps
}

/// Collections go to disk under clients that change them, and a change made while
/// one is written out is never left out. A replica has the same.
#[test]
fn collections_go_under_writers() {
    for io in io_models() {
        let server = Server::start(io, &["--appendonly", "yes"]);
        let replica = Server::start(io, &[]);
        let mut conn = server.conn();
        let mut copy = replica.conn();
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        wait_until("the replica to be in step", || {
            copy.cmd("INFO replication")
                .contains("master_link_status:up")
        });
        assert_eq!(copy.cmd("DEBUG TIER KEEP 0"), "OK");
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        let until = Instant::now() + Duration::from_secs(10);
        std::thread::scope(|scope| {
            for who in 0..6 {
                let mut conn = server.conn();
                scope.spawn(move || collections_against_a_model(&mut conn, who, until));
            }
        });
        let went = number(&mut conn, "DEBUG TIER DEMOTED");
        let back = number(&mut conn, "DEBUG TIER PROMOTED");
        assert!(went > 300 && back > 200, "{io}: {went}, {back}");
        assert!(number(&mut copy, "DEBUG TIER DEMOTED") > 100, "{io}");
        conn.cmd("SET last v");
        wait_until("the replica to have the last", || {
            copy.cmd("GET last") == "v"
        });
        for conn in [&mut conn, &mut copy] {
            assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
            rest(conn);
        }
        for who in 0..6 {
            for k in 0..6 {
                for kind in ["l", "s", "z", "x", "h", "j"] {
                    let line = format!("DEBUG DIGEST-VALUE {kind}{who}:{k}");
                    assert_eq!(conn.cmd(&line), copy.cmd(&line), "{io}: {line}");
                }
            }
        }
        assert_eq!(conn.cmd("DBSIZE"), copy.cmd("DBSIZE"), "{io}");
        assert_eq!(conn.cmd("FLUSHALL"), "OK");
        wait_until("the records to go", || {
            number(&mut conn, "DEBUG TIER RECORDS") == 0
        });
    }
}

/// The least used keys are too small to go: those that can are found past them.
#[test]
fn small_collections_are_passed_over() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        for i in 0..3000 {
            conn.send(&format!("SADD small{i} v"));
        }
        for _ in 0..3000 {
            assert_eq!(conn.read(), "1");
        }
        // Used later, by a clock of seconds.
        std::thread::sleep(Duration::from_millis(2100));
        for i in 0..20 {
            assert_eq!(conn.cmd(&format!("SET big{i} {}", value(i))), "OK");
        }
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        let began = Instant::now();
        wait_until("the large ones to go", || {
            number(&mut conn, "DEBUG TIER DEMOTED") == 20
        });
        assert!(began.elapsed() < Duration::from_secs(8), "{io}");
        assert_eq!(number(&mut conn, "SCARD small7"), 1);
    }
}

/// When a consumer was last handed an entry is as it was, once its stream has
/// been to disk.
#[test]
fn a_stream_keeps_when_its_consumers_were_active() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        for i in 1..=20 {
            conn.cmd(&format!("XADD s {i}-1 field value-{i}"));
        }
        assert_eq!(conn.cmd("XGROUP CREATE s g 0"), "OK");
        conn.cmd("XREADGROUP GROUP g reads COUNT 3 STREAMS s >");
        conn.cmd("XGROUP CREATECONSUMER s g idle");
        let inactive = |conn: &mut Conn| {
            let all = conn.cmd("XINFO CONSUMERS s g");
            let mut times: Vec<i64> = all
                .split("inactive ")
                .skip(1)
                .map(|rest| rest.split([' ', ']']).next().unwrap().parse().unwrap())
                .collect();
            times.sort();
            times
        };
        let before = inactive(&mut conn);
        assert!(before[0] == -1 && before[1] >= 0, "{io}: {before:?}");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(conn.cmd("DEBUG TIER DEMOTE s"), "1");
        let after = inactive(&mut conn);
        assert!(after[0] == -1 && after[1] >= 300, "{io}: {after:?}");
        assert_eq!(conn.cmd("DEBUG TIER PROMOTED"), "1", "{io}");
    }
}

/// A scan of a set that goes to disk between its pages finds every member that is
/// there throughout.
#[test]
fn a_scan_goes_on_over_a_trip_to_disk() {
    const MEMBERS: usize = 5000;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        for i in 0..MEMBERS {
            conn.send(&format!("SADD s member:{i}"));
            conn.send(&format!("ZADD z {i} member:{i}"));
            conn.send(&format!("HSET h member:{i} {i}"));
        }
        for _ in 0..3 * MEMBERS {
            assert_eq!(conn.read(), "1");
        }
        for (command, key, step) in [("SSCAN", "s", 1), ("ZSCAN", "z", 2), ("HSCAN", "h", 2)] {
            let mut cursor = "0".to_string();
            let mut seen = std::collections::HashSet::new();
            loop {
                assert_eq!(conn.cmd(&format!("DEBUG TIER DEMOTE {key}")), "1", "{io}");
                let page = conn.cmd(&format!("{command} {key} {cursor} COUNT 300"));
                let page = page.trim_start_matches('[').trim_end_matches(']');
                let (next, items) = page.split_once(" [").unwrap();
                let items = items.split(' ').step_by(step);
                seen.extend(items.filter(|item| !item.is_empty()).map(str::to_string));
                cursor = next.to_string();
                if cursor == "0" {
                    break;
                }
            }
            assert_eq!(seen.len(), MEMBERS, "{io}: {command}");
        }
    }
}

/// Databases that change places while collections in them are written, and go:
/// every write that was answered is there.
#[test]
fn collections_go_while_databases_change_places() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        let stop = std::sync::atomic::AtomicBool::new(false);
        let until = Instant::now() + Duration::from_secs(6);
        // Each list is in one of the two, and each write that was answered with a
        // length is in it, in its order.
        let answered: Vec<Vec<String>> = std::thread::scope(|scope| {
            let _stops = Stops(&stop);
            // Long enough to go at once: one too small when it is looked at is not
            // looked at again for a minute.
            let first = "f".repeat(100);
            for who in 0..4 {
                assert_eq!(number(&mut conn, &format!("RPUSH l{who} {first}")), 1);
            }
            scope.spawn(|| {
                let mut conn = server.conn();
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    assert_eq!(conn.cmd("SWAPDB 0 1"), "OK");
                    // For some to go in between.
                    std::thread::sleep(Duration::from_millis(3));
                }
            });
            let writers: Vec<_> = (0..4)
                .map(|who| {
                    let mut conn = server.conn();
                    scope.spawn(move || {
                        let mut answered = vec!["f".repeat(100)];
                        let mut n = 0;
                        while Instant::now() < until {
                            n += 1;
                            let member = format!("{n}-{}", "m".repeat(40));
                            if number(&mut conn, &format!("RPUSHX l{who} {member}")) > 0 {
                                answered.push(member);
                            }
                            // A list that is written all the time does not go: it
                            // is left alone for as long as a sync may take.
                            if n % 20 == 0 {
                                let ms = if on_files() { 300 } else { 30 };
                                std::thread::sleep(Duration::from_millis(ms));
                            }
                        }
                        answered
                    })
                })
                .collect();
            writers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        assert!(number(&mut conn, "DEBUG TIER DEMOTED") > 3, "{io}");
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        rest(&mut conn);
        for (who, answered) in answered.iter().enumerate() {
            assert!(answered.len() > 50, "{io}: {}", answered.len());
            let mut found = Vec::new();
            for db in 0..2 {
                assert_eq!(conn.cmd(&format!("SELECT {db}")), "OK");
                let all = conn.cmd(&format!("LRANGE l{who} 0 -1"));
                found.push(all);
            }
            found.sort_by_key(String::len);
            assert_eq!(found[0], "[]", "{io}");
            assert_eq!(found[1], format!("[{}]", answered.join(" ")), "{io}");
            assert_eq!(conn.cmd("SELECT 0"), "OK");
        }
    }
}

/// Hashes and JSON documents go to disk, and an index made then finds them, reads
/// them back, and keeps what it covers in memory from then on.
#[test]
fn an_index_finds_documents_on_disk() {
    const DOCS: usize = 300;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        for i in 0..DOCS {
            let long = "t".repeat(80);
            conn.cmd(&format!("HSET doc:{i} n {i} t {long}"));
            conn.cmd(&format!("HSET other:{i} n {i} t {long}"));
            conn.cmd(&format!(
                "JSON.SET json:{i} $ {{\"n\":{i},\"t\":\"{long}\"}}"
            ));
        }
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        wait_until("all to go", || {
            number(&mut conn, "DEBUG TIER RECORDS") == 3 * DOCS as i64
        });
        // Some cannot be read at first: they are asked for again.
        assert_eq!(conn.cmd("DEBUG TIER FAIL 3"), "OK");
        let made = conn.cmd("FT.CREATE h ON HASH PREFIX 1 doc: SCHEMA n NUMERIC");
        assert_eq!(made, "OK");
        let made = conn.cmd("FT.CREATE j ON JSON PREFIX 1 json: SCHEMA $.n AS n NUMERIC");
        assert_eq!(made, "OK");
        for index in ["h", "j"] {
            let info = conn.cmd(&format!("FT.INFO {index}"));
            assert!(info.contains("hash_indexing_failures 0"), "{io}: {info}");
            let found = conn.args(&["FT.SEARCH", index, "@n:[100 199]", "LIMIT", "0", "0"]);
            assert_eq!(found, "[100]", "{io}: {index}");
        }
        // Those covered stay, though the others would go.
        std::thread::sleep(Duration::from_millis(500));
        let records = number(&mut conn, "DEBUG TIER RECORDS");
        assert_eq!(records, DOCS as i64, "{io}");
        // One written is found by what it has now, and one renamed under the
        // index's prefix is read back for it.
        conn.cmd("HSET doc:5 n 5000");
        assert_eq!(conn.cmd("RENAME other:7 doc:new"), "OK");
        let found = conn.args(&["FT.SEARCH", "h", "@n:[5000 5000]", "NOCONTENT"]);
        assert_eq!(found, "[1 doc:5]", "{io}");
        let found = conn.args(&["FT.SEARCH", "h", "@n:[7 7]", "NOCONTENT"]);
        assert!(
            found.starts_with("[2 ") && found.contains("doc:new"),
            "{io}: {found}"
        );
        // Without the index they go again.
        assert_eq!(conn.cmd("FT.DROPINDEX h"), "OK");
        assert_eq!(conn.cmd("HGET doc:9 n"), "9", "{io}");
    }
}

/// An index keeps its documents in memory: one whose documents on disk do not fit
/// there is refused, and nothing changes.
#[test]
fn an_index_that_does_not_fit_is_refused() {
    const DOCS: usize = 20_000;
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        for i in 0..DOCS {
            conn.send(&format!("HSET doc:{i} n {i} t {}", value(i)));
        }
        for _ in 0..DOCS {
            assert_eq!(conn.read(), "2");
        }
        for i in 0..100 {
            conn.cmd(&format!("HSET few:{i} n {i} t {}", value(i)));
        }
        let limit = info(&mut conn, "used_memory:") - (16 << 20);
        assert_eq!(conn.cmd(&format!("CONFIG SET maxmemory {limit}")), "OK");
        wait_until("most to go", || {
            number(&mut conn, "DEBUG TIER DEMOTED") >= DOCS as i64 * 3 / 5
        });
        let made = conn.cmd("FT.CREATE all ON HASH PREFIX 1 doc: SCHEMA n NUMERIC");
        assert!(made.starts_with("-OOM"), "{io}: {made}");
        assert_eq!(conn.cmd("FT._LIST"), "[]", "{io}");
        assert!(number(&mut conn, "DEBUG TIER RECORDS") > DOCS as i64 / 2);
        // One that fits is made, once values have gone for what is over the limit.
        wait_until("the index that fits", || {
            conn.cmd("FT.CREATE some ON HASH PREFIX 1 few: SCHEMA n NUMERIC") == "OK"
        });
        let found = conn.args(&["FT.SEARCH", "some", "*", "LIMIT", "0", "0"]);
        assert_eq!(found, "[100]", "{io}");
        assert_eq!(info(&mut conn, "evicted_keys:"), 0, "{io}");
        // Nor do databases change places under an index that covers too much.
        assert_eq!(conn.cmd("SELECT 1"), "OK");
        let made = conn.cmd("FT.CREATE other ON HASH PREFIX 1 doc: SCHEMA n NUMERIC");
        assert_eq!(made, "OK", "{io}");
        let swapped = conn.cmd("SWAPDB 0 1");
        assert!(swapped.starts_with("-OOM"), "{io}: {swapped}");
        assert_eq!(conn.cmd("DBSIZE"), "0", "{io}");
    }
}

/// A document that cannot be read when its index is made is one the index has not
/// met: counted, found by nothing, and found by all its fields once one is written.
/// A value of another type under the prefix is left on disk.
#[test]
fn an_index_meets_a_document_it_could_not_read_later() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        let long = "t".repeat(80);
        conn.cmd(&format!("HSET doc:1 n 1 m 1 t {long}"));
        conn.cmd(&format!("SET doc:text {long}"));
        conn.cmd("DEBUG TIER DEMOTE doc:1 doc:text");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 2, "{io}");
        // In memory, and found all along.
        conn.cmd(&format!("HSET doc:2 n 1 m 1 t {long}"));
        assert_eq!(conn.cmd("DEBUG TIER FAIL 6"), "OK");
        let made = conn.cmd("FT.CREATE i ON HASH PREFIX 1 doc: SCHEMA n NUMERIC m NUMERIC");
        assert_eq!(made, "OK");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 2, "{io}");
        let info = conn.cmd("FT.INFO i");
        assert!(info.contains("hash_indexing_failures 1"), "{io}: {info}");
        let mut found = |query: &str| conn.args(&["FT.SEARCH", "i", query, "NOCONTENT"]);
        for query in ["*", "@n:[1 1]", "-@n:[5 6]"] {
            assert_eq!(found(query), "[1 doc:2]", "{io}: {query}");
        }
        assert_eq!(server.conn().cmd("HSET doc:1 n 3"), "0");
        assert_eq!(found("@n:[3 3]"), "[1 doc:1]", "{io}");
        assert!(found("@m:[1 1]").starts_with("[2 "), "{io}");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 1, "{io}");
        // One that fails for one walk of an `FT.ALTER` and not for the next is
        // indexed whole all the same.
        conn.cmd(&format!("HSET alter:1 n 1 m 1 t {long}"));
        conn.cmd("DEBUG TIER DEMOTE alter:1");
        assert_eq!(conn.cmd("DEBUG TIER FAIL 12"), "OK");
        let made = conn.cmd("FT.CREATE a ON HASH PREFIX 1 alter: SCHEMA n NUMERIC");
        assert_eq!(made, "OK");
        assert_eq!(conn.cmd("FT.ALTER a SCHEMA ADD t TEXT m NUMERIC"), "OK");
        for query in ["@n:[1 1]", "@m:[1 1]", "@t:tttt*"] {
            let found = conn.args(&["FT.SEARCH", "a", query, "NOCONTENT"]);
            assert_eq!(found, "[1 alter:1]", "{io}: {query}");
        }
    }
}
/// A hash or a set on disk comes back when a field or a member of it is due, and
/// not before: what is due goes at its time, wherever the key went meanwhile, and
/// a replica is told.
#[test]
fn fields_on_disk_go_when_they_are_due() {
    const KEYS: usize = 300;
    // Files take longer to have them all.
    let due = if on_files() { 20_000 } else { 9_000 };
    let soon = Duration::from_millis(due - 1000);
    for io in io_models() {
        let server = Server::start(io, &["--appendonly", "yes"]);
        let replica = Server::start(io, &[]);
        let (mut conn, mut copy) = (server.conn(), replica.conn());
        let line = format!("REPLICAOF 127.0.0.1 {}", server.port);
        assert_eq!(copy.cmd(&line), "OK");
        wait_until("the replica to be in step", || {
            copy.cmd("INFO replication")
                .contains("master_link_status:up")
        });
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        let long = value(1);
        for i in 0..KEYS {
            conn.cmd(&format!("HSET h{i} stays {long} goes 1"));
            conn.cmd(&format!("HPEXPIRE h{i} {due} FIELDS 1 goes"));
            conn.cmd(&format!("SADD s{i} {long} goes"));
            conn.cmd(&format!("SPEXPIRE s{i} {due} MEMBERS 1 goes"));
            conn.cmd(&format!("HSET whole{i} goes {long}"));
            conn.cmd(&format!("HPEXPIRE whole{i} {due} FIELDS 1 goes"));
        }
        conn.cmd(&format!("HSET later stays {long} goes 1"));
        conn.cmd("HEXPIRE later 1000 FIELDS 1 goes");
        let set = Instant::now();
        let keys: Vec<String> = (0..KEYS)
            .flat_map(|i| [format!("h{i}"), format!("s{i}"), format!("whole{i}")])
            .chain(["later".into()])
            .collect();
        for some in keys.chunks(100) {
            conn.cmd(&format!("DEBUG TIER DEMOTE {}", some.join(" ")));
        }
        let all = keys.len() as i64;
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), all, "{io}");
        let read = number(&mut conn, "DEBUG TIER PROMOTED");
        // Elsewhere since, still on disk.
        assert_eq!(conn.cmd("RENAME h0 renamed"), "OK");
        assert_eq!(conn.cmd("MOVE s0 1"), "1");
        assert_eq!(conn.cmd("SWAPDB 0 2"), "OK");
        assert_eq!(conn.cmd("SELECT 2"), "OK");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), all, "{io}");
        assert!(set.elapsed() < soon, "too slow a machine");
        assert_eq!(number(&mut conn, "DEBUG TIER PROMOTED"), read, "{io}");
        assert_eq!(info(&mut conn, "expired_subkeys:"), 0, "{io}");
        wait_until("those that are due to go", || {
            info(&mut conn, "expired_subkeys:") == 3 * KEYS as i64
        });
        assert!(set.elapsed() >= soon, "{io}");
        // One still on disk, read by nothing.
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 1, "{io}");
        let back = number(&mut conn, "DEBUG TIER PROMOTED") - read;
        assert_eq!(back, all - 1, "{io}");
        conn.cmd("SET last v");
        copy.cmd("SELECT 2");
        wait_until("the replica to have the last", || {
            copy.cmd("GET last") == "v"
        });
        for conn in [&mut conn, &mut copy] {
            assert_eq!(number(conn, "DBSIZE"), 2 * KEYS as i64 + 1, "{io}");
            for key in ["renamed", "h1", "h299"] {
                assert_eq!(
                    conn.cmd(&format!("HGETALL {key}")),
                    format!("[stays {long}]")
                );
            }
            assert_eq!(conn.cmd("SMEMBERS s1"), format!("[{long}]"), "{io}");
            assert_eq!(conn.cmd("HGET later goes"), "1", "{io}");
            assert_eq!(conn.cmd("SELECT 1"), "OK");
            assert_eq!(conn.cmd("SMEMBERS s0"), format!("[{long}]"), "{io}");
        }
    }
}

/// Fields that are due while their values go to disk and come back all the time go
/// once each, and the others stay.
#[test]
fn fields_are_due_while_values_go_and_come_back() {
    for io in io_models() {
        let server = Server::start(io, &["--appendonly", "yes"]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        let count = std::sync::atomic::AtomicI64::new(0);
        let until = Instant::now() + Duration::from_secs(9);
        std::thread::scope(|scope| {
            for who in 0..4 {
                let (mut conn, count) = (server.conn(), &count);
                scope.spawn(move || {
                    // How many fields of each hash have no deadline.
                    let mut kept: Vec<i64> = Vec::new();
                    while Instant::now() < until {
                        let n = kept.len();
                        let h = format!("h{who}:{n}");
                        conn.cmd(&format!("HSET {h} stays {} goes 1", value(n)));
                        // Far enough for it to go to disk before.
                        let ms = 5500 + n % 3000;
                        let set = conn.cmd(&format!("HPEXPIRE {h} {ms} FIELDS 1 goes"));
                        assert_eq!(set, "[1]");
                        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        kept.push(1);
                        // One made before, about when its field is due.
                        let old = n * 2 / 5;
                        let new = conn.cmd(&format!("HSET h{who}:{old} f{n} 1"));
                        assert_eq!(new, "1");
                        kept[old] += 1;
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    std::thread::sleep(Duration::from_secs(10));
                    for (k, kept) in kept.into_iter().enumerate() {
                        assert_eq!(number(&mut conn, &format!("HLEN h{who}:{k}")), kept);
                    }
                });
            }
        });
        let went = count.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(info(&mut conn, "expired_subkeys:"), went, "{io}");
        let demoted = number(&mut conn, "DEBUG TIER DEMOTED");
        assert!(demoted > went, "{io}: {demoted} of {went}");
    }
}

/// A document whose text is short and which takes much more in memory counts for
/// that.
#[test]
fn an_index_counts_what_documents_take_in_memory() {
    const DOCS: usize = 1000;
    let nulls = vec!["null"; 1000].join(",");
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        for i in 0..DOCS {
            let set = conn.cmd(&format!("JSON.SET j{i} $ {{\"n\":{i},\"x\":[{nulls}]}}"));
            assert_eq!(set, "OK");
        }
        let before = info(&mut conn, "used_memory:");
        for from in (0..DOCS).step_by(100) {
            let keys: Vec<String> = (from..from + 100).map(|i| format!("j{i}")).collect();
            let went = number(&mut conn, &format!("DEBUG TIER DEMOTE {}", keys.join(" ")));
            assert_eq!(went, 100, "{io}");
        }
        let after = info(&mut conn, "used_memory:");
        assert!(before - after > 20 << 20, "{io}: {before}, {after}");
        // Twice their text would fit.
        let limit = after + (12 << 20);
        assert_eq!(conn.cmd(&format!("CONFIG SET maxmemory {limit}")), "OK");
        let made = conn.cmd("FT.CREATE i ON JSON PREFIX 1 j SCHEMA $.n AS n NUMERIC");
        assert!(made.starts_with("-OOM"), "{io}: {made}");
        assert_eq!(
            conn.cmd(&format!("CONFIG SET maxmemory {}", before * 2)),
            "OK"
        );
        let made = conn.cmd("FT.CREATE i ON JSON PREFIX 1 j SCHEMA $.n AS n NUMERIC");
        assert_eq!(made, "OK", "{io}");
    }
}

/// An index that has begun to cover hashes on disk, and has not come to them all,
/// when the time comes that one of their fields was due at first: they are left to
/// its walk, and what is due elsewhere goes on expiring.
#[test]
fn fields_are_due_while_an_index_is_made() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let (mut conn, mut other) = (server.conn(), server.conn());
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        let set = Instant::now();
        let keys: Vec<String> = (0..200).map(|i| format!("doc:{i}")).collect();
        for key in &keys {
            conn.cmd(&format!("HSET {key} n 1 goes 1 t {}", value(1)));
            // The first is what is watched for still, once there is the second.
            conn.cmd(&format!("HPEXPIRE {key} 3000 FIELDS 1 goes"));
            conn.cmd(&format!("HPEXPIRE {key} 900000 FIELDS 1 goes"));
        }
        let went = number(&mut conn, &format!("DEBUG TIER DEMOTE {}", keys.join(" ")));
        assert_eq!(went, 200, "{io}");
        assert_eq!(conn.cmd("DEBUG TIER SLOW 20"), "OK");
        assert!(
            set.elapsed() < Duration::from_millis(2500),
            "too slow a machine"
        );
        std::thread::sleep(Duration::from_millis(2500) - set.elapsed());
        conn.send("FT.CREATE i ON HASH PREFIX 1 doc: SCHEMA n NUMERIC");
        while set.elapsed() < Duration::from_millis(4000) {
            other.args(&["FT.SEARCH", "i", "@n:[1 1]", "LIMIT", "0", "5"]);
            other.args(&["FT.SEARCH", "i", "-@n:[2 2]", "LIMIT", "0", "5"]);
        }
        assert_eq!(conn.read(), "OK", "{io}");
        conn.cmd("HSET last a 1 b 1");
        conn.cmd("HPEXPIRE last 200 FIELDS 1 a");
        wait_until("a field to go", || {
            info(&mut other, "expired_subkeys:") == 1
        });
        let found = conn.args(&["FT.SEARCH", "i", "@n:[1 1]", "LIMIT", "0", "0"]);
        assert_eq!(found, "[200]", "{io}");
        assert_eq!(conn.cmd("HLEN doc:7"), "3", "{io}");
    }
}

/// Keys go on expiring while a field that is due waits for the disk, and nothing
/// that is due comes back while writes are paused.
#[test]
fn keys_expire_while_a_field_waits_for_the_disk() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        conn.cmd(&format!("HSET h goes 1 t {}", value(1)));
        conn.cmd("HPEXPIRE h 1000 FIELDS 1 goes");
        assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE h"), 1);
        assert_eq!(conn.cmd("DEBUG TIER SLOW 4000"), "OK");
        std::thread::sleep(Duration::from_millis(1500));
        for i in 0..100 {
            conn.cmd(&format!("SET k{i} v PX 100"));
        }
        let began = Instant::now();
        wait_until("the keys to go", || number(&mut conn, "DBSIZE") == 1);
        assert!(began.elapsed() < Duration::from_secs(2), "{io}");
        assert_eq!(info(&mut conn, "expired_subkeys:"), 0, "{io}");
        assert_eq!(conn.cmd("DEBUG TIER SLOW 0"), "OK");
        wait_until("the field to go", || {
            info(&mut conn, "expired_subkeys:") == 1
        });

        let set = Instant::now();
        let keys: Vec<String> = (0..200).map(|i| format!("h{i}")).collect();
        for key in &keys {
            conn.cmd(&format!("HSET {key} goes 1 t {}", value(1)));
            conn.cmd(&format!("HPEXPIRE {key} 4000 FIELDS 1 goes"));
        }
        let went = number(&mut conn, &format!("DEBUG TIER DEMOTE {}", keys.join(" ")));
        assert_eq!(went, 200, "{io}");
        assert_eq!(conn.cmd("CLIENT PAUSE 7000 WRITE"), "OK");
        // None was due before that.
        let took = set.elapsed();
        assert!(
            took < Duration::from_secs(4),
            "too slow a machine: {took:?}"
        );
        let gone = info(&mut conn, "expired_subkeys:");
        let records = number(&mut conn, "DEBUG TIER RECORDS");
        std::thread::sleep(Duration::from_millis(4800));
        assert_eq!(info(&mut conn, "expired_subkeys:"), gone, "{io}");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), records, "{io}");
        wait_until("those due to go", || {
            info(&mut conn, "expired_subkeys:") == 201
        });
    }
}

/// A time series goes to disk unless it is linked to others: one that has a
/// compaction, or is one, stays, and gets every bucket. One renamed on disk is
/// found by its labels under its new name, and what its retention trimmed stays
/// trimmed.
#[test]
fn time_series_go_but_those_linked() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        for key in ["from", "to", "alone", "short"] {
            let made = conn.cmd(&format!("TS.CREATE {key} LABELS kind {key}"));
            assert_eq!(made, "OK");
        }
        assert_eq!(conn.cmd("TS.ALTER short RETENTION 10"), "OK");
        assert_eq!(conn.cmd("TS.CREATERULE from to AGGREGATION sum 10"), "OK");
        for at in 1..=100 {
            for key in ["from", "alone", "short"] {
                assert_eq!(number(&mut conn, &format!("TS.ADD {key} {at} 1")), at);
            }
        }
        // Not when it is asked for, nor on its own.
        assert_eq!(number(&mut conn, "DEBUG TIER DEMOTE from to"), 0, "{io}");
        assert_eq!(conn.cmd("DEBUG TIER KEEP 0"), "OK");
        wait_until("those alone to go", || {
            number(&mut conn, "DEBUG TIER RECORDS") == 2
        });
        for at in 101..=200 {
            assert_eq!(number(&mut conn, &format!("TS.ADD from {at} 1")), at);
        }
        let buckets = conn.cmd("TS.RANGE to 20 +");
        assert_eq!(buckets.matches(" 10]").count(), 18, "{io}: {buckets}");
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 2, "{io}");
        assert_eq!(conn.cmd("RENAME alone other"), "OK");
        let found = conn.cmd("TS.QUERYINDEX kind=alone");
        assert_eq!(found, "[other]", "{io}");
        assert!(conn.cmd("TS.GET other").starts_with("[100 "), "{io}");
        // Linked once it is on disk: read back, and it stays.
        assert_eq!(conn.cmd("TS.CREATE sums"), "OK");
        assert_eq!(
            conn.cmd("TS.CREATERULE other sums AGGREGATION sum 10"),
            "OK"
        );
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(number(&mut conn, "DEBUG TIER RECORDS"), 1, "{io}");
        for at in 101..=111 {
            assert_eq!(number(&mut conn, &format!("TS.ADD other {at} 1")), at);
        }
        assert!(conn.cmd("TS.GET sums").starts_with("[100 10"), "{io}");
        assert_eq!(conn.cmd("TS.RANGE short 0 90"), "[]", "{io}");
    }
}

/// Fields that are due go once the disk takes the reads it refused.
#[test]
fn fields_that_are_due_wait_for_a_busy_disk() {
    for io in io_models() {
        let server = Server::start(io, &[]);
        let mut conn = server.conn();
        assert_eq!(conn.cmd("DEBUG TIER KEEP -1"), "OK");
        assert_eq!(conn.cmd("DEBUG TIER REFUSE 120"), "OK");
        for i in 0..50 {
            conn.cmd(&format!("HSET h{i} f 1 g {}", value(i)));
            conn.cmd(&format!("HPEXPIRE h{i} 1000 FIELDS 1 f"));
            assert_eq!(conn.cmd(&format!("DEBUG TIER DEMOTE h{i}")), "1", "{io}");
        }
        wait_until("the fields to go", || {
            info(&mut conn, "expired_subkeys:") == 50
        });
        assert_eq!(conn.cmd("HLEN h7"), "1", "{io}");
    }
}
