#![allow(clippy::disallowed_methods)]
// tests/script_home.rs
//
// Connections whose scripts keep one hash tag busy are served by one
// io_uring worker (`src/script_home.rs`): they move there between two turns
// of their loop, and nothing of theirs changes with it. Real `kividb`
// processes with four workers.
//
// What a script takes and what the workers do is said by the test
// (`Server::costs`), not measured, and time passes with the scripts: who
// moves does not depend on the machine. Debug builds only, as that is.
#![cfg(all(feature = "lua", target_os = "linux", debug_assertions))]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;
use common::{restart_verified, start_verified};

#[derive(Debug, Clone, PartialEq)]
enum V {
    Str(String),
    Err(String),
    Int(i64),
    Arr(Vec<V>),
    Map(Vec<V>),
    Push(Vec<V>),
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
                s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
                s.set_nodelay(true).unwrap();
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

    fn request(args: &[&str]) -> Vec<u8> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
        }
        buf
    }

    fn send(&mut self, args: &[&str]) {
        self.writer.write_all(&Self::request(args)).unwrap();
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        self.send(args);
        self.read()
    }

    fn read(&mut self) -> V {
        self.try_read().expect("a reply")
    }

    fn try_read(&mut self) -> std::io::Result<V> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        let (kind, rest) = line.split_at(1);
        let many = |c: &mut Self, n: usize| -> std::io::Result<Vec<V>> {
            (0..n).map(|_| c.try_read()).collect()
        };
        Ok(match kind {
            "+" => V::Str(rest.to_string()),
            "-" => V::Err(rest.to_string()),
            ":" => V::Int(rest.parse().unwrap()),
            "_" => V::Nil,
            "," => V::Str(rest.to_string()),
            "$" | "=" => {
                let len: i64 = rest.parse().unwrap();
                if len < 0 {
                    return Ok(V::Nil);
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data)?;
                data.truncate(len as usize);
                V::Str(String::from_utf8_lossy(&data).into_owned())
            }
            "*" if rest == "-1" => V::Nil,
            "*" => V::Arr(many(self, rest.parse().unwrap())?),
            "%" => {
                let n: usize = rest.parse().unwrap();
                V::Map(many(self, 2 * n)?)
            }
            ">" => V::Push(many(self, rest.parse().unwrap())?),
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        })
    }

    /// The field `name` of `INFO stats` or `INFO clients`.
    fn info(&mut self, name: &str) -> i64 {
        let info = self.cmd(&["INFO", "everything"]);
        let field = format!("\n{name}:");
        let at = info.s().find(&field).expect(name) + field.len();
        info.s()[at..].lines().next().unwrap().parse().unwrap()
    }

    fn moved(&mut self) -> i64 {
        self.info("scripts_connections_moved")
    }

    /// `n` scripts on `key`, eight in flight, each answered in turn.
    fn run_scripts(&mut self, sha: &str, key: &str, from: usize, n: usize) {
        const AHEAD: usize = 8;
        for i in from..from + n {
            self.send(&["EVALSHA", sha, "1", key, &i.to_string()]);
            if i >= from + AHEAD {
                assert_eq!(self.read(), V::Str((i - AHEAD).to_string()));
            }
        }
        for i in from + n.saturating_sub(AHEAD)..from + n {
            assert_eq!(self.read(), V::Str(i.to_string()));
        }
    }
}

struct Server {
    port: u16,
    child: Child,
    dir: PathBuf,
    args: Vec<String>,
}

fn spawn(dir: &std::path::Path, port: u16, extra: &[String]) -> Child {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("server.log"))
        .unwrap();
    Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir)
        .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
        .args(["--threads", "4", "--io-model", "uring"])
        .env("KIVIDB_TEST_AFFINITY", dir.join("costs"))
        .envs(
            extra
                .iter()
                .filter_map(|arg| arg.strip_prefix("@env:")?.split_once('=')),
        )
        .args(["--update-check", "no", "--save", ""])
        .args(extra.iter().filter(|arg| !arg.starts_with("@env:")))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

/// Of a worker's time, in percent: scripts, the requests they come in, and
/// other work.
type Does = [u64; 3];
const IDLE: [Does; 4] = [[0; 3]; 4];

impl Server {
    /// Scripts that take a millisecond, and workers with nothing else to do.
    /// An argument `@env:NAME=VALUE` is a variable.
    fn start(args: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        write_costs(&dir, 1000, &IDLE);
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let (child, port) = start_verified(|port| spawn(&dir, port, &args));
        Server {
            port,
            child,
            dir,
            args,
        }
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// From now on a script takes `script_us`, and the workers do `does`.
    fn costs(&self, script_us: u64, does: &[Does; 4]) {
        write_costs(&self.dir, script_us, does);
    }
}

/// As if a read brought eight scripts, whatever it does.
fn write_costs(dir: &std::path::Path, script_us: u64, does: &[Does; 4]) {
    write_all_costs(dir, script_us, 8, does);
}

/// Whole at any time: the server reads it as it likes. `reads` bring 64
/// scripts; 0: as they are counted.
fn write_all_costs(dir: &std::path::Path, script_us: u64, reads: u64, does: &[Does; 4]) {
    let said: Vec<String> = does.iter().flatten().map(u64::to_string).collect();
    let new = dir.join("costs.new");
    std::fs::write(&new, format!("{script_us} {reads} {}\n", said.join(" "))).unwrap();
    std::fs::rename(new, dir.join("costs")).unwrap();
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Appends to its key and returns what it appended, after some work: long
/// beside what reading its request costs, and quick for a script.
const APPENDS: &str = "redis.call('RPUSH', KEYS[1], ARGV[1]) local x = 0 \
                       for i = 1, 4000 do x = x + i end return ARGV[1]";

fn load(c: &mut Conn, script: &str) -> String {
    c.cmd(&["SCRIPT", "LOAD", script]).s().to_string()
}

/// Every connection runs `n` scripts at once with the others, on a key of its
/// own under one tag: `ahead` in one write, and their replies read before the
/// next.
fn in_batches(conns: Vec<Conn>, sha: &str, from: usize, n: usize, ahead: usize) -> Vec<Conn> {
    let threads: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut c)| {
            let (sha, key) = (sha.to_string(), format!("{{q}}:{i}"));
            std::thread::spawn(move || {
                for at in (from..from + n).step_by(ahead) {
                    let requests: Vec<u8> = (at..at + ahead)
                        .flat_map(|n| Conn::request(&["EVALSHA", &sha, "1", &key, &n.to_string()]))
                        .collect();
                    c.writer.write_all(&requests).unwrap();
                    for n in at..at + ahead {
                        assert_eq!(c.read(), V::Str(n.to_string()));
                    }
                }
                c
            })
        })
        .collect();
    threads.into_iter().map(|t| t.join().unwrap()).collect()
}

/// Every connection of `conns` runs `n` scripts, all at once, on a key of
/// its own under one tag; `from` is what the first appends.
fn together(conns: Vec<Conn>, sha: &str, tag: &str, from: usize, n: usize) -> Vec<Conn> {
    let threads: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut c)| {
            let (sha, key) = (sha.to_string(), format!("{{{tag}}}:{i}"));
            std::thread::spawn(move || {
                c.run_scripts(&sha, &key, from, n);
                c
            })
        })
        .collect();
    threads.into_iter().map(|t| t.join().unwrap()).collect()
}

/// [`together`], a thousand scripts at a time from `from` on, until `done`
/// says so: a connection that is not between two requests when it is to move
/// stays until it is looked at again. How far they got.
fn until(
    mut conns: Vec<Conn>,
    sha: &str,
    mut from: usize,
    mut done: impl FnMut() -> bool,
) -> (Vec<Conn>, usize) {
    for _ in 0..60 {
        conns = together(conns, sha, "q", from, 1000);
        from += 1000;
        if done() {
            return (conns, from);
        }
    }
    panic!("not after {from} scripts of each connection");
}

fn whole(c: &mut Conn, key: &str, n: usize) {
    let V::Arr(list) = c.cmd(&["LRANGE", key, "0", "-1"]) else {
        panic!("LRANGE {key}")
    };
    let expected: Vec<V> = (0..n).map(|i| V::Str(i.to_string())).collect();
    assert_eq!(list.len(), n, "{key}");
    assert!(list == expected, "{key} is out of order");
}

/// The connections of one busy tag come together on one worker, each with
/// its id, name, database, protocol and user, and every script of each is
/// answered in order; what a connection can do, it still does after.
#[test]
fn connections_of_a_busy_tag_move_and_nothing_else_changes() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    admin.cmd(&[
        "ACL",
        "SETUSER",
        "worker",
        "on",
        ">pw",
        "~*",
        "&*",
        "+@all",
        "-flushall",
    ]);
    let mut ids = Vec::new();
    let conns: Vec<Conn> = (0..8)
        .map(|i| {
            let mut c = server.conn();
            c.cmd(&["CLIENT", "SETNAME", &format!("n{i}")]);
            if i % 2 == 0 {
                assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
            }
            if i >= 4 {
                assert_eq!(c.cmd(&["AUTH", "worker", "pw"]).s(), "OK");
            }
            assert_eq!(c.cmd(&["SELECT", &(i % 3).to_string()]).s(), "OK");
            ids.push(c.cmd(&["CLIENT", "ID"]).i());
            c
        })
        .collect();
    let connected = admin.info("connected_clients");
    // Two or three of them are on the worker that becomes their home.
    let (conns, ran) = until(conns, &sha, 0, || admin.moved() >= 5);
    let conns = together(conns, &sha, "q", ran, 1000);
    let (moved, ran) = (admin.moved(), ran + 1000);
    assert!((5..=7).contains(&moved), "{moved} moves");
    // There they stay.
    let mut conns = together(conns, &sha, "q", ran, 1000);
    let ran = ran + 1000;
    assert_eq!(admin.moved(), moved);
    assert_eq!(admin.info("connected_clients"), connected);

    for (i, c) in conns.iter_mut().enumerate() {
        let db = (i % 3).to_string();
        assert_eq!(c.cmd(&["CLIENT", "ID"]).i(), ids[i]);
        assert_eq!(c.cmd(&["CLIENT", "GETNAME"]).s(), format!("n{i}"));
        let user = if i >= 4 { "worker" } else { "default" };
        assert_eq!(c.cmd(&["ACL", "WHOAMI"]).s(), user);
        assert_eq!(c.cmd(&["FLUSHALL", "x"]).s().contains("NOPERM"), i >= 4);
        whole(c, &format!("{{q}}:{i}"), ran);
        c.cmd(&["HSET", "h", "f", "v"]);
        assert_eq!(matches!(c.cmd(&["HGETALL", "h"]), V::Map(_)), i % 2 == 0);
        assert!(
            c.cmd(&["CLIENT", "INFO"])
                .s()
                .contains(&format!(" db={db} ")),
            "db of {i}"
        );
        // A transaction, and one a watched key's change ends.
        c.cmd(&["MULTI"]);
        c.cmd(&["SET", "t", "1"]);
        assert_eq!(c.cmd(&["EXEC"]), V::Arr(vec![V::Str("OK".into())]));
        c.cmd(&["WATCH", "t"]);
        admin.cmd(&["SELECT", &db]);
        admin.cmd(&["SET", "t", "2"]);
        c.cmd(&["MULTI"]);
        c.cmd(&["SET", "t", "3"]);
        assert_eq!(c.cmd(&["EXEC"]), V::Nil);
        // Blocked, and woken from another connection.
        c.send(&["BZPOPMIN", "z", "20"]);
        std::thread::sleep(Duration::from_millis(30));
        admin.cmd(&["ZADD", "z", "1", "m"]);
        assert!(matches!(c.read(), V::Arr(got) if got.len() == 3));
    }
    // What is pushed to it: a tracked key's invalidation (RESP3).
    let c = &mut conns[0];
    c.cmd(&["CLIENT", "TRACKING", "ON"]);
    c.cmd(&["GET", "t"]);
    admin.cmd(&["SELECT", "0"]);
    admin.cmd(&["SET", "t", "9"]);
    assert!(matches!(c.read(), V::Push(_)));
    // A message, to one that subscribes.
    let c = &mut conns[1];
    c.send(&["SUBSCRIBE", "news"]);
    c.read();
    admin.cmd(&["PUBLISH", "news", "hello"]);
    assert!(matches!(c.read(), V::Arr(m) if m[2] == V::Str("hello".into())));
    // And a kill ends it, idle as it is.
    for (c, id) in conns.iter_mut().zip(&ids) {
        let killed = admin.cmd(&["CLIENT", "KILL", "ID", &id.to_string()]);
        assert_eq!(killed, V::Int(1));
        while c.try_read().is_ok() {}
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while admin.info("connected_clients") != 1 {
        assert!(
            Instant::now() < deadline,
            "killed clients are still counted"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A connection in a state of its own stays where it is while it is in it.
fn stays_while(enter: &[&str], leave: &[&str], replies: bool) {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    for c in &mut conns {
        c.cmd(&["HELLO", "3"]);
        c.send(enter);
        if replies {
            c.read();
        }
    }
    if replies {
        conns = together(conns, &sha, "q", 0, 600);
    } else {
        for (i, c) in conns.iter_mut().enumerate() {
            for n in 0..600 {
                c.send(&["EVALSHA", &sha, "1", &format!("{{q}}:{i}"), &n.to_string()]);
            }
        }
        for i in 0..8 {
            let deadline = Instant::now() + Duration::from_secs(30);
            while admin.cmd(&["LLEN", &format!("{{q}}:{i}")]) != V::Int(600) {
                assert!(Instant::now() < deadline, "not all were run");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    assert_eq!(admin.moved(), 0, "{enter:?}");
    for c in &mut conns {
        c.cmd(leave);
    }
    let (_conns, ran) = until(conns, &sha, 600, || admin.moved() >= 5);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran);
    }
}

#[test]
fn a_connection_that_watches_a_key_stays() {
    stays_while(&["WATCH", "w"], &["UNWATCH"], true);
}

#[test]
fn a_connection_that_tracks_keys_stays() {
    // Its scripts are not told of their own writes.
    stays_while(
        &["CLIENT", "TRACKING", "ON", "NOLOOP"],
        &["CLIENT", "TRACKING", "OFF"],
        true,
    );
}

#[test]
fn a_connection_that_subscribes_stays() {
    stays_while(&["SUBSCRIBE", "ch"], &["UNSUBSCRIBE", "ch"], true);
}

#[test]
fn a_connection_that_wants_no_replies_stays() {
    stays_while(
        &["CLIENT", "REPLY", "OFF"],
        &["CLIENT", "REPLY", "ON"],
        false,
    );
}

/// Neither plain commands, nor scripts that are short beside what their
/// requests cost, nor scripts among many plain commands, nor scripts of
/// several tags in turn move a connection.
#[test]
fn other_connections_stay() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let appends = load(&mut admin, APPENDS);
    // Short ones, first.
    server.costs(7, &IDLE);
    let conns = (0..8).map(|_| server.conn()).collect();
    let conns = together(conns, &appends, "q", 0, 1000);
    assert_eq!(admin.moved(), 0);
    server.costs(1000, &IDLE);
    let threads: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut c)| {
            let appends = appends.clone();
            std::thread::spawn(move || {
                let key = format!("{{q}}:{i}");
                for n in 0..3000 {
                    c.cmd(&["SET", &format!("k{n}"), "v"]);
                }
                for n in 0..600 {
                    c.cmd(&["EVALSHA", &appends, "1", &key, &n.to_string()]);
                    for _ in 0..3 {
                        c.cmd(&["GET", &key[..3]]);
                    }
                }
                for n in 0..1200 {
                    let key = format!("{{r{}}}:{i}", n % 5);
                    c.cmd(&["EVALSHA", &appends, "1", &key, &n.to_string()]);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(admin.moved(), 0);
}

/// Connections that send a short script when the one before it is answered
/// stay where they are; those that send several together move; and when they send
/// one at a time again, they go back.
#[test]
fn only_connections_that_send_scripts_together_move() {
    let server = Server::start(&[]);
    write_all_costs(&server.dir, 20, 0, &IDLE);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let conns = (0..8).map(|_| server.conn()).collect();
    let mut conns = in_batches(conns, &sha, 0, 1600, 1);
    let mut ran = 1600;
    assert_eq!(admin.moved(), 0);
    while admin.moved() < 5 {
        assert!(ran < 60_000, "not after {ran} scripts of each connection");
        conns = in_batches(conns, &sha, ran, 1600, 8);
        ran += 1600;
    }
    conns = in_batches(conns, &sha, ran, 1600, 8);
    ran += 1600;
    let gathered = admin.moved();
    assert!(gathered <= 7, "{gathered}");
    while admin.moved() < 2 * gathered {
        assert!(ran < 120_000, "{} of {gathered} are back", admin.moved());
        conns = in_batches(conns, &sha, ran, 1600, 1);
        ran += 1600;
    }
    conns = in_batches(conns, &sha, ran, 1600, 1);
    ran += 1600;
    assert_eq!(admin.moved(), 2 * gathered);
    // Long ones move, sent one at a time as they are.
    write_all_costs(&server.dir, 100, 0, &IDLE);
    while admin.moved() < 2 * gathered + 5 {
        assert!(ran < 200_000, "long scripts do not move them");
        conns = in_batches(conns, &sha, ran, 1600, 1);
        ran += 1600;
    }
    drop(conns);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran);
    }
}

/// Eight connections with a tag each, two or three on every worker, and
/// `does` what the workers do: how many moved, and as many again later.
fn a_tag_each(does: [Does; 4]) -> (i64, i64) {
    let server = Server::start(&[]);
    server.costs(1000, &does);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    let mut run = |from: usize| {
        let threads: Vec<_> = std::mem::take(&mut conns)
            .into_iter()
            .enumerate()
            .map(|(i, mut c)| {
                let sha = sha.clone();
                std::thread::spawn(move || {
                    c.run_scripts(&sha, &format!("{{own{i}}}:x"), from, 8000);
                    c
                })
            })
            .collect();
        conns = threads.into_iter().map(|t| t.join().unwrap()).collect();
        admin.moved()
    };
    let moved = (run(0), run(8000));
    for i in 0..8 {
        whole(&mut admin, &format!("{{own{i}}}:x"), 16_000);
    }
    moved
}

/// Tags that one connection uses stay where they are found as long as no
/// worker is full.
#[test]
fn connections_with_a_tag_each_stay() {
    assert_eq!(a_tag_each([[60, 10, 0]; 4]), (0, 0));
}

/// Nor do they move when every worker is.
#[test]
fn connections_with_a_tag_each_stay_when_every_worker_is_full() {
    let (moved, later) = a_tag_each([[90, 10, 0]; 4]);
    // Three on one worker and one on another at most.
    assert!(moved <= 1 && later == moved, "{moved}, {later}");
}

/// One worker is full, and the others have nothing to do: all but one of
/// its tags go to them, and stay there. Where the kernel gave that worker one
/// connection there is nothing to give: with other connections, then.
#[test]
fn connections_with_a_tag_each_leave_a_full_worker() {
    for _ in 0..10 {
        let (moved, later) = a_tag_each([[90, 10, 0], [0; 3], [0; 3], [0; 3]]);
        assert!(moved <= 3 && later == moved, "{moved}, {later}");
        if moved > 0 {
            return;
        }
    }
    panic!("nothing moved in ten tries");
}

/// Scripts that run alone, one at a time whatever their keys, are as those
/// of one tag: with `lua-parallel-scripts no` every one, and otherwise one
/// whose keys have no tag and that does not keep to them.
#[test]
fn connections_of_scripts_that_run_alone_move() {
    let server = Server::start(&["--lua-parallel-scripts", "no"]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let conns = (0..8).map(|_| server.conn()).collect();
    let (_conns, ran) = until(conns, &sha, 0, || admin.moved() >= 5);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran);
    }

    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(
        &mut admin,
        &format!("local k = KEYS[1] .. '' {APPENDS}").replace("'RPUSH', KEYS[1]", "'RPUSH', k"),
    );
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    let mut ran = 0;
    while admin.moved() < 5 {
        assert!(ran < 60_000, "not after {ran} scripts of each connection");
        let threads: Vec<_> = conns
            .into_iter()
            .enumerate()
            .map(|(i, mut c)| {
                let sha = sha.clone();
                std::thread::spawn(move || {
                    c.run_scripts(&sha, &format!("untagged:{i}"), ran, 1000);
                    c
                })
            })
            .collect();
        conns = threads.into_iter().map(|t| t.join().unwrap()).collect();
        ran += 1000;
    }
    assert_eq!(admin.info("scripts_run_beside_others"), 0);
    for i in 0..8 {
        whole(&mut admin, &format!("untagged:{i}"), ran);
    }
}

/// On, as it is unless it is set. Off, no connection moves; on, they do; and
/// off again, they go back to where they were.
#[test]
fn the_setting_turns_it_on_and_off() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let get = |c: &mut Conn| c.cmd(&["CONFIG", "GET", "lua-connection-affinity"]);
    let shown = |value: &str| {
        V::Arr(vec![
            V::Str("lua-connection-affinity".into()),
            V::Str(value.into()),
        ])
    };
    let set = |c: &mut Conn, value| c.cmd(&["CONFIG", "SET", "lua-connection-affinity", value]);
    assert_eq!(get(&mut admin), shown("yes"));
    assert_eq!(set(&mut admin, "no").s(), "OK");
    assert_eq!(get(&mut admin), shown("no"));
    let conns = (0..8).map(|_| server.conn()).collect();
    let conns = together(conns, &sha, "q", 0, 1000);
    assert_eq!(admin.moved(), 0);
    assert!(matches!(set(&mut admin, "maybe"), V::Err(_)));
    assert_eq!(set(&mut admin, "yes").s(), "OK");
    assert_eq!(get(&mut admin), shown("yes"));
    let (conns, ran) = until(conns, &sha, 1000, || admin.moved() >= 5);
    let conns = together(conns, &sha, "q", ran, 1000);
    let gathered = admin.moved();
    assert_eq!(set(&mut admin, "no").s(), "OK");
    let (conns, ran) = until(conns, &sha, ran + 1000, || admin.moved() == 2 * gathered);
    together(conns, &sha, "q", ran, 1000);
    assert_eq!(admin.moved(), 2 * gathered);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran + 1000);
    }
    admin.cmd(&["CONFIG", "RESETSTAT"]);
    assert_eq!(admin.moved(), 0);
}

/// However the workers' work changes, a connection moves to a home once in
/// ten seconds at most, and back once.
#[test]
fn the_moves_of_a_connection_are_bounded() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    let mut ran = 0;
    for round in 0..30 {
        // Room everywhere; and then a home that its requests fill.
        let does = if round % 2 == 0 { [0; 3] } else { [50, 50, 0] };
        server.costs(1000, &[does; 4]);
        conns = together(conns, &sha, "q", ran, 1000);
        ran += 1000;
    }
    // A tenth of a second a look, a look in 64 scripts at most.
    let seconds = (8 * ran / 64 / 10) as i64;
    let moved = admin.moved();
    assert!(moved >= 10, "{moved}");
    assert!(
        moved <= 8 * 2 * (seconds / 10 + 1),
        "{moved} in {seconds} s"
    );
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran);
    }
}

/// What `CLIENT LIST` says of a connection goes on where it was: its age, and
/// what it has sent and been sent. And what is done to a client by its user,
/// its idle time or its output is done to one that has moved.
#[test]
fn a_connection_that_moved_is_still_the_same_client() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    for user in ["gone", "narrowed"] {
        admin.cmd(&["ACL", "SETUSER", user, "on", ">pw", "~*", "+@all"]);
    }
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    for (i, c) in conns.iter_mut().enumerate() {
        let user = if i % 2 == 0 { "gone" } else { "narrowed" };
        c.cmd(&["AUTH", user, "pw"]);
        c.cmd(&["CLIENT", "NO-EVICT", "ON"]);
        c.cmd(&["CLIENT", "NO-TOUCH", "ON"]);
    }
    std::thread::sleep(Duration::from_millis(1100));
    let (mut conns, _) = until(conns, &sha, 0, || admin.moved() >= 5);
    for c in &mut conns {
        let info = c.cmd(&["CLIENT", "INFO"]).s().to_string();
        let field = |name: &str| {
            let at = info.find(&format!(" {name}=")).expect(name) + name.len() + 2;
            info[at..].split(' ').next().unwrap().to_string()
        };
        let number = |name: &str| field(name).parse::<u64>().unwrap();
        assert!(number("age") >= 1, "{info}");
        // Each script, and the command it ran.
        assert!(number("tot-cmds") >= 2000, "{info}");
        assert!(number("tot-net-in") > 1000 * 60, "{info}");
        assert!(number("tot-net-out") > 1000 * 4, "{info}");
        assert!(field("flags").contains('e'), "{info}");
        assert!(field("flags").contains('T'), "{info}");
    }
    // A request in two halves.
    let request = Conn::request(&["EVALSHA", &sha, "1", "{q}:half", "0"]);
    let (first, rest) = request.split_at(request.len() / 2);
    for (i, c) in conns.iter_mut().enumerate() {
        c.writer.write_all(first).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        c.writer.write_all(rest).unwrap();
        assert_eq!(c.read(), V::Str("0".into()), "connection {i}");
    }
    // One user may write no more, the other is no more.
    admin.cmd(&["ACL", "SETUSER", "narrowed", "-evalsha"]);
    admin.cmd(&["ACL", "DELUSER", "gone"]);
    for (i, c) in conns.iter_mut().enumerate() {
        c.send(&["EVALSHA", &sha, "1", "{q}:after", "0"]);
        if i % 2 == 0 {
            assert!(c.try_read().is_err(), "a deleted user's client was served");
        } else {
            assert!(c.read().s().starts_with("NOPERM"));
        }
    }
    assert_eq!(admin.cmd(&["EXISTS", "{q}:after"]), V::Int(0));
    // Idle for longer than `timeout`: closed.
    admin.cmd(&["CONFIG", "SET", "timeout", "1"]);
    let start = Instant::now();
    assert!(conns[1].try_read().is_err());
    assert!(start.elapsed() < Duration::from_secs(30));
}

/// A reply over `client-output-buffer-limit` ends a connection that moved,
/// as any other.
#[test]
fn the_output_limit_holds_for_a_connection_that_moved() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let conns = (0..8).map(|_| server.conn()).collect();
    let (mut conns, _) = until(conns, &sha, 0, || admin.moved() >= 5);
    let limit = "normal 1000000 0 0";
    admin.cmd(&["CONFIG", "SET", "client-output-buffer-limit", limit]);
    admin.cmd(&["SET", "big", &"x".repeat(3_000_000)]);
    for c in &mut conns {
        c.send(&["GET", "big"]);
        assert!(c.try_read().is_err());
    }
    assert!(admin.info("client_output_buffer_limit_disconnections") >= 8);
}

/// Requests in pieces of any size, many ahead of their replies, on
/// connections that move meanwhile: each is answered once, in order.
#[test]
fn requests_in_pieces_are_answered_in_order_across_moves() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let threads: Vec<_> = (0..8u64)
        .map(|i| {
            let (c, sha) = (server.conn(), sha.clone());
            std::thread::spawn(move || {
                let mut requests = Vec::new();
                for n in 0..3000 {
                    let key = format!("{{q}}:{i}");
                    requests.extend(Conn::request(&["EVALSHA", &sha, "1", &key, &n.to_string()]));
                }
                let Conn { mut reader, writer } = c;
                let writes = std::thread::spawn(move || {
                    let (mut at, mut random) = (0, i + 1);
                    let mut writer = writer;
                    while at < requests.len() {
                        random = random
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        let to = requests.len().min(at + 1 + (random >> 33) as usize % 900);
                        writer.write_all(&requests[at..to]).unwrap();
                        at = to;
                    }
                    writer
                });
                for n in 0..3000 {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    assert_eq!(line.trim_end(), n.to_string());
                }
                writes.join().unwrap();
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    // Most often in the middle of a request, which goes along.
    assert!(admin.moved() >= 5);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), 3000);
    }
}

/// Requests far longer than a read, with more behind them: a connection moves
/// with part of one, here and back, and each is answered whole.
#[test]
fn long_requests_go_along() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, "redis.call('INCR', KEYS[1]) return ARGV[1]");
    let threads: Vec<_> = (0..8usize)
        .map(|i| {
            let (Conn { mut reader, writer }, sha) = (server.conn(), sha.clone());
            let long = move |n: usize| format!("{i}-{n}:").repeat(9000 + n * 7 % 5000);
            std::thread::spawn(move || {
                let writes = std::thread::spawn(move || {
                    let mut writer = writer;
                    for n in 0..1200 {
                        let request =
                            Conn::request(&["EVALSHA", &sha, "1", &format!("{{q}}:{i}"), &long(n)]);
                        writer.write_all(&request).unwrap();
                    }
                    writer
                });
                for n in 0..1200 {
                    let expected = long(n);
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    assert_eq!(line, format!("${}\r\n", expected.len()));
                    let mut reply = vec![0; expected.len() + 2];
                    reader.read_exact(&mut reply).unwrap();
                    assert!(reply[..expected.len()] == *expected.as_bytes(), "{i}: {n}");
                }
                writes.join().unwrap()
            })
        })
        .collect();
    while admin.moved() < 5 {
        if threads.iter().all(|t| t.is_finished()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    server.costs(1000, &[[30, 5, 65]; 4]);
    let conns: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert!(admin.moved() >= 5, "{}", admin.moved());
    drop(conns);
    for i in 0..8 {
        assert_eq!(admin.cmd(&["GET", &format!("{{q}}:{i}")]).s(), "1200");
    }
}

/// A connection that is to move while a large value of its is arriving, or has
/// arrived and its request has not ended, keeps it: the value is what was sent.
#[test]
fn a_large_value_that_arrives_when_its_connection_is_to_move_is_kept() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let threads: Vec<_> = (0..8usize)
        .map(|i| {
            let (mut c, sha) = (server.conn(), sha.clone());
            std::thread::spawn(move || {
                let key = format!("{{q}}:{i}");
                for round in 0..30 {
                    let value = format!("{i}-{round}:").repeat(250_000);
                    let mut requests = Vec::new();
                    for n in 0..20 {
                        let n = (round * 20 + n).to_string();
                        requests.extend(Conn::request(&["EVALSHA", &sha, "1", &key, &n]));
                    }
                    requests.extend(Conn::request(&["SET", &format!("{key}:v"), &value]));
                    // With the scripts, the value's beginning; the rest of it;
                    // the end of the request.
                    let (first, end) = (requests.len() - value.len() + 500, requests.len() - 2);
                    for piece in [&requests[..first], &requests[first..end], &requests[end..]] {
                        c.writer.write_all(piece).unwrap();
                        std::thread::sleep(Duration::from_millis(3));
                    }
                    for n in 0..20 {
                        assert_eq!(c.read().s(), (round * 20 + n).to_string());
                    }
                    assert_eq!(c.read().s(), "OK");
                    assert!(
                        c.cmd(&["GET", &format!("{key}:v")]).s() == value,
                        "{i}: {round}"
                    );
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), 600);
    }
}

/// Other work that comes to take every worker, a tag's home among them: the
/// tag gives its home up, and its connections go back to where they were.
#[test]
fn a_tags_connections_go_back_when_other_work_takes_every_worker() {
    let server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let conns = (0..8).map(|_| server.conn()).collect();
    let (conns, ran) = until(conns, &sha, 0, || admin.moved() >= 5);
    let conns = together(conns, &sha, "q", ran, 1000);
    let gathered = admin.moved();
    server.costs(1000, &[[30, 5, 65]; 4]);
    let (conns, ran) = until(conns, &sha, ran + 1000, || admin.moved() == 2 * gathered);
    // As long as it does, they stay there.
    together(conns, &sha, "q", ran, 2000);
    assert_eq!(admin.moved(), 2 * gathered);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran + 2000);
    }
}

/// Connections that move while others are killed or leave with scripts
/// under way: the ones left get every reply, in order; nobody stays counted
/// who has gone, and `maxclients` holds as many places as before.
#[test]
fn moves_beside_kills_and_departures() {
    let server = Server::start(&["--maxclients", "200"]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let stop = Arc::new(AtomicBool::new(false));
    let churn: Vec<_> = (0..4)
        .map(|t| {
            let (port, sha, stop) = (server.port, sha.clone(), Arc::clone(&stop));
            std::thread::spawn(move || {
                let mut killer = Conn::connect(port);
                let mut round = 0;
                while !stop.load(Ordering::Relaxed) {
                    round += 1;
                    let mut c = Conn::connect(port);
                    let id = c.cmd(&["CLIENT", "ID"]).i().to_string();
                    let request =
                        Conn::request(&["EVALSHA", &sha, "1", &format!("{{c{t}}}:x"), "1"]);
                    // About when it is looked at (64 scripts, twice).
                    let _ = c.writer.write_all(&request.repeat(120 + round % 40));
                    if round % 2 == 0 {
                        c.read();
                        killer.cmd(&["CLIENT", "KILL", "ID", &id]);
                    }
                }
            })
        })
        .collect();
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    for round in 0..4 {
        conns = together(conns, &sha, "q", round * 1000, 1000);
    }
    stop.store(true, Ordering::Relaxed);
    for c in churn {
        c.join().unwrap();
    }
    let (_conns, ran) = until(conns, &sha, 4000, || admin.moved() >= 5);
    for i in 0..8 {
        whole(&mut admin, &format!("{{q}}:{i}"), ran);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while admin.info("connected_clients") != 9 {
        assert!(Instant::now() < deadline, "those that went are counted");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut more: Vec<Conn> = (0..191).map(|_| server.conn()).collect();
    for c in &mut more {
        assert_eq!(c.cmd(&["PING"]).s(), "PONG");
    }
    let refused = server.conn().try_read().expect("told why");
    assert!(refused.s().contains("max number of clients"), "{refused:?}");
}

/// Every write answered while connections move is in the AOF: the server is
/// killed with scripts under way, and started again.
#[test]
fn what_was_answered_is_in_the_aof() {
    let mut server = Server::start(&["--appendonly", "yes", "--appendfsync", "always"]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let writers: Vec<_> = (0..8)
        .map(|i| {
            let (mut c, sha) = (server.conn(), sha.clone());
            std::thread::spawn(move || {
                let key = format!("{{q}}:{i}");
                let mut answered = 0;
                loop {
                    let n = answered.to_string();
                    let request = Conn::request(&["EVALSHA", &sha, "1", &key, &n]);
                    if c.writer.write_all(&request).is_err() || c.try_read().is_err() {
                        return answered;
                    }
                    answered += 1;
                }
            })
        })
        .collect();
    let deadline = Instant::now() + Duration::from_secs(30);
    while admin.moved() == 0 {
        assert!(Instant::now() < deadline, "none moved");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(500));
    let _ = server.child.kill();
    let _ = server.child.wait();
    let answered: Vec<usize> = writers.into_iter().map(|w| w.join().unwrap()).collect();
    let (child, port, _) =
        restart_verified(|port| spawn(&server.dir, port, &server.args), server.port);
    server.child = child;
    server.port = port;
    let mut c = server.conn();
    for (i, answered) in answered.iter().enumerate() {
        let key = format!("{{q}}:{i}");
        let kept = c.cmd(&["LLEN", &key]).i() as usize;
        assert!(
            kept == *answered || kept == answered + 1,
            "{key}: {kept} of {answered}"
        );
        whole(&mut c, &key, kept);
    }
}

/// `SHUTDOWN` with connections that have moved, busy.
#[test]
fn a_shutdown_ends_a_server_whose_connections_moved() {
    let mut server = Server::start(&[]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    let conns = (0..8).map(|_| server.conn()).collect();
    let (_conns, _) = until(conns, &sha, 0, || admin.moved() >= 5);
    admin.send(&["SHUTDOWN", "NOSAVE"]);
    ended(&mut server);
}

fn ended(server: &mut Server) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while server.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the server is still running");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `SHUTDOWN` while connections are between two workers, each for longer
/// than the shutdown takes: it ends the server, and saves what they had been
/// answered.
#[test]
fn a_shutdown_that_begins_during_a_move_ends_the_server() {
    let mut server = Server::start(&["@env:KIVIDB_TEST_MOVE_MS=60000"]);
    let mut admin = server.conn();
    let sha = load(&mut admin, APPENDS);
    // One after another: with the second the tag has a home, and those after
    // it that are of other workers leave, and are answered nothing more.
    let mut answered = Vec::new();
    let mut conns: Vec<Conn> = (0..8).map(|_| server.conn()).collect();
    for (i, c) in conns.iter_mut().enumerate() {
        let wait = Duration::from_secs(2);
        c.writer.set_read_timeout(Some(wait)).unwrap();
        let mut n = 0;
        let left = admin.moved();
        while n < 1000 {
            c.send(&["EVALSHA", &sha, "1", &format!("{{q}}:{i}"), &n.to_string()]);
            match c.try_read() {
                Ok(reply) => assert_eq!(reply, V::Str(n.to_string())),
                // Gone, or the machine is slow.
                Err(_) if admin.moved() > left => break,
                Err(e) => panic!("connection {i} is still there, and not answered: {e}"),
            }
            n += 1;
        }
        answered.push(n);
    }
    assert!(admin.moved() >= 3, "{}", admin.moved());
    admin.send(&["SHUTDOWN", "SAVE"]);
    ended(&mut server);
    let (child, port, _) =
        restart_verified(|port| spawn(&server.dir, port, &server.args), server.port);
    server.child = child;
    server.port = port;
    let mut c = server.conn();
    for (i, answered) in answered.iter().enumerate() {
        whole(&mut c, &format!("{{q}}:{i}"), *answered);
    }
}
