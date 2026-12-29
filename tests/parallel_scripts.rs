#![allow(clippy::disallowed_methods)]
// tests/parallel_scripts.rs
//
// `lua-parallel-scripts`: scripts whose KEYS share a hash tag, run beside
// each other under their tags' locks (`src/tag_locks.rs`). Real `kividb`
// processes: the setting is the whole process's, and so is the set of
// scripts a server has seen to be quick.
#![cfg(feature = "lua")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{restart_verified, start_verified, start_verified_cluster};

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
    fn ok(&self) -> bool {
        matches!(self, V::Str(s) if s == "OK")
    }
    fn is_err(&self) -> bool {
        matches!(self, V::Err(_))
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
        self.send(args);
        self.read()
    }

    /// `args` sent, its reply not read.
    fn send(&mut self, args: &[&str]) {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
    }

    /// [`Conn::cmd`], failing the test with `what` unless the reply starts
    /// to come within `within`.
    fn cmd_within(&mut self, args: &[&str], within: Duration, what: &str) -> V {
        self.writer.set_read_timeout(Some(within)).unwrap();
        self.send(args);
        if let Err(e) = self.reader.fill_buf() {
            panic!("{what}: no reply to {:?} within {within:?}: {e}", args[0]);
        }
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
}

struct Server {
    port: u16,
    child: Child,
    dir: PathBuf,
    args: Vec<String>,
}

/// What `extra` may hold besides the server's arguments: `@env:NAME=VALUE`
/// starts the server with that variable set. `LOOK`: a queued script's
/// connection looks for its reply whatever the CPUs of the machine;
/// `TINY_RUNS`: a run of queued scripts ends after each one, nearly always
/// with scripts left (`lua_vm_blocking`, debug builds).
const LOOK: &str = "@env:KIVIDB_TEST_LOOK=1";
const TINY_RUNS: &str = "@env:KIVIDB_TEST_RUN_FOR_US=1";

/// `kividb` on `port`, in `dir`.
fn spawn(dir: &std::path::Path, port: u16, extra: &[String]) -> Child {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("server.log"))
        .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kividb"));
    for var in extra.iter().filter_map(|a| a.strip_prefix("@env:")) {
        let (name, value) = var.split_once('=').expect("@env:NAME=VALUE");
        command.env(name, value);
    }
    let extra: Vec<&String> = extra.iter().filter(|a| !a.starts_with("@env:")).collect();
    command
        .current_dir(dir)
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--threads",
            "4",
            "--update-check",
            "no",
        ])
        .args(
            (!extra.iter().any(|a| a.as_str() == "--io-model"))
                .then_some(["--io-model", "tokio"])
                .into_iter()
                .flatten(),
        )
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("could not start kividb")
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        // Verified to be the process started: see tests/common/mod.rs.
        let (child, port) = start_verified(|port| spawn(&dir, port, &args));
        let server = Server {
            port,
            child,
            dir,
            args,
        };
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    /// [`Server::start`] with `cluster-enabled yes`, on a port whose bus port
    /// is free too.
    fn start_cluster(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let mut args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        args.extend(["--cluster-enabled".to_string(), "yes".to_string()]);
        let (child, port) = start_verified_cluster(|port| spawn(&dir, port, &args));
        let server = Server {
            port,
            child,
            dir,
            args,
        };
        assert_eq!(server.conn().cmd(&["PING"]).s(), "PONG");
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// Killed, with no chance to save or expire anything more, and started
    /// again on the same port and directory: what it holds is what its AOF
    /// replays to.
    fn kill_and_restart(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // On the same port if it is still free, and on another if a test of
        // another process has taken it in the gap (the data directory is what
        // matters): `self.port` is the one it is on.
        let (child, port, _) =
            restart_verified(|port| spawn(&self.dir, port, &self.args), self.port);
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

    fn aof(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("appendonly.aof")).unwrap_or_default()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const READS_A_KEY: &str = "return redis.call('GET', ARGV[1])";

/// On unless switched off: a server started with nothing said holds a tagged
/// script to its tag.
#[test]
fn it_is_on_unless_switched_off() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "lua-parallel-scripts"]),
        V::Arr(vec![
            V::Str("lua-parallel-scripts".into()),
            V::Str("yes".into())
        ])
    );
    assert!(c.cmd(&["SET", "elsewhere", "v"]).ok());
    let refused = c.cmd(&["EVAL", READS_A_KEY, "1", "{q}:a", "elsewhere"]);
    assert!(refused.is_err(), "{refused:?}");
}

/// Switched off, a script may touch any key, as it always could.
#[test]
fn switched_off_a_script_may_touch_any_key() {
    let server = Server::start(&["--lua-parallel-scripts", "false"]);
    let mut c = server.conn();
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "lua-parallel-scripts"]),
        V::Arr(vec![
            V::Str("lua-parallel-scripts".into()),
            V::Str("no".into())
        ])
    );
    assert!(c.cmd(&["SET", "elsewhere", "v"]).ok());
    for _ in 0..5 {
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "1", "{q}:a", "elsewhere"]),
            V::Str("v".into())
        );
    }
}

/// On, a script whose keys share a hash tag is held to that tag — from its
/// first run, and every time after, so that it never works until the day it
/// is run another way. A script with other keys may touch what it likes.
#[test]
fn a_tagged_script_is_held_to_its_tag() {
    let server = Server::start(&["--lua-parallel-scripts", "true"]);
    let mut c = server.conn();
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "lua-parallel-scripts"]),
        V::Arr(vec![
            V::Str("lua-parallel-scripts".into()),
            V::Str("yes".into())
        ])
    );
    assert!(c.cmd(&["SET", "elsewhere", "v"]).ok());
    assert!(c.cmd(&["SET", "{q}:b", "mine"]).ok());
    assert!(c.cmd(&["SET", "{r}:b", "theirs"]).ok());

    // Many times: the first runs and the later ones take different roads.
    for run in 0..8 {
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "1", "{q}:a", "{q}:b"]),
            V::Str("mine".into()),
            "run {run}"
        );
        for outside in ["elsewhere", "{r}:b"] {
            let refused = c.cmd(&["EVAL", READS_A_KEY, "1", "{q}:a", outside]);
            assert!(
                refused.is_err(),
                "run {run}: {outside} was read: {refused:?}"
            );
            assert!(
                refused.s().contains("outside the hash tag 'q'"),
                "run {run}: {refused:?}"
            );
        }
        // No keys, an untagged key: not held to anything.
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "0", "elsewhere"]),
            V::Str("v".into())
        );
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "1", "plain", "{r}:b"]),
            V::Str("theirs".into())
        );
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "2", "{q}:a", "plain", "elsewhere"]),
            V::Str("v".into())
        );
        // Keys of two tags: held to both (#871).
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "2", "{r}:a", "{q}:a", "{q}:b"]),
            V::Str("mine".into()),
            "run {run}"
        );
        assert_eq!(
            c.cmd(&["EVAL", READS_A_KEY, "2", "{r}:a", "{q}:a", "{r}:b"]),
            V::Str("theirs".into()),
            "run {run}"
        );
        for outside in ["elsewhere", "{s}:b"] {
            let refused = c.cmd(&["EVAL", READS_A_KEY, "2", "{r}:a", "{q}:a", outside]);
            assert!(
                refused.is_err()
                    && refused
                        .s()
                        .contains("outside the hash tags 'r', 'q' of its KEYS"),
                "run {run}: {outside}: {refused:?}"
            );
        }
    }

    // Nor may it look at keys it does not name.
    let refused = c.cmd(&["EVAL", "return redis.call('DBSIZE')", "1", "{q}:a"]);
    assert!(refused.is_err(), "{refused:?}");
    assert!(
        refused.s().contains("looks at keys it does not name"),
        "{refused:?}"
    );
    // A client may, and a script with no tag.
    assert!(matches!(c.cmd(&["DBSIZE"]), V::Int(3)));
    assert!(matches!(
        c.cmd(&["EVAL", "return redis.call('DBSIZE')", "0"]),
        V::Int(3)
    ));

    // Inside a transaction too.
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(
        c.cmd(&["EVAL", READS_A_KEY, "1", "{q}:a", "elsewhere"]).s(),
        "QUEUED"
    );
    let V::Arr(replies) = c.cmd(&["EXEC"]) else {
        panic!("EXEC did not answer with an array")
    };
    assert!(
        replies[0].s().contains("outside the hash tag 'q'"),
        "{replies:?}"
    );

    // Switched off, it may again.
    assert!(c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "no"]).ok());
    assert_eq!(
        c.cmd(&["EVAL", READS_A_KEY, "1", "{q}:a", "elsewhere"]),
        V::Str("v".into())
    );
}

/// Counts to ARGV[1], writes KEYS[1]. Quick or slow as it is asked to be.
const COUNTS: &str = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
                      redis.call('SET', KEYS[1], ARGV[2]) return n";

/// A script that is busy on one tag does not hold up a script on another,
/// nor a client's command on another; a client's command on its own tag
/// waits for it, and sees what it wrote.
#[test]
fn scripts_on_two_tags_run_at_once_and_a_command_waits_for_its_own() {
    let server = Server::start(&["--lua-parallel-scripts", "true"]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", COUNTS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    assert!(c.cmd(&["SET", "{a}:k", "before"]).ok());
    assert!(c.cmd(&["SET", "{b}:k", "before"]).ok());
    // What the reads below read: a key of the other tag that nothing writes,
    // so that they all read the same whichever comes first.
    assert!(c.cmd(&["SET", "{b}:still", "still"]).ok());
    // Seen to be quick, on both tags, so that it is run beside others.
    for _ in 0..4 {
        assert_eq!(
            c.cmd(&["EVALSHA", &sha, "1", "{a}:k", "1", "before"]),
            V::Int(1)
        );
        assert_eq!(
            c.cmd(&["EVALSHA", &sha, "1", "{b}:k", "1", "before"]),
            V::Int(1)
        );
    }

    // How many steps make the slow script last about a second here. A fixed
    // count did on some machines and not others: a fast CI runner finished
    // 60 million in 325 ms, too soon to tell waiting from not waiting, and
    // the guard below failed the test (#50). It is measured with a copy of
    // the script under another digest, on a tag of its own: a script the
    // server has seen to be slow runs alone from then on, and the one timed
    // here must not be the one the test needs run beside others.
    let steps = {
        const MEASURE: u64 = 5_000_000;
        let copy = format!("{COUNTS} -- timed once to size the slow run");
        let timed = Instant::now();
        let reply = c.cmd(&["EVAL", &copy, "1", "{c}:k", &MEASURE.to_string(), "x"]);
        assert_eq!(reply, V::Int(MEASURE as i64));
        let per_step = timed.elapsed().as_secs_f64() / MEASURE as f64;
        // Never fewer than the 60 million this used to run.
        ((1.0 / per_step) as u64).clamp(60_000_000, 2_000_000_000)
    };

    let port = server.port;
    let started = Instant::now();
    let slow_sha = sha.clone();
    let slow_steps = steps.to_string();
    let slow = std::thread::spawn(move || {
        let mut c = Conn::connect(port);
        let reply = c.cmd(&["EVALSHA", &slow_sha, "1", "{a}:k", &slow_steps, "after"]);
        (reply, started.elapsed())
    });
    std::thread::sleep(Duration::from_millis(100));

    let probe = |args: Vec<String>| {
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let reply = c.cmd(&args);
            (reply, started.elapsed())
        })
    };
    let words = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    // Several connections for each thing that must not wait: the slow script
    // is run by the thread its connection is on, and a connection that
    // lands on that same thread waits for the thread, whatever its key. One
    // of several that is answered early shows that the key did not wait.
    let several = |args: Vec<String>| (0..6).map(|_| probe(args.clone())).collect::<Vec<_>>();
    let other_script = several(words(&["EVALSHA", &sha, "1", "{b}:k", "1", "other"]));
    let other_read = several(words(&["GET", "{b}:still"]));
    let untagged = several(words(&["SET", "plain", "v"]));
    let same_tag = probe(words(&["GET", "{a}:k"]));
    let earliest = |probes: Vec<std::thread::JoinHandle<(V, Duration)>>| {
        let done: Vec<(V, Duration)> = probes.into_iter().map(|p| p.join().unwrap()).collect();
        let reply = done[0].0.clone();
        assert!(done.iter().all(|(r, _)| *r == reply), "{done:?}");
        (reply, done.iter().map(|(_, at)| *at).min().unwrap())
    };

    let (slow_reply, slow_done) = slow.join().unwrap();
    assert_eq!(slow_reply, V::Int(steps as i64));
    assert!(
        slow_done > Duration::from_millis(400),
        "the slow script took only {slow_done:?} for {steps} steps, sized to take about a \
         second: the test proves nothing on this machine"
    );

    let margin = Duration::from_millis(100);
    let (reply, done) = earliest(other_script);
    assert_eq!(reply, V::Int(1));
    assert!(
        done + margin < slow_done,
        "a script on another tag waited: {done:?} of {slow_done:?}"
    );
    let (reply, done) = earliest(other_read);
    assert!(matches!(reply, V::Str(_)), "{reply:?}");
    assert!(
        done + margin < slow_done,
        "a read on another tag waited: {done:?} of {slow_done:?}"
    );
    let (reply, done) = earliest(untagged);
    assert!(reply.ok());
    assert!(
        done + margin < slow_done,
        "a key with no tag waited: {done:?} of {slow_done:?}"
    );

    // Its own tag: not before the script was done, and with what it wrote.
    let (reply, done) = same_tag.join().unwrap();
    assert_eq!(reply, V::Str("after".into()));
    assert!(
        done + Duration::from_millis(20) >= slow_done,
        "a read of the script's own tag did not wait: {done:?} of {slow_done:?}"
    );
}

// ── SORT patterns in a script held to a tag (#415 review) ────────────────────

impl Conn {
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

    /// What `key` holds, as clients see it: a hash's fields, sorted, each
    /// with its value and whether it has a time to live (1) or none (-1); a
    /// list's elements; or the type.
    fn state(&mut self, key: &str) -> String {
        match self.cmd(&["TYPE", key]).s() {
            "hash" => {
                let V::Arr(all) = self.cmd(&["HGETALL", key]) else {
                    panic!("HGETALL {key} did not answer with an array")
                };
                let mut fields: Vec<(String, String, i64)> = all
                    .chunks(2)
                    .map(|pair| {
                        let field = pair[0].s().to_string();
                        let ttl = match self.cmd(&["HPTTL", key, "FIELDS", "1", &field]) {
                            V::Arr(ttls) => match ttls[..] {
                                [V::Int(ttl)] => ttl.signum(),
                                _ => panic!("HPTTL {key} {field}: {ttls:?}"),
                            },
                            other => panic!("HPTTL {key} {field}: {other:?}"),
                        };
                        (field, pair[1].s().to_string(), ttl)
                    })
                    .collect();
                fields.sort();
                format!("hash {fields:?}")
            }
            "list" => format!("list {:?}", self.cmd(&["LRANGE", key, "0", "-1"])),
            other => other.to_string(),
        }
    }
}

fn wait_until(what: &str, secs: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

/// The replica has applied everything its master has sent.
fn wait_caught_up(master: &mut Conn, replica: &mut Conn) {
    wait_until("the replica to catch up", 60, || {
        let offset = master.info("replication", "master_repl_offset");
        replica.info("replication", "slave_repl_offset") == offset
            && master.info("replication", "master_repl_offset") == offset
    });
}

/// Runs its `ARGV` as one command, with `KEYS[1]` as the key it names.
const CALLS_ARGV: &str = "return redis.call(unpack(ARGV))";

/// A script held to the tag `q` may not `SORT` or `SORT_RO` by a pattern
/// that can name keys outside `q`: such a key is one it holds no lock of,
/// and a field of it past its time would be removed by the `SORT` with a
/// client's write to it able to fall between the removal and its `HDEL`
/// (the command gate a `SORT` takes alone is already the script's). It is
/// refused before anything is read: nothing is removed, nothing sent. A
/// pattern that keeps to the tag, or names no key, is let through, as is the
/// same `SORT` from a client or with the setting off. The replica and a
/// replay of the AOF end as the master does.
#[test]
fn a_tagged_script_may_not_sort_by_a_pattern_outside_its_tag() {
    let mut master = Server::start(&[
        "--lua-parallel-scripts",
        "true",
        "--aof",
        "--appendfsync",
        "always",
        "--enable-debug-command",
        "yes",
    ]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_until("the replica's link to come up", 30, || {
        r.info("replication", "master_link_status") == "up"
    });

    // Each write finds its field itself: the master's sweep held off.
    assert!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]).ok());
    assert_eq!(m.cmd(&["RPUSH", "{q}:ids", "1", "2", "3"]), V::Int(3));
    let hashes = [
        "obj:1",
        "obj:2",
        "obj:3",
        "{q}:obj:1",
        "{q}:obj:2",
        "{q}:obj:3",
    ];
    for key in hashes {
        let w = &key[key.len() - 1..];
        assert_eq!(m.cmd(&["HSET", key, "w", w, "keep", "1"]), V::Int(2));
    }
    assert!(m.cmd(&["SET", "w_1", "1"]).ok());
    for key in ["obj:2", "{q}:obj:2"] {
        assert_eq!(
            m.cmd(&["HPEXPIRE", key, "100", "FIELDS", "1", "w"]),
            V::Arr(vec![V::Int(1)])
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    fn script<'a>(args: &[&'a str]) -> Vec<&'a str> {
        let mut eval = vec!["EVAL", CALLS_ARGV, "1", "{q}:ids"];
        eval.extend_from_slice(args);
        eval
    }

    // Refused, every run: the first runs and the later ones (seen to be
    // quick, beside others) take different roads.
    let offset = m.info("replication", "master_repl_offset");
    let aof = master.aof().len();
    let refused: &[(&[&str], &str, &str)] = &[
        (&["SORT", "{q}:ids", "BY", "obj:*->w"], "sort", "obj:*->w"),
        (&["SORT", "{q}:ids", "GET", "obj:*->w"], "sort", "obj:*->w"),
        (
            &[
                "SORT", "{q}:ids", "BY", "nosort", "GET", "#", "GET", "obj:*->w", "STORE",
                "{q}:dst",
            ],
            "sort",
            "obj:*->w",
        ),
        (
            &["SORT_RO", "{q}:ids", "BY", "obj:*->w"],
            "sort_ro",
            "obj:*->w",
        ),
        (
            &["SORT_RO", "{q}:ids", "GET", "#", "GET", "obj:*->w"],
            "sort_ro",
            "obj:*->w",
        ),
        // Options and the command in any case.
        (
            &["sort", "{q}:ids", "bY", "obj:*->w", "Get", "#"],
            "sort",
            "obj:*->w",
        ),
        (
            &["sort_ro", "{q}:ids", "limit", "0", "3", "gEt", "obj:*->w"],
            "sort_ro",
            "obj:*->w",
        ),
        // Another tag's hashes, a tag the element would have to close, and
        // keys of strings: all outside `q`.
        (
            &["SORT", "{q}:ids", "BY", "{r}:obj:*->w"],
            "sort",
            "{r}:obj:*->w",
        ),
        (&["SORT", "{q}:ids", "BY", "{q*->w"], "sort", "{q*->w"),
        (&["SORT", "{q}:ids", "BY", "w_*"], "sort", "w_*"),
        (&["SORT_RO", "{q}:ids", "GET", "w_*"], "sort_ro", "w_*"),
    ];
    for run in 0..8 {
        for (args, name, pattern) in refused {
            let reply = m.cmd(&script(args));
            assert!(reply.is_err(), "run {run}: {args:?} ran: {reply:?}");
            let message = reply.s();
            assert!(
                message.contains(&format!(
                    "Script attempted to run '{name}' with the pattern '{pattern}', which looks \
                     at keys it does not name outside the hash tag 'q' of its KEYS"
                )),
                "run {run}: {args:?}: {message}"
            );
        }
        // A read-only script, too.
        let mut eval_ro = script(&["SORT_RO", "{q}:ids", "BY", "obj:*->w"]);
        eval_ro[0] = "EVAL_RO";
        let reply = m.cmd(&eval_ro);
        assert!(
            reply.is_err() && reply.s().contains("outside the hash tag 'q'"),
            "run {run}: {reply:?}"
        );
    }
    // Nothing was removed, nothing sent, nothing stored.
    assert_eq!(m.info("replication", "master_repl_offset"), offset);
    assert_eq!(master.aof().len(), aof);
    assert_eq!(m.cmd(&["EXISTS", "{q}:dst"]), V::Int(0));

    // Let through: no pattern, `#`, a pattern without `*`, patterns kept to
    // `q`. Its own `{q}:obj:2`'s `w` is past its time and goes with them.
    let sorted = |c: &mut Conn, args: &[&str]| match c.cmd(args) {
        V::Arr(items) => items,
        other => panic!("{args:?}: {other:?}"),
    };
    let s = |items: &[&str]| {
        items
            .iter()
            .map(|i| V::Str(i.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sorted(&mut m, &script(&["SORT", "{q}:ids"])),
        s(&["1", "2", "3"])
    );
    assert_eq!(
        sorted(
            &mut m,
            &script(&["SORT_RO", "{q}:ids", "BY", "nosort", "GET", "#"])
        ),
        s(&["1", "2", "3"])
    );
    assert_eq!(
        sorted(
            &mut m,
            &script(&["sort", "{q}:ids", "by", "obj->w", "DESC"])
        ),
        s(&["3", "2", "1"])
    );
    assert_eq!(
        m.cmd(&script(&[
            "SORT",
            "{q}:ids",
            "BY",
            "{q}:obj:*->w",
            "GET",
            "#",
            "GET",
            "{q}:obj:*->w",
            "STORE",
            "{q}:dst",
        ])),
        V::Int(6)
    );
    assert_eq!(
        sorted(
            &mut m,
            &script(&[
                "SORT_RO",
                "{q}:ids",
                "bY",
                "{q}:obj:*->w",
                "gEt",
                "{q}:obj:*->w"
            ])
        ),
        vec![V::Nil, V::Str("1".into()), V::Str("3".into())]
    );

    // From a client, as before: the `SORT` takes `obj:2`'s `w` as gone, and
    // its `HDEL` goes ahead of the write after it.
    assert_eq!(
        sorted(
            &mut m,
            &["SORT", "{q}:ids", "BY", "obj:*->w", "GET", "obj:*->w"]
        ),
        vec![V::Nil, V::Str("1".into()), V::Str("3".into())]
    );
    assert_eq!(
        sorted(&mut m, &["SORT_RO", "{q}:ids", "GET", "obj:*->w"]),
        vec![V::Str("1".into()), V::Nil, V::Str("3".into())]
    );
    assert_eq!(m.cmd(&["HINCRBY", "obj:2", "w", "5"]), V::Int(5));

    // And with the setting off, from a script as from a client.
    assert!(m.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "no"]).ok());
    assert_eq!(
        sorted(
            &mut m,
            &script(&["SORT", "{q}:ids", "BY", "obj:*->w", "GET", "w_*"])
        ),
        vec![V::Str("1".into()), V::Nil, V::Nil]
    );
    assert!(
        m.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
            .ok()
    );
    assert!(m.cmd(&["SET", "last", "1"]).ok());
    assert!(m.cmd(&["DEBUG", "SET-ACTIVE-EXPIRE", "1"]).ok());

    let keys = [
        "obj:1",
        "obj:2",
        "obj:3",
        "{q}:obj:1",
        "{q}:obj:2",
        "{q}:obj:3",
        "{q}:dst",
        "w_1",
    ];
    let before: Vec<String> = keys.iter().map(|key| m.state(key)).collect();
    assert_eq!(before[1], r#"hash [("keep", "1", -1), ("w", "5", -1)]"#);
    assert_eq!(before[4], r#"hash [("keep", "1", -1)]"#);
    assert_eq!(
        before[6],
        format!("list {:?}", V::Arr(s(&["2", "", "1", "1", "3", "3"])))
    );
    wait_caught_up(&mut m, &mut r);
    let on_replica: Vec<String> = keys.iter().map(|key| r.state(key)).collect();
    assert_eq!(on_replica, before, "replica: {keys:?}");

    wait_until("the writes to reach the AOF", 10, || {
        count(&master.aof(), b"$4\r\nlast\r\n") == 1
    });
    master.kill_and_restart();
    let mut m = master.conn();
    let replayed: Vec<String> = keys.iter().map(|key| m.state(key)).collect();
    assert_eq!(replayed, before, "AOF replay: {keys:?}");
}

/// A script that runs beside others may not create the first search index
/// (#570): other commands run meanwhile, and the first index waits until
/// every write already under way is done, which a script holding its keys'
/// order cannot. Once an index exists, nothing has to be waited for, and it
/// may.
#[test]
fn a_script_beside_others_may_not_create_the_first_index() {
    const CREATES: &str = "if ARGV[1] == '' then return redis.call('SET', KEYS[1], 'v') end \
                           return redis.call('FT.CREATE', ARGV[1], 'ON', 'HASH', \
                           'PREFIX', '1', '{q}:', 'SCHEMA', 'f', 'TEXT')";
    let server = Server::start(&["--lua-parallel-scripts", "true"]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", CREATES]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    // Seen to be quick, so that it is run beside others.
    for _ in 0..4 {
        assert!(c.cmd(&["EVALSHA", &sha, "1", "{q}:k", ""]).ok());
    }
    let refused = c.cmd(&["EVALSHA", &sha, "1", "{q}:k", "first"]);
    assert!(
        refused.is_err() && refused.s().contains("first search index"),
        "{refused:?}"
    );
    assert_eq!(
        c.cmd(&["FT._LIST"]),
        V::Arr(Vec::new()),
        "an index was made"
    );

    assert!(c.cmd(&["FT.CREATE", "outside", "SCHEMA", "f", "TEXT"]).ok());
    let second = c.cmd(&["EVALSHA", &sha, "1", "{q}:k", "second"]);
    assert!(second.ok(), "{second:?}");
}

// ── INFO: how scripts were run (#871) ───────────────────────────────────────

/// The `scripts_*` counts of `INFO stats`.
fn script_counts(c: &mut Conn) -> std::collections::BTreeMap<String, u64> {
    c.cmd(&["INFO", "stats"])
        .s()
        .lines()
        .filter(|line| line.starts_with("scripts_"))
        .map(|line| {
            let (name, n) = line.trim().split_once(':').unwrap();
            (name.to_string(), n.parse().unwrap())
        })
        .collect()
}

/// The counts that `run` moved, and by how much.
fn moved(c: &mut Conn, run: impl FnOnce(&mut Conn)) -> Vec<(String, u64)> {
    let before = script_counts(c);
    run(c);
    let after = script_counts(c);
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    after
        .into_iter()
        .filter_map(|(name, n)| {
            let was = before[&name];
            assert!(n >= was, "{name} went down");
            (n > was).then(|| (name, n - was))
        })
        .collect()
}

fn one(names: &[&str]) -> Vec<(String, u64)> {
    let mut all: Vec<(String, u64)> = names.iter().map(|n| (n.to_string(), 1)).collect();
    all.sort();
    all
}

/// `INFO stats` says how scripts were run: beside others, or alone and why,
/// and which were handed to the script-runner thread or offloaded to the
/// blocking pool. Each count moves in the case it names, and in no other;
/// a command that is not a script moves none; `CONFIG RESETSTAT` sets them
/// all to 0.
#[test]
fn info_counts_how_scripts_were_run() {
    let server = Server::start(&["--lua-parallel-scripts", "true"]);
    let mut c = server.conn();
    let counts = script_counts(&mut c);
    assert_eq!(
        counts.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "scripts_alone_runs",
            "scripts_connections_moved",
            "scripts_handed_to_runner",
            "scripts_in_alone_runs",
            "scripts_offloaded_to_pool",
            "scripts_run_alone_function",
            "scripts_run_alone_in_transaction",
            "scripts_run_alone_no_keys",
            "scripts_run_alone_no_tag",
            "scripts_run_alone_not_quick",
            "scripts_run_alone_parallel_off",
            "scripts_run_beside_others",
            "scripts_run_by_turn_holder",
        ]
    );
    assert!(counts.values().all(|n| *n == 0), "{counts:?}");
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", READS_A_KEY]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    // Not scripts.
    assert_eq!(
        moved(&mut c, |c| {
            assert!(c.cmd(&["SET", "{q}:a", "v"]).ok());
            assert!(c.cmd(&["GET", "{q}:a"]).s() == "v");
        }),
        one(&[])
    );

    // Tagged, not yet seen to be quick: alone, on the pool.
    let tagged = |c: &mut Conn| {
        assert_eq!(
            c.cmd(&["EVALSHA", &sha, "1", "{q}:a", "{q}:a"]),
            V::Str("v".into())
        )
    };
    assert_eq!(
        moved(&mut c, tagged),
        one(&["scripts_offloaded_to_pool", "scripts_run_alone_not_quick"])
    );
    // Seen to be quick: beside others, on the connection's own thread.
    let mut runs = 0;
    loop {
        let counted = moved(&mut c, tagged);
        if counted == one(&["scripts_run_beside_others"]) {
            break;
        }
        assert_eq!(
            counted,
            one(&["scripts_offloaded_to_pool", "scripts_run_alone_not_quick"])
        );
        runs += 1;
        assert!(runs < 20, "the script was never run beside others");
    }

    // No keys: alone (its first run on the pool, as every script's).
    let no_keys = |c: &mut Conn| assert_eq!(c.cmd(&["EVAL", "return 7", "0"]), V::Int(7));
    assert_eq!(
        moved(&mut c, no_keys),
        one(&["scripts_offloaded_to_pool", "scripts_run_alone_no_keys"])
    );
    let mut runs = 0;
    // Inline, it runs alone in a run of its own (`command_gate::for_a_run`):
    // the gate closed once, and one script under it.
    while moved(&mut c, no_keys)
        != one(&[
            "scripts_alone_runs",
            "scripts_in_alone_runs",
            "scripts_run_alone_no_keys",
        ])
    {
        runs += 1;
        assert!(runs < 20, "the script was never run inline");
    }
    // A key with no tag, and keys of two tags: alone.
    assert_eq!(
        moved(&mut c, |c| {
            c.cmd(&["EVALSHA", &sha, "1", "plain", "{q}:a"]);
        }),
        one(&[
            "scripts_alone_runs",
            "scripts_in_alone_runs",
            "scripts_run_alone_no_tag"
        ])
    );
    assert_eq!(
        moved(&mut c, |c| {
            c.cmd(&["EVALSHA", &sha, "2", "{q}:a", "{r}:a", "{r}:a"]);
        }),
        one(&["scripts_run_beside_others"])
    );
    // Inside a transaction: alone.
    assert_eq!(
        moved(&mut c, |c| {
            assert!(c.cmd(&["MULTI"]).ok());
            assert_eq!(
                c.cmd(&["EVALSHA", &sha, "1", "{q}:a", "{q}:a"]).s(),
                "QUEUED"
            );
            assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)));
        }),
        one(&["scripts_run_alone_in_transaction"])
    );
    // A function: alone. Loading one is no script run.
    assert_eq!(
        moved(&mut c, |c| {
            let loaded = c.cmd(&[
                "FUNCTION",
                "LOAD",
                "#!lua name=counts\nredis.register_function('f', function(keys, args) \
                 return 1 end)",
            ]);
            assert_eq!(loaded, V::Str("counts".into()));
        }),
        one(&[])
    );
    assert_eq!(
        moved(&mut c, |c| assert_eq!(
            c.cmd(&["FCALL", "f", "1", "{q}:a"]),
            V::Int(1)
        )),
        one(&["scripts_offloaded_to_pool", "scripts_run_alone_function"])
    );
    // Switched off: alone, whatever its keys.
    assert!(c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "no"]).ok());
    assert_eq!(
        moved(&mut c, tagged),
        one(&[
            "scripts_alone_runs",
            "scripts_in_alone_runs",
            "scripts_run_alone_parallel_off"
        ])
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
            .ok()
    );

    // A quick script that comes while another is running is handed to the
    // runner thread: many at once, from several connections, until one is.
    let port = server.port;
    let deadline = Instant::now() + Duration::from_secs(60);
    let before = script_counts(&mut c);
    let mut sent = 0;
    while script_counts(&mut c)["scripts_handed_to_runner"] == 0 {
        assert!(
            Instant::now() < deadline,
            "no script was handed to the runner"
        );
        let clients: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(move || {
                    let mut c = Conn::connect(port);
                    for _ in 0..500 {
                        assert_eq!(c.cmd(&["EVAL", "return 7", "0"]), V::Int(7));
                    }
                })
            })
            .collect();
        for client in clients {
            client.join().unwrap();
        }
        sent += 8 * 500;
    }
    // Each of them counted once, as what it is, and nothing else.
    let after = script_counts(&mut c);
    for (name, n) in &after {
        let was = before[name];
        match name.as_str() {
            "scripts_run_alone_no_keys" => assert_eq!(n - was, sent, "{name}"),
            "scripts_handed_to_runner" => assert!(*n > 0 && n - was <= sent, "{name}"),
            // Those run inline or handed on run in runs, a close of the gate
            // for one or more of them; not those offloaded.
            "scripts_in_alone_runs" => assert!(*n > was && n - was <= sent, "{name}"),
            "scripts_alone_runs" => assert!(
                *n > was
                    && n - was <= after["scripts_in_alone_runs"] - before["scripts_in_alone_runs"],
                "{name}"
            ),
            // A run stretched past the demotion limit on a busy machine is
            // offloaded until it is seen to be quick again.
            "scripts_offloaded_to_pool" => assert!(n - was <= sent, "{name}"),
            _ => assert_eq!(*n, was, "{name}"),
        }
    }

    assert!(c.cmd(&["CONFIG", "RESETSTAT"]).ok());
    let counts = script_counts(&mut c);
    assert!(counts.values().all(|n| *n == 0), "{counts:?}");
}

// ── Scripts of several hash tags (#871) ──────────────────────────────────────

/// Counts to ARGV[1], then writes ARGV[2] to every key of `KEYS`.
const COUNTS_ALL: &str = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
                          for _, key in ipairs(KEYS) do redis.call('SET', key, ARGV[2]) end \
                          return n";

/// A script whose `KEYS` carry two tags runs beside others once it has been
/// seen to be quick (#871): a script or a command on a third tag, or on a key
/// with no tag, does not wait for it; a command on either of its tags does,
/// and sees what it wrote; so does a script on one of them.
#[test]
fn a_script_of_two_tags_runs_beside_others_and_holds_both() {
    let server = Server::start(&["--lua-parallel-scripts", "true"]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", COUNTS_ALL]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    // The probes' scripts are a copy under another digest: the slow run
    // makes its own digest one that is offloaded from then on, and the
    // probes must not be sent to the pool for that.
    let probe_script = format!("{COUNTS_ALL} -- the probes");
    let V::Str(probe_sha) = c.cmd(&["SCRIPT", "LOAD", &probe_script]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    for key in ["{a}:k", "{b}:k", "{c}:k"] {
        assert!(c.cmd(&["SET", key, "before"]).ok());
    }
    assert!(c.cmd(&["SET", "{c}:still", "still"]).ok());
    // Sized to last about a second, as in the test of one tag above, with a
    // copy of the script on a tag of its own.
    let steps = {
        const MEASURE: u64 = 5_000_000;
        let copy = format!("{COUNTS_ALL} -- timed once to size the slow run");
        let timed = Instant::now();
        let reply = c.cmd(&["EVAL", &copy, "1", "{z}:k", &MEASURE.to_string(), "x"]);
        assert_eq!(reply, V::Int(MEASURE as i64));
        let per_step = timed.elapsed().as_secs_f64() / MEASURE as f64;
        ((1.0 / per_step) as u64).clamp(60_000_000, 2_000_000_000)
    };

    // On a busy machine a quick run can be stretched past the demotion limit
    // and the script sent to the pool, where it runs alone and everything
    // waits for it. An attempt in which any script went to the pool, or the
    // machine was too slow to send the waiting commands while the script
    // ran, proves nothing, and is made again.
    let mut attempt = 0;
    loop {
        attempt += 1;
        // Seen to be quick, so that it is run beside others.
        for _ in 0..4 {
            assert_eq!(
                c.cmd(&["EVALSHA", &sha, "2", "{a}:k", "{b}:k", "1", "before"]),
                V::Int(1)
            );
            assert_eq!(
                c.cmd(&["EVALSHA", &probe_sha, "1", "{c}:k", "1", "before"]),
                V::Int(1)
            );
            assert_eq!(
                c.cmd(&["EVALSHA", &probe_sha, "1", "{b}:k2", "1", "before"]),
                V::Int(1)
            );
        }
        let pooled_before = script_counts(&mut c)["scripts_offloaded_to_pool"];

        let port = server.port;
        let started = Instant::now();
        let slow_sha = sha.clone();
        let slow_steps = steps.to_string();
        let slow = std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let reply = c.cmd(&[
                "EVALSHA",
                &slow_sha,
                "2",
                "{a}:k",
                "{b}:k",
                &slow_steps,
                "after",
            ]);
            (reply, started.elapsed())
        });
        std::thread::sleep(Duration::from_millis(100));

        let probe = |args: Vec<String>| {
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                let reply = c.cmd(&args);
                (reply, started.elapsed())
            })
        };
        let words = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        // Several connections for what must not wait: one that lands on the
        // slow script's thread waits for the thread, whatever its key.
        let several = |args: Vec<String>| (0..6).map(|_| probe(args.clone())).collect::<Vec<_>>();
        let earliest = |probes: Vec<std::thread::JoinHandle<(V, Duration)>>| {
            let done: Vec<(V, Duration)> = probes.into_iter().map(|p| p.join().unwrap()).collect();
            let reply = done[0].0.clone();
            assert!(done.iter().all(|(r, _)| *r == reply), "{done:?}");
            (reply, done.iter().map(|(_, at)| *at).min().unwrap())
        };
        let other_script = several(words(&["EVALSHA", &probe_sha, "1", "{c}:k", "1", "other"]));
        let other_read = several(words(&["GET", "{c}:still"]));
        let untagged = several(words(&["SET", "plain", "v"]));
        let other_script = earliest(other_script);
        let other_read = earliest(other_read);
        let untagged = earliest(untagged);
        // Then, while it still runs, what must wait for it. Sent only now:
        // a command waiting for a tag's lock waits on its connection's
        // thread, and with three of them on the other three threads of the
        // server, nothing else could be answered until the script ended.
        let sent = started.elapsed();
        let first_tag = probe(words(&["GET", "{a}:k"]));
        let second_tag = probe(words(&["GET", "{b}:k"]));
        let both = probe(words(&["MGET", "{b}:k", "{a}:k"]));
        // On another key of its second tag, so that the reads above find what
        // the slow script wrote whichever of them goes first after it.
        let script_on_second = probe(words(&["EVALSHA", &probe_sha, "1", "{b}:k2", "1", "later"]));

        let (slow_reply, slow_done) = slow.join().unwrap();
        let first_tag = first_tag.join().unwrap();
        let second_tag = second_tag.join().unwrap();
        let both = both.join().unwrap();
        let script_on_second = script_on_second.join().unwrap();
        let pooled = script_counts(&mut c)["scripts_offloaded_to_pool"] - pooled_before;
        if pooled > 0 && attempt < 5 {
            continue;
        }
        assert_eq!(pooled, 0, "a script went to the pool in every attempt");

        assert_eq!(slow_reply, V::Int(steps as i64));
        assert!(
            slow_done > Duration::from_millis(400),
            "the slow script took only {slow_done:?} for {steps} steps, sized to take about a \
             second: the test proves nothing on this machine"
        );

        let margin = Duration::from_millis(100);
        let (reply, done) = other_script;
        assert_eq!(reply, V::Int(1));
        assert!(
            done + margin < slow_done,
            "a script on a third tag waited: {done:?} of {slow_done:?}"
        );
        let (reply, done) = other_read;
        assert_eq!(reply, V::Str("still".into()));
        assert!(
            done + margin < slow_done,
            "a read on a third tag waited: {done:?} of {slow_done:?}"
        );
        let (reply, done) = untagged;
        assert!(reply.ok());
        assert!(
            done + margin < slow_done,
            "a key with no tag waited: {done:?} of {slow_done:?}"
        );

        // And the commands that must wait were sent well before it ended.
        let late = sent + Duration::from_millis(200) > slow_done;
        if late && attempt < 5 {
            continue;
        }
        assert!(
            !late,
            "the waiting commands were sent too late in every attempt"
        );

        // Either of its tags: not before the script was done, and with what
        // it wrote.
        let waited = |what: &str, (reply, done): (V, Duration), want: V| {
            assert_eq!(reply, want, "{what}");
            assert!(
                done + Duration::from_millis(20) >= slow_done,
                "{what} did not wait: {done:?} of {slow_done:?}"
            );
        };
        waited("a read of its first tag", first_tag, V::Str("after".into()));
        waited(
            "a read of its second tag",
            second_tag,
            V::Str("after".into()),
        );
        waited(
            "a read of both",
            both,
            V::Arr(vec![V::Str("after".into()), V::Str("after".into())]),
        );
        waited("a script on its second tag", script_on_second, V::Int(1));
        assert_eq!(c.cmd(&["GET", "{b}:k2"]), V::Str("later".into()));
        break;
    }
}

/// Moves one unit from the first tag's account to the second's (with one
/// key, none) and logs the
/// move on both, under a key built from each declared key (`..':log'`), with
/// what it read: an order the replica or the AOF applied differently from
/// the master would show in the logs and the balances.
const TRANSFERS: &str = "\
local a = tonumber(redis.call('GET', KEYS[1]) or '0') \
local b = 0 \
if #KEYS > 1 then \
  b = tonumber(redis.call('GET', KEYS[2]) or '0') \
  redis.call('SET', KEYS[1], a - 1) \
  redis.call('SET', KEYS[2], b + 1) \
else \
  redis.call('SET', KEYS[1], a) \
end \
for i, key in ipairs(KEYS) do \
  redis.call('RPUSH', key .. ':log', ARGV[1] .. '@' .. a .. '/' .. b .. '#' .. \
    (redis.call('GET', key .. ':x') or '')) \
end \
return a";

/// Scripts of two tags, overlapping, from many clients at once, and a
/// client's `MSET` of keys of two tags among them, which each script reads
/// and logs: the master, its replica and the master's AOF replayed end with
/// the same data, key by key. Each script holds its tags for the whole of its
/// run, and the `MSET` takes the same tags' locks, so the order in which
/// their effects reach the stream is one in which the master could have run
/// them one after another. On both I/O loops.
#[test]
fn scripts_of_overlapping_tags_end_the_same_on_master_replica_and_aof() {
    overlapping_tags_end_the_same("tokio");
}

#[test]
fn scripts_of_overlapping_tags_end_the_same_on_master_replica_and_aof_uring() {
    overlapping_tags_end_the_same("uring");
}

fn overlapping_tags_end_the_same(io: &str) {
    let mut master = Server::start(&[
        "--io-model",
        io,
        "--lua-parallel-scripts",
        "true",
        "--aof",
        "--appendfsync",
        "always",
    ]);
    let port = master.port.to_string();
    let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_until("the replica's link to come up", 30, || {
        r.info("replication", "master_link_status") == "up"
    });
    let V::Str(sha) = m.cmd(&["SCRIPT", "LOAD", TRANSFERS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };

    const TAGS: usize = 5;
    let key = |tag: usize| format!("{{acct{tag}}}:balance");
    let mp = master.port;
    // A client's write of two tags at once, read by the scripts.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(mp);
            let mut n = 0usize;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) || n < 200 {
                let (i, j) = (n % TAGS, (n * 3 + 1) % TAGS);
                let (ki, kj) = (format!("{}:x", key(i)), format!("{}:x", key(j)));
                let v = format!("m{n}");
                assert!(c.cmd(&["MSET", &ki, &v, &kj, &v]).ok());
                n += 1;
            }
            n
        })
    };
    let clients: Vec<_> = (0..8)
        .map(|client| {
            let sha = sha.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(mp);
                let mut ran = 0;
                for i in 0..400 {
                    // Every pair of tags, both ways round, and now and then
                    // one tag alone or three.
                    let from = (client + i) % TAGS;
                    let to = (client * 3 + i * 7 + 1) % TAGS;
                    let op = format!("c{client}.{i}");
                    let keys: Vec<String> = match i % 10 {
                        0 => vec![key(from)],
                        1 => vec![key(from), key((from + 1) % TAGS), key((from + 2) % TAGS)],
                        _ if from == to => vec![key(from)],
                        _ => vec![key(from), key(to)],
                    };
                    let mut args = vec!["EVALSHA".to_string(), sha.clone(), keys.len().to_string()];
                    args.extend(keys);
                    args.push(op);
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    let reply = c.cmd(&args);
                    assert!(matches!(reply, V::Int(_)), "{reply:?}");
                    ran += 1;
                }
                ran
            })
        })
        .collect();
    let ran: usize = clients.into_iter().map(|c| c.join().unwrap()).sum();
    assert_eq!(ran, 8 * 400);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(writer.join().unwrap() >= 200);
    assert!(m.cmd(&["SET", "last", "1"]).ok());

    let keys: Vec<String> = (0..TAGS)
        .flat_map(|tag| {
            [
                key(tag),
                format!("{}:log", key(tag)),
                format!("{}:x", key(tag)),
            ]
        })
        .collect();
    let dump = |c: &mut Conn| -> Vec<V> {
        keys.iter()
            .map(|k| match c.cmd(&["TYPE", k]).s() {
                "list" => c.cmd(&["LRANGE", k, "0", "-1"]),
                _ => c.cmd(&["GET", k]),
            })
            .collect()
    };
    let before = dump(&mut m);
    // Every unit moved is somewhere: the balances add up to 0.
    let total: i64 = before[..]
        .iter()
        .step_by(3)
        .map(|v| v.s().parse::<i64>().unwrap())
        .sum();
    assert_eq!(total, 0);
    wait_caught_up(&mut m, &mut r);
    let on_replica = dump(&mut r);
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(on_replica[i], before[i], "replica: {k}");
    }

    wait_until("the writes to reach the AOF", 10, || {
        count(&master.aof(), b"$4\r\nlast\r\n") == 1
    });
    master.kill_and_restart();
    let mut m = master.conn();
    let replayed = dump(&mut m);
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(replayed[i], before[i], "AOF replay: {k}");
    }
}

// ── Plain commands beside scripts that run alone (#880) ──────────────────────

impl Conn {
    /// `calls`, sent at once, and their replies, in order.
    fn pipeline(&mut self, calls: &[Vec<String>]) -> Vec<V> {
        let mut buf = Vec::new();
        for args in calls {
            buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
            for a in args {
                buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
                buf.extend_from_slice(a.as_bytes());
                buf.extend_from_slice(b"\r\n");
            }
        }
        self.writer.write_all(&buf).unwrap();
        calls.iter().map(|_| self.read()).collect()
    }
}

/// Untagged keys: the script runs alone, and every other command waits for it.
/// It writes three keys, one `redis.call` at a time. The third through a
/// local: a script whose source gives `redis.call` no key but `KEYS[n]`
/// would run beside others once keys without a tag are locked (#1049).
const THREE_KEYS: &str = "local n = redis.call('INCR', KEYS[1]) \
     redis.call('SET', KEYS[2], n) local last = KEYS[3] redis.call('SET', last, n) return n";

/// `connections` connections, each sending `EVALSHA` of `sha` on `keys` in
/// pipelines of 16 until `stop`: the scripts they ran.
fn script_stream(
    port: u16,
    sha: &str,
    keys: &[&str],
    connections: usize,
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Vec<std::thread::JoinHandle<usize>> {
    (0..connections)
        .map(|_| {
            let stop = stop.clone();
            let mut call = vec![
                "EVALSHA".to_string(),
                sha.to_string(),
                keys.len().to_string(),
            ];
            call.extend(keys.iter().map(|k| k.to_string()));
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let calls = vec![call; 16];
                let mut ran = 0;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    for reply in c.pipeline(&calls) {
                        assert!(matches!(reply, V::Int(_)), "{reply:?}");
                        ran += 1;
                    }
                }
                ran
            })
        })
        .collect()
}

/// While connections send script after script that runs alone (its key has no
/// tag), a plain command on another connection is answered within a bound
/// each time, and the scripts go on running meanwhile: neither keeps the
/// other out. On both I/O loops.
#[test]
fn a_plain_command_is_answered_beside_a_stream_of_alone_scripts() {
    plain_beside_alone_scripts("tokio");
}

#[test]
fn a_plain_command_is_answered_beside_a_stream_of_alone_scripts_uring() {
    plain_beside_alone_scripts("uring");
}

fn plain_beside_alone_scripts(io: &str) {
    let server = Server::start(&["--io-model", io]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    assert!(c.cmd(&["SET", "plain", "v"]).ok());
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let streams = script_stream(server.port, &sha, &["n", "n:a", "n:b"], 8, &stop);
    // Under way, and quick: handed from one thread to another.
    wait_until("the scripts to run", 30, || {
        c.info("stats", "scripts_run_alone_no_tag")
            .parse::<u64>()
            .unwrap()
            > 2000
    });
    let before: u64 = c.info("stats", "scripts_run_alone_no_tag").parse().unwrap();
    let mut probe = server.conn();
    let mut worst = Duration::ZERO;
    let mut waits = Vec::new();
    for _ in 0..2000 {
        let t = Instant::now();
        assert_eq!(probe.cmd(&["GET", "plain"]), V::Str("v".into()));
        let took = t.elapsed();
        worst = worst.max(took);
        waits.push(took);
    }
    let after: u64 = c.info("stats", "scripts_run_alone_no_tag").parse().unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let ran: usize = streams.into_iter().map(|s| s.join().unwrap()).sum();
    waits.sort();
    let p99 = waits[waits.len() * 99 / 100];
    eprintln!(
        "{io}: GET beside alone scripts: p50 {:?}, p99 {p99:?}, worst {worst:?}; {} scripts \
         meanwhile, {ran} in all",
        waits[waits.len() / 2],
        after - before
    );
    // A debug build on a loaded test machine: bounds far above a wait for a
    // few scripts, far below a command kept out until the stream ends.
    assert!(
        worst < Duration::from_secs(2) && p99 < Duration::from_millis(250),
        "a GET waited {worst:?} (p99 {p99:?}) beside the scripts"
    );
    assert!(
        after > before + 1000,
        "the scripts stopped while the GETs ran: {before} -> {after}"
    );
    assert!(ran > 2000);
    // They ran in runs: more scripts than closes of the gate, a close for
    // more than one of them.
    let counts = script_counts(&mut c);
    let (closes, in_runs) = (
        counts["scripts_alone_runs"],
        counts["scripts_in_alone_runs"],
    );
    eprintln!("{io}: {in_runs} scripts under {closes} closes of the gate");
    assert!(
        closes > 0 && in_runs > closes,
        "{in_runs} scripts, {closes} closes"
    );
}

/// A script that runs alone is never seen half done, however many of them
/// run back to back from many connections: each `MGET` of its three keys
/// finds them all equal (none of them written yet, or all by the same run).
/// On both I/O loops.
#[test]
fn a_reader_never_sees_an_alone_script_half_done() {
    alone_script_never_half_done("tokio");
}

#[test]
fn a_reader_never_sees_an_alone_script_half_done_uring() {
    alone_script_never_half_done("uring");
}

fn alone_script_never_half_done(io: &str) {
    let server = Server::start(&["--io-model", io]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let streams = script_stream(server.port, &sha, &["k", "k:a", "k:b"], 6, &stop);
    let port = server.port;
    let readers: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(move || {
                let mut r = Conn::connect(port);
                let (mut reads, mut last) = (0u64, 0i64);
                while reads < 20_000 {
                    let V::Arr(values) = r.cmd(&["MGET", "k", "k:a", "k:b"]) else {
                        panic!("MGET did not answer with an array")
                    };
                    let seen: Vec<Option<i64>> = values
                        .iter()
                        .map(|v| match v {
                            V::Nil => None,
                            v => Some(v.s().parse().unwrap()),
                        })
                        .collect();
                    assert!(
                        seen.iter().all(|v| *v == seen[0]),
                        "a script seen half done: {seen:?}"
                    );
                    let n = seen[0].unwrap_or(0);
                    assert!(n >= last, "went back from {last} to {n}");
                    last = n;
                    reads += 1;
                }
                last
            })
        })
        .collect();
    let lasts: Vec<i64> = readers.into_iter().map(|r| r.join().unwrap()).collect();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let ran: usize = streams.into_iter().map(|s| s.join().unwrap()).sum();
    let V::Str(k) = c.cmd(&["GET", "k"]) else {
        panic!("no k")
    };
    assert_eq!(k.parse::<usize>().unwrap(), ran);
    // The readers saw the scripts run, not just before or after all of them.
    assert!(
        lasts.iter().any(|&n| n > 0 && (n as usize) < ran),
        "{lasts:?} of {ran}"
    );
}

// ── A run of alone scripts, and what waits beside it (#880) ──────────────────

/// Writes ARGV[1] to KEYS[1], named through a local, so that it runs alone
/// (see `THREE_KEYS`).
const SETS_A_KEY: &str = "local key = KEYS[1] return redis.call('SET', key, ARGV[1])";

/// A destination that takes connections, reads what it is sent, and never
/// answers: a `MIGRATE` to it waits for its timeout. Its port, and whether
/// anything has been sent to it: a `MIGRATE` sends its keys once it has
/// marked them as moving (`key_moves`), so from then on a write to them
/// waits.
fn silent_destination() -> (u16, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = sent.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let seen = seen.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while matches!(stream.read(&mut buf), Ok(n) if n > 0) {
                    seen.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            });
        }
    });
    (port, sent)
}

/// Of `n` new connections to `port`, those that answer a `PING` within
/// `within`: on io_uring, those on a thread a `MIGRATE` waiting for its
/// destination does not hold (a `MIGRATE` waits on its own thread). The
/// others are left to be answered when it ends.
fn free_connections(port: u16, n: usize, within: Duration) -> Vec<Conn> {
    let (tx, rx) = std::sync::mpsc::channel();
    for _ in 0..n {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            // Read by hand: one never answered is left when the server
            // stops, and must not panic then.
            let mut line = String::new();
            if c.writer.write_all(b"*1\r\n$4\r\nPING\r\n").is_ok()
                && c.reader.read_line(&mut line).is_ok()
                && line == "+PONG\r\n"
            {
                let _ = tx.send(c);
            }
        });
    }
    let deadline = Instant::now() + within;
    let mut free = Vec::new();
    while let Ok(c) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        free.push(c);
        if free.len() == n {
            break;
        }
    }
    free
}

/// `MIGRATE` of `key` to a destination that never answers, on a connection
/// of its own, timing out after `ms`: its reply, how long it took and when it
/// came, once it has sent the key (so a write to it waits from then on).
fn migrate_to_nowhere(
    port: u16,
    key: &str,
    ms: u64,
) -> std::thread::JoinHandle<(V, Duration, Instant)> {
    let (destination, sent) = silent_destination();
    let key = key.to_string();
    let migrate = std::thread::spawn(move || {
        let mut m = Conn::connect(port);
        let (reply, took) = timed(|| {
            m.cmd(&[
                "MIGRATE",
                "127.0.0.1",
                &destination.to_string(),
                &key,
                "0",
                &ms.to_string(),
            ])
        });
        (reply, took, Instant::now())
    });
    wait_until("the MIGRATE to send its key", 30, || {
        sent.load(std::sync::atomic::Ordering::SeqCst)
    });
    migrate
}

/// What `run` gave, and how long it took.
fn timed<T>(run: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let out = run();
    (out, t.elapsed())
}

/// While a `MIGRATE` holds a key for its timeout, a quick script that runs
/// alone and declares that key waits for it, with the command gate open:
/// other clients' `PING` and `GET` of another key are answered at once, but
/// on the worker thread the script waits on. On both I/O loops.
#[test]
fn a_script_waiting_for_a_migrate_leaves_the_gate_open() {
    script_waiting_for_a_migrate("tokio");
}

#[test]
fn a_script_waiting_for_a_migrate_leaves_the_gate_open_uring() {
    script_waiting_for_a_migrate("uring");
}

fn script_waiting_for_a_migrate(io: &str) {
    let server = Server::start(&["--io-model", io]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", SETS_A_KEY]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    // Seen to be quick: run alone, inline, by whoever has the turn.
    for _ in 0..4 {
        assert!(c.cmd(&["EVALSHA", &sha, "1", "moving", "v0"]).ok());
    }
    assert!(c.cmd(&["SET", "other", "o"]).ok());
    let port = server.port;
    let migrate = migrate_to_nowhere(port, "moving", 4000);
    // Connections on every worker thread but the one the MIGRATE waits on.
    let free = free_connections(port, 32, Duration::from_secs(1));
    assert!(free.len() >= 12, "only {} connections answered", free.len());
    let writer = std::thread::spawn(move || {
        let mut b = Conn::connect(port);
        let (reply, waited) = timed(|| b.cmd(&["EVALSHA", &sha, "1", "moving", "v1"]));
        (reply, waited, Instant::now())
    });
    std::thread::sleep(Duration::from_millis(300));
    // Each one's worst wait.
    let probes: Vec<_> = free
        .into_iter()
        .map(|mut probe| {
            std::thread::spawn(move || {
                let mut worst = Duration::ZERO;
                for _ in 0..20 {
                    let (pong, took) = timed(|| probe.cmd(&["PING"]));
                    assert_eq!(pong.s(), "PONG");
                    worst = worst.max(took);
                    let (got, took) = timed(|| probe.cmd(&["GET", "other"]));
                    assert_eq!(got, V::Str("o".into()));
                    worst = worst.max(took);
                }
                worst
            })
        })
        .collect();
    let worst: Vec<Duration> = probes.into_iter().map(|p| p.join().unwrap()).collect();
    let (written, waited, written_at) = writer.join().unwrap();
    let (migrated, migrate_took, migrate_ended) = migrate.join().unwrap();
    eprintln!(
        "{io}: worst waits beside the waiting script {worst:?}; it waited {waited:?}; \
         MIGRATE took {migrate_took:?}: {migrated:?}"
    );
    // With the gate closed, every one of them would have waited as long as
    // the script did. Those on the thread the script waits on do: about a
    // third of them, on four threads.
    let quick = worst
        .iter()
        .filter(|w| **w < Duration::from_millis(1000))
        .count();
    assert!(
        quick >= 4,
        "commands waited {worst:?} while a script waited for the MIGRATE"
    );
    // It did wait for the MIGRATE, which gave up, and then ran here: it was
    // answered as the MIGRATE was, give or take the two replies' trips.
    assert!(migrated.is_err(), "{migrated:?}");
    assert!(written.ok(), "{written:?}");
    assert!(
        written_at + Duration::from_millis(500) >= migrate_ended,
        "the script was answered {:?} before the MIGRATE ended",
        migrate_ended.duration_since(written_at)
    );
    assert_eq!(c.cmd(&["GET", "moving"]), V::Str("v1".into()));
}

/// While other connections keep the gate busy with commands that hold it for
/// milliseconds each (`LRANGE` of a long list), so that closing it for a run
/// takes longer than a run lasts, queued alone scripts are still all
/// answered, none of their pipelines waits long, and every one ran (the
/// count the scripts keep matches). On both I/O loops.
#[test]
fn alone_scripts_go_on_while_the_gate_is_slow_to_close() {
    alone_scripts_beside_long_commands("tokio");
}

#[test]
fn alone_scripts_go_on_while_the_gate_is_slow_to_close_uring() {
    alone_scripts_beside_long_commands("uring");
}

fn alone_scripts_beside_long_commands(io: &str) {
    let server = Server::start(&["--io-model", io]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let elements: Vec<String> = (0..1000).map(|i| format!("element-{i}")).collect();
    for _ in 0..100 {
        let mut push = vec!["RPUSH", "long"];
        push.extend(elements.iter().map(String::as_str));
        assert!(matches!(c.cmd(&push), V::Int(_)));
    }
    let (_, lrange) = timed(|| c.cmd(&["LRANGE", "long", "0", "-1"]));
    eprintln!("{io}: one LRANGE of the list takes {lrange:?}");
    let before = script_counts(&mut c);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let port = server.port;
    let long: Vec<_> = (0..3)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut l = Conn::connect(port);
                let mut n = 0;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    assert!(matches!(l.cmd(&["LRANGE", "long", "0", "-1"]), V::Arr(_)));
                    n += 1;
                }
                n
            })
        })
        .collect();
    // Each connection's scripts, and its longest wait for the replies of
    // one pipeline of 16.
    let streams: Vec<_> = (0..6)
        .map(|_| {
            let (stop, sha) = (stop.clone(), sha.clone());
            std::thread::spawn(move || {
                let mut s = Conn::connect(port);
                let call: Vec<String> = ["EVALSHA", &sha, "3", "s", "s:a", "s:b"]
                    .iter()
                    .map(|a| a.to_string())
                    .collect();
                let calls = vec![call; 16];
                let (mut ran, mut worst) = (0usize, Duration::ZERO);
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let (replies, took) = timed(|| s.pipeline(&calls));
                    for reply in replies {
                        assert!(matches!(reply, V::Int(_)), "{reply:?}");
                        ran += 1;
                    }
                    worst = worst.max(took);
                }
                (ran, worst)
            })
        })
        .collect();
    std::thread::sleep(Duration::from_secs(4));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let ranges: usize = long.into_iter().map(|l| l.join().unwrap()).sum();
    let streams: Vec<(usize, Duration)> = streams.into_iter().map(|s| s.join().unwrap()).collect();
    let ran: Vec<usize> = streams.iter().map(|(n, _)| *n).collect();
    let worst = streams.iter().map(|(_, w)| *w).max().unwrap();
    let after = script_counts(&mut c);
    let closes = after["scripts_alone_runs"] - before["scripts_alone_runs"];
    let in_runs = after["scripts_in_alone_runs"] - before["scripts_in_alone_runs"];
    eprintln!(
        "{io}: {ranges} LRANGEs; scripts per connection {ran:?}, longest wait for a \
         pipeline {worst:?}; {in_runs} takes under {closes} closes"
    );
    assert!(ranges > 3, "{ranges}");
    // Every reply came, an `Int` each, and no pipeline of 16 waited long:
    // the scripts went on beside the long commands.
    assert!(
        worst < Duration::from_secs(3),
        "a pipeline of scripts waited {worst:?}"
    );
    let total: usize = ran.iter().sum();
    let V::Str(n) = c.cmd(&["GET", "s"]) else {
        panic!("no s")
    };
    assert_eq!(n.parse::<usize>().unwrap(), total);
    // They ran in runs: the gate was closed for them, again and again.
    assert!(
        closes > 0 && in_runs > 0,
        "{in_runs} takes, {closes} closes"
    );
}

/// `SCRIPT KILL` of a slow script that runs beside others (it keeps to its
/// key), with quick scripts that run alone waiting for it: the slow one is
/// told it was killed, and the waiting ones are answered afterwards. On both
/// I/O loops.
#[test]
fn script_kill_in_a_run_lets_the_queued_scripts_run() {
    kill_in_a_run("tokio");
}

#[test]
fn script_kill_in_a_run_lets_the_queued_scripts_run_uring() {
    kill_in_a_run("uring");
}

fn kill_in_a_run(io: &str) {
    let server = Server::start(&["--io-model", io]);
    let mut c = server.conn();
    // Counts to ARGV[1], and writes only at the end: killable while it counts.
    let counts = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
                  redis.call('SET', KEYS[1], n) return n";
    let V::Str(slow) = c.cmd(&["SCRIPT", "LOAD", counts]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(quick) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    // Both seen to be quick, so that both run inline, taking turns.
    for _ in 0..4 {
        assert_eq!(c.cmd(&["EVALSHA", &slow, "1", "counted", "1"]), V::Int(1));
        assert!(matches!(
            c.cmd(&["EVALSHA", &quick, "3", "q", "q:a", "q:b"]),
            V::Int(_)
        ));
    }
    let was: i64 = c.cmd(&["GET", "q"]).s().parse().unwrap();
    let handed_before = script_counts(&mut c)["scripts_handed_to_runner"];
    let port = server.port;
    // Seen to be quick, so run on its connection's thread, beside others (it
    // keeps to its key), counting for far longer than the test. The quick
    // scripts below run alone: the first waits for it asleep, holding none
    // of the gate, and the others wait for that one.
    let killed = std::thread::spawn(move || {
        let mut a = Conn::connect(port);
        a.cmd(&["EVALSHA", &slow, "1", "counted", "100000000000"])
    });
    std::thread::sleep(Duration::from_millis(200));
    let queued: Vec<_> = (0..6)
        .map(|_| {
            let quick = quick.clone();
            std::thread::spawn(move || {
                let mut q = Conn::connect(port);
                timed(|| q.cmd(&["EVALSHA", &quick, "3", "q", "q:a", "q:b"]))
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    // From several connections at once: one on the thread the slow script
    // runs on is answered only once it has been killed (`NOTBUSY`) under
    // io_uring, where a connection stays on its thread.
    let kills: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(move || Conn::connect(port).cmd(&["SCRIPT", "KILL"])))
        .collect();
    let kills: Vec<V> = kills.into_iter().map(|k| k.join().unwrap()).collect();
    assert!(kills.iter().any(V::ok), "{kills:?}");
    let reply = killed.join().unwrap();
    assert!(reply.is_err(), "{reply:?}");
    let mut values = Vec::new();
    for q in queued {
        let (reply, took) = q.join().unwrap();
        let V::Int(n) = reply else {
            panic!("a queued script: {reply:?}")
        };
        assert!(took < Duration::from_secs(15), "{took:?}");
        values.push(n);
    }
    values.sort();
    let expected: Vec<i64> = (was + 1..=was + 6).collect();
    assert_eq!(values, expected);
    let handed = script_counts(&mut c)["scripts_handed_to_runner"];
    eprintln!(
        "{io}: {} of the 6 queued behind the killed script",
        handed - handed_before
    );
    assert_eq!(c.cmd(&["PING"]).s(), "PONG");
    assert_eq!(c.cmd(&["GET", "q"]), V::Str((was + 6).to_string()));
}

/// Counts to ARGV[1], and writes only at the end: killable while it counts.
/// It keeps to its key, which has no tag, and so runs beside others.
const COUNTS_BESIDE: &str = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
     redis.call('SET', KEYS[1], n) return n";
/// The same, writing a key it does not declare too: it runs alone.
const COUNTS_ALONE: &str = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
     redis.call('SET', KEYS[1], n) redis.call('SET', 'counted:also', n) return n";

/// What `n` fresh connections, sent `args` at once, are answered, and how
/// long after `since` each answer came. A connection still unanswered after
/// 60 s fails the test. Enough connections land on every worker.
fn from_fresh_connections(
    port: u16,
    n: usize,
    args: &'static [&'static str],
    since: Instant,
) -> Vec<std::thread::JoinHandle<(V, Duration)>> {
    (0..n)
        .map(|_| {
            std::thread::spawn(move || {
                let reply = Conn::connect(port).cmd(args);
                (reply, since.elapsed())
            })
        })
        .collect()
}

fn busy(reply: &V) -> bool {
    matches!(reply, V::Err(e) if e.starts_with("BUSY"))
}

/// A long script, running beside others (`long_alone` false) or alone, and
/// six quick scripts that run alone and come while it runs, from their own
/// connections; then plain commands and `SCRIPT KILL`s from many fresh
/// connections, enough for every worker. Twice:
///
/// - killed within `lua-time-limit`: every `SCRIPT KILL` is answered within
///   a bound (on the worker running the script under io_uring, once it has
///   been killed), at least one `OK`; the long script is told it was killed,
///   and the six then run, each once. Beside others, a `GET` of another key
///   is answered meanwhile: on every worker but the script's, before the
///   kill.
/// - killed past `lua-time-limit`: what other clients send meanwhile is
///   answered `BUSY` (on the script's own worker under io_uring, a
///   connection is read once the script has been killed), and so are the
///   quick scripts still waiting; `SCRIPT KILL` is answered as above.
///
/// No connection is left waiting either way, and the server then runs
/// scripts at once, beside others and alone.
fn long_script_and_scripts_that_run_alone(io: &str, long_alone: bool) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(long) = c.cmd(&[
        "SCRIPT",
        "LOAD",
        if long_alone {
            COUNTS_ALONE
        } else {
            COUNTS_BESIDE
        },
    ]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(quick) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &long, "1", "counted", "1"]);
    made_quick(&mut c, &["EVALSHA", &quick, "3", "q", "q:a", "q:b"]);
    // Runs as it is meant to: beside others, or alone.
    let before = script_counts(&mut c)["scripts_run_beside_others"];
    assert_eq!(c.cmd(&["EVALSHA", &long, "1", "counted", "1"]), V::Int(1));
    let beside = script_counts(&mut c)["scripts_run_beside_others"] - before;
    assert_eq!(beside, u64::from(!long_alone));
    assert!(c.cmd(&["SET", "plain", "v"]).ok());

    for past_the_limit in [false, true] {
        let limit = if past_the_limit { "300" } else { "60000" };
        assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", limit]).ok());
        let was: i64 = c.cmd(&["GET", "q"]).s().parse().unwrap();
        let started = Instant::now();
        let long_run = {
            let long = long.clone();
            std::thread::spawn(move || {
                Conn::connect(port).cmd(&["EVALSHA", &long, "1", "counted", "100000000000"])
            })
        };
        std::thread::sleep(Duration::from_millis(150));
        let waiting: Vec<_> = (0..6)
            .map(|_| {
                let quick = quick.clone();
                std::thread::spawn(move || {
                    let mut q = Conn::connect(port);
                    timed(|| q.cmd(&["EVALSHA", &quick, "3", "q", "q:a", "q:b"]))
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(if past_the_limit {
            600
        } else {
            200
        }));
        // Within the limit, a command waits for a script that runs alone, on
        // its thread, as in Redis, which reads nothing then: sent to every
        // worker, the `SCRIPT KILL`s would wait behind them. Not sent then.
        let plain = if long_alone && !past_the_limit {
            Vec::new()
        } else {
            from_fresh_connections(port, 32, &["GET", "plain"], started)
        };
        // Long enough for the `GET`s to be answered before the kill, on a
        // loaded machine too.
        std::thread::sleep(Duration::from_millis(2000));
        let killed_at = started.elapsed();
        let kills = from_fresh_connections(port, 32, &["SCRIPT", "KILL"], started);

        let kills: Vec<(V, Duration)> = kills.into_iter().map(|k| k.join().unwrap()).collect();
        // Once the long script is killed, a quick script that has written may
        // be the one running: `UNKILLABLE` is about that one.
        for (reply, at) in &kills {
            assert!(
                reply.ok()
                    || matches!(reply, V::Err(e) if e.starts_with("NOTBUSY")
                        || e.starts_with("UNKILLABLE")),
                "{io}, past the limit {past_the_limit}: SCRIPT KILL: {reply:?}"
            );
            assert!(
                *at < killed_at + Duration::from_secs(10),
                "{io}: SCRIPT KILL answered after {at:?}"
            );
        }
        assert!(kills.iter().any(|(r, _)| r.ok()), "{kills:?}");
        let reply = long_run.join().unwrap();
        assert!(
            matches!(&reply, V::Err(e) if e.contains("killed")),
            "{io}: the long script: {reply:?}"
        );

        let plain: Vec<(V, Duration)> = plain.into_iter().map(|p| p.join().unwrap()).collect();
        let before_the_kill: Vec<&V> = plain
            .iter()
            .filter(|(_, at)| *at < killed_at)
            .map(|(r, _)| r)
            .collect();
        for (reply, at) in &plain {
            assert!(
                busy(reply) || *reply == V::Str("v".into()),
                "{io}: GET: {reply:?}"
            );
            assert!(
                *at < killed_at + Duration::from_secs(10),
                "{io}: GET after {at:?}"
            );
        }
        if past_the_limit {
            // BUSY, on every worker that reads its connections meanwhile.
            assert!(
                !before_the_kill.is_empty(),
                "{io}: no GET answered: {plain:?}"
            );
            assert!(before_the_kill.iter().all(|r| busy(r)), "{io}: {plain:?}");
        } else if !long_alone {
            // Beside others, a command on another key does not wait for it.
            assert!(
                !before_the_kill.is_empty(),
                "{io}: no GET answered: {plain:?}"
            );
            assert!(
                before_the_kill.iter().all(|r| **r == V::Str("v".into())),
                "{io}: {plain:?}"
            );
        }

        let mut ran = Vec::new();
        for w in waiting {
            let (reply, took) = w.join().unwrap();
            assert!(
                took < Duration::from_secs(15),
                "{io}: a quick script took {took:?}"
            );
            match reply {
                V::Int(n) => ran.push(n),
                other if past_the_limit && busy(&other) => {}
                other => panic!("{io}, past the limit {past_the_limit}: a quick script: {other:?}"),
            }
        }
        if !past_the_limit {
            assert_eq!(ran.len(), 6, "{io}: {ran:?}");
        }
        ran.sort();
        let expected: Vec<i64> = (was + 1..=was + ran.len() as i64).collect();
        assert_eq!(ran, expected, "{io}");
        assert_eq!(
            c.cmd(&["GET", "q"]),
            V::Str((was + ran.len() as i64).to_string())
        );
        eprintln!(
            "{io}, long {}, past the limit {past_the_limit}: {} quick scripts ran, {} GETs before the kill",
            if long_alone { "alone" } else { "beside others" },
            ran.len(),
            before_the_kill.len()
        );
    }

    // Nothing is left waiting: both kinds run at once.
    assert_eq!(c.cmd(&["PING"]).s(), "PONG");
    let (reply, took) = timed(|| c.cmd(&["EVALSHA", &long, "1", "counted", "1"]));
    assert_eq!(reply, V::Int(1));
    let (reply2, took2) = timed(|| c.cmd(&["EVALSHA", &quick, "3", "q", "q:a", "q:b"]));
    assert!(matches!(reply2, V::Int(_)), "{reply2:?}");
    assert!(
        took.max(took2) < Duration::from_secs(2),
        "{took:?} {took2:?}"
    );
}

#[test]
fn scripts_that_run_alone_wait_asleep_for_a_long_script_beside_others() {
    long_script_and_scripts_that_run_alone("tokio", false);
}

#[test]
fn scripts_that_run_alone_wait_asleep_for_a_long_script_beside_others_uring() {
    long_script_and_scripts_that_run_alone("uring", false);
}

#[test]
fn scripts_that_run_alone_wait_for_a_long_script_alone() {
    long_script_and_scripts_that_run_alone("tokio", true);
}

#[test]
fn scripts_that_run_alone_wait_for_a_long_script_alone_uring() {
    long_script_and_scripts_that_run_alone("uring", true);
}

/// Adds one to its key, and keeps to it: runs beside others.
const INCRS: &str = "return redis.call('INCR', KEYS[1])";

/// Many connections at once on one key (#1167), a key without a tag and a
/// tagged one: every script runs beside others, one at a time on the key
/// (each reply is a different count, every count is there), whether its
/// connection's thread runs it or the thread holding the key's turn does.
fn scripts_on_one_key(io: &'static str) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(incrs) = c.cmd(&["SCRIPT", "LOAD", INCRS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    const CLIENTS: i64 = 16;
    const CALLS: i64 = 300;
    for key in ["hot", "{hot}:n"] {
        made_quick(&mut c, &["EVALSHA", &incrs, "1", key]);
        assert!(c.cmd(&["SET", key, "0"]).ok());
        let before = script_counts(&mut c);
        let clients: Vec<_> = (0..CLIENTS)
            .map(|_| {
                let incrs = incrs.clone();
                std::thread::spawn(move || {
                    let mut q = Conn::connect(port);
                    (0..CALLS)
                        .map(|_| {
                            let args = ["EVALSHA", incrs.as_str(), "1", key];
                            match q.cmd_within(&args, Duration::from_secs(20), io) {
                                V::Int(n) => n,
                                other => panic!("{io}, {key}: {other:?}"),
                            }
                        })
                        .collect::<Vec<i64>>()
                })
            })
            .collect();
        let mut counts: Vec<i64> = clients
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect();
        counts.sort_unstable();
        let expected: Vec<i64> = (1..=CLIENTS * CALLS).collect();
        assert_eq!(counts, expected, "{io}, {key}");
        assert_eq!(c.cmd(&["GET", key]), V::Str((CLIENTS * CALLS).to_string()));
        let after = script_counts(&mut c);
        let moved = |name: &str| after[name] - before[name];
        assert_eq!(
            moved("scripts_run_beside_others"),
            (CLIENTS * CALLS) as u64,
            "{io}, {key}: {after:?}"
        );
        let by_holder = moved("scripts_run_by_turn_holder");
        eprintln!(
            "{io}, {key}: {by_holder} of {} run by the thread holding the key's turn",
            CLIENTS * CALLS
        );
        // The queue is used: with 16 connections on one key, scripts find
        // the turn held and are run by its holder.
        assert!(
            by_holder > 0,
            "{io}, {key}: no script was queued: {after:?}"
        );
    }
}

#[test]
fn scripts_on_one_key_run_one_at_a_time() {
    scripts_on_one_key("tokio");
}

#[test]
fn scripts_on_one_key_run_one_at_a_time_uring() {
    scripts_on_one_key("uring");
}

/// A long script beside others on a key, past `lua-time-limit`, and six
/// quick scripts on the same key that come while it runs, queued for the
/// key's turn (#1167): they are answered `BUSY` before the long one is
/// killed, and none runs. Then scripts on the key run at once.
fn queued_for_a_key_past_the_limit(io: &str) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(long) = c.cmd(&["SCRIPT", "LOAD", COUNTS_BESIDE]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &long, "1", "counted", "1"]);
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "300"]).ok());
    let started = Instant::now();
    let long_run = {
        let long = long.clone();
        std::thread::spawn(move || {
            Conn::connect(port).cmd(&["EVALSHA", &long, "1", "counted", "100000000000"])
        })
    };
    std::thread::sleep(Duration::from_millis(150));
    let waiting: Vec<_> = (0..6)
        .map(|_| {
            let long = long.clone();
            std::thread::spawn(move || {
                let reply = Conn::connect(port).cmd(&["EVALSHA", &long, "1", "counted", "7"]);
                (reply, started.elapsed())
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(2000));
    let killed_at = started.elapsed();
    let kills = from_fresh_connections(port, 8, &["SCRIPT", "KILL"], started);
    let kills: Vec<(V, Duration)> = kills.into_iter().map(|k| k.join().unwrap()).collect();
    assert!(kills.iter().any(|(r, _)| r.ok()), "{io}: {kills:?}");
    let reply = long_run.join().unwrap();
    assert!(
        matches!(&reply, V::Err(e) if e.contains("killed")),
        "{io}: the long script: {reply:?}"
    );
    // A connection on the long script's own worker is read once the script
    // has been killed: it is answered then, `BUSY` or run.
    let mut busy_before_the_kill = 0;
    let mut ran = 0;
    for w in waiting {
        let (reply, at) = w.join().unwrap();
        if busy(&reply) {
            if at < killed_at {
                busy_before_the_kill += 1;
            }
        } else {
            assert_eq!(reply, V::Int(7), "{io}: a queued script");
            assert!(at >= killed_at, "{io}: ran at {at:?}, before the kill");
            ran += 1;
        }
    }
    eprintln!("{io}: {busy_before_the_kill} BUSY before the kill, {ran} ran after it");
    assert!(
        busy_before_the_kill > 0,
        "{io}: no queued script was answered BUSY"
    );
    let left = if ran > 0 { "7" } else { "1" };
    assert_eq!(c.cmd(&["GET", "counted"]), V::Str(left.into()));
    let (reply, took) = timed(|| c.cmd(&["EVALSHA", &long, "1", "counted", "3"]));
    assert_eq!(reply, V::Int(3));
    assert!(took < Duration::from_secs(2), "{io}: {took:?}");
}

#[test]
fn scripts_queued_for_a_key_are_busy_past_the_limit() {
    queued_for_a_key_past_the_limit("tokio");
}

#[test]
fn scripts_queued_for_a_key_are_busy_past_the_limit_uring() {
    queued_for_a_key_past_the_limit("uring");
}

/// Unions two big sets of the tag `{u}` in one call: one long call, during
/// which the script runs no hook.
const ONE_LONG_CALL: &str = "return redis.call('SUNIONSTORE', KEYS[1], KEYS[2], KEYS[3])";

/// `{u}:a` and `{u}:b` of `n` members each, in batches.
fn big_sets(c: &mut Conn, n: usize) {
    for (key, base) in [("{u}:a", 0), ("{u}:b", n)] {
        assert!(!c.cmd(&["DEL", key]).is_err());
        let mut at = 0;
        while at < n {
            let end = (at + 10_000).min(n);
            let members: Vec<String> = (at..end).map(|i| format!("m{}", base + i)).collect();
            let mut args = vec!["SADD", key];
            args.extend(members.iter().map(String::as_str));
            assert!(matches!(c.cmd(&args), V::Int(_)));
            at = end;
        }
    }
}

/// A script past `lua-time-limit` inside one long call (`SUNIONSTORE` of
/// two big sets), and scripts on its tag that come meanwhile, queued for the
/// tag's turn: they are answered `BUSY` before the long call ends, by the
/// look their wait makes, and do not run (#1167).
fn queued_behind_one_long_call(io: &str) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(long) = c.cmd(&["SCRIPT", "LOAD", ONE_LONG_CALL]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(incrs) = c.cmd(&["SCRIPT", "LOAD", INCRS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &incrs, "1", "{u}:n"]);
    // Sets big enough for the call to take 600 ms at least.
    let mut n = 100_000;
    let mut took;
    loop {
        big_sets(&mut c, n);
        let start = Instant::now();
        assert!(matches!(
            c.cmd(&["EVALSHA", &long, "3", "{u}:dst", "{u}:a", "{u}:b"]),
            V::Int(_)
        ));
        took = start.elapsed();
        if took >= Duration::from_millis(600) || n >= 3_200_000 {
            break;
        }
        n *= 2;
    }
    assert!(
        took >= Duration::from_millis(600),
        "{io}: the call took {took:?}"
    );
    assert!(c.cmd(&["SET", "{u}:n", "0"]).ok());
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "100"]).ok());
    let started = Instant::now();
    let long_run = {
        let long = long.clone();
        std::thread::spawn(move || {
            let reply =
                Conn::connect(port).cmd(&["EVALSHA", &long, "3", "{u}:dst", "{u}:a", "{u}:b"]);
            (reply, started.elapsed())
        })
    };
    std::thread::sleep(Duration::from_millis(30));
    let queued: Vec<_> = (0..6)
        .map(|_| {
            let incrs = incrs.clone();
            std::thread::spawn(move || {
                let reply = Conn::connect(port).cmd(&["EVALSHA", &incrs, "1", "{u}:n"]);
                (reply, started.elapsed())
            })
        })
        .collect();
    let (reply, long_ended) = long_run.join().unwrap();
    assert!(
        matches!(reply, V::Int(_)),
        "{io}: the long script: {reply:?}"
    );
    let mut busy_before = 0;
    let mut ran = 0;
    for q in queued {
        let (reply, at) = q.join().unwrap();
        if busy(&reply) {
            if at < long_ended {
                busy_before += 1;
            }
        } else {
            // On the long script's own worker, read once it has ended.
            assert!(
                matches!(reply, V::Int(_)),
                "{io}: a queued script: {reply:?}"
            );
            ran += 1;
        }
    }
    eprintln!(
        "{io}: {busy_before} BUSY before the long call ended ({long_ended:?}), {ran} ran after it"
    );
    assert!(
        busy_before > 0,
        "{io}: no queued script was answered BUSY in time"
    );
    assert_eq!(c.cmd(&["GET", "{u}:n"]), V::Str(ran.to_string()));
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "5000"]).ok());
    let (reply, took) = timed(|| c.cmd(&["EVALSHA", &incrs, "1", "{u}:n"]));
    assert_eq!(reply, V::Int(ran + 1));
    assert!(took < Duration::from_secs(2), "{io}: {took:?}");
}

#[test]
fn scripts_queued_behind_one_long_call_are_busy() {
    queued_behind_one_long_call("tokio");
}

#[test]
fn scripts_queued_behind_one_long_call_are_busy_uring() {
    queued_behind_one_long_call("uring");
}

/// Counts `COUNTS_BESIDE` to `n` on `key` from a connection of its own: a
/// script that holds the key's turn while scripts queue behind it.
fn long_on(port: u16, sha: &str, key: &str, n: &str) -> std::thread::JoinHandle<V> {
    let (sha, key, n) = (sha.to_string(), key.to_string(), n.to_string());
    std::thread::spawn(move || Conn::connect(port).cmd(&["EVALSHA", &sha, "1", &key, &n]))
}

/// Queued for a key behind a long script, some clients go away before
/// their reply (#1167): the others are each answered once, every count
/// they get is different, and the key ends at the long script's count plus
/// the scripts that ran (those that went away may have run or not).
fn client_gone_while_queued(io: &str) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(long) = c.cmd(&["SCRIPT", "LOAD", COUNTS_BESIDE]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(incrs) = c.cmd(&["SCRIPT", "LOAD", INCRS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &long, "1", "gone", "1"]);
    made_quick(&mut c, &["EVALSHA", &incrs, "1", "gone"]);
    let long_run = long_on(port, &long, "gone", "20000000");
    std::thread::sleep(Duration::from_millis(50));
    // Six go away at once, their script sent; six wait for theirs.
    for _ in 0..6 {
        let mut q = Conn::connect(port);
        q.send(&["EVALSHA", &incrs, "1", "gone"]);
    }
    let waiting: Vec<_> = (0..6)
        .map(|_| {
            let incrs = incrs.clone();
            std::thread::spawn(move || {
                Conn::connect(port).cmd_within(
                    &["EVALSHA", &incrs, "1", "gone"],
                    Duration::from_secs(30),
                    "a queued script",
                )
            })
        })
        .collect();
    let V::Int(base) = long_run.join().unwrap() else {
        panic!("{io}: the long script did not count")
    };
    let mut counts: Vec<i64> = waiting
        .into_iter()
        .map(|w| match w.join().unwrap() {
            V::Int(n) => n,
            other => panic!("{io}: {other:?}"),
        })
        .collect();
    counts.sort_unstable();
    counts.dedup();
    assert_eq!(counts.len(), 6, "{io}: {counts:?}");
    // Every script that ran has: the key is read once nothing is left.
    let deadline = Instant::now() + Duration::from_secs(10);
    let last = loop {
        let now: i64 = c.cmd(&["GET", "gone"]).s().parse().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let again: i64 = c.cmd(&["GET", "gone"]).s().parse().unwrap();
        if now == again || Instant::now() > deadline {
            break again;
        }
    };
    assert!(
        (base + 6..=base + 12).contains(&last),
        "{io}: {base} then {last}"
    );
    assert!(
        counts.iter().all(|n| *n > base && *n <= last),
        "{io}: {counts:?} {base} {last}"
    );
}

#[test]
fn scripts_queued_for_a_key_whose_client_went() {
    client_gone_while_queued("tokio");
}

#[test]
fn scripts_queued_for_a_key_whose_client_went_uring() {
    client_gone_while_queued("uring");
}

/// Plain `INCR`s on a key while many scripts on it are queued and run by
/// the thread holding its turn (runs of one script at most, so that the
/// turn changes hands all the time): each `INCR` is answered within a bound,
/// and scripts and commands together count 1, 2, 3, ... with nothing twice
/// and nothing left out (#1167).
fn plain_commands_among_queued_scripts(io: &'static str) {
    let server = Server::start(&[
        "--io-model",
        io,
        "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1",
        TINY_RUNS,
    ]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(incrs) = c.cmd(&["SCRIPT", "LOAD", INCRS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &incrs, "1", "mixed"]);
    assert!(c.cmd(&["SET", "mixed", "0"]).ok());
    let scripts: Vec<_> = (0..12)
        .map(|_| {
            let incrs = incrs.clone();
            std::thread::spawn(move || {
                let mut q = Conn::connect(port);
                (0..200)
                    .map(|_| {
                        let args = ["EVALSHA", incrs.as_str(), "1", "mixed"];
                        match q.cmd_within(&args, Duration::from_secs(20), io) {
                            V::Int(n) => n,
                            other => panic!("{io}: {other:?}"),
                        }
                    })
                    .collect::<Vec<i64>>()
            })
        })
        .collect();
    let plain = std::thread::spawn(move || {
        let mut p = Conn::connect(port);
        (0..200)
            .map(|_| {
                let (reply, took) =
                    timed(|| p.cmd_within(&["INCR", "mixed"], Duration::from_secs(20), "INCR"));
                assert!(took < Duration::from_secs(2), "{io}: INCR took {took:?}");
                match reply {
                    V::Int(n) => n,
                    other => panic!("{io}: INCR: {other:?}"),
                }
            })
            .collect::<Vec<i64>>()
    });
    let mut all: Vec<i64> = plain.join().unwrap();
    for s in scripts {
        all.extend(s.join().unwrap());
    }
    all.sort_unstable();
    let expected: Vec<i64> = (1..=all.len() as i64).collect();
    assert_eq!(all, expected, "{io}");
    assert_eq!(all.len(), 12 * 200 + 200);
}

#[test]
fn plain_commands_take_their_turn_among_queued_scripts() {
    plain_commands_among_queued_scripts("tokio");
}

#[test]
fn plain_commands_take_their_turn_among_queued_scripts_uring() {
    plain_commands_among_queued_scripts("uring");
}

/// `lua-parallel-scripts` switched between `yes`, `tags` and `no` over and
/// over while many scripts on one key are queued for its turn: every
/// script runs once, one at a time (#1167).
fn switched_while_queued(io: &'static str) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(incrs) = c.cmd(&["SCRIPT", "LOAD", INCRS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &incrs, "1", "switched"]);
    assert!(c.cmd(&["SET", "switched", "0"]).ok());
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let switcher = {
        let done = done.clone();
        std::thread::spawn(move || {
            let mut s = Conn::connect(port);
            let mut i = 0;
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                let to = ["no", "yes", "tags", "yes"][i % 4];
                assert!(s.cmd(&["CONFIG", "SET", "lua-parallel-scripts", to]).ok());
                i += 1;
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                s.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
                    .ok()
            );
            i
        })
    };
    let scripts: Vec<_> = (0..12)
        .map(|_| {
            let incrs = incrs.clone();
            std::thread::spawn(move || {
                let mut q = Conn::connect(port);
                (0..200)
                    .map(|_| {
                        let args = ["EVALSHA", incrs.as_str(), "1", "switched"];
                        match q.cmd_within(&args, Duration::from_secs(20), io) {
                            V::Int(n) => n,
                            other => panic!("{io}: {other:?}"),
                        }
                    })
                    .collect::<Vec<i64>>()
            })
        })
        .collect();
    let mut all: Vec<i64> = Vec::new();
    for s in scripts {
        all.extend(s.join().unwrap());
    }
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let switches = switcher.join().unwrap();
    all.sort_unstable();
    let expected: Vec<i64> = (1..=12 * 200).collect();
    assert_eq!(all, expected, "{io}");
    eprintln!("{io}: {switches} switches");
    assert!(switches > 4, "{io}: {switches} switches");
}

#[test]
fn parallel_scripts_switched_while_scripts_are_queued() {
    switched_while_queued("tokio");
}

#[test]
fn parallel_scripts_switched_while_scripts_are_queued_uring() {
    switched_while_queued("uring");
}

/// `CLIENT KILL` of a connection whose script is queued for a key behind a
/// long script: the connection is closed by the time the long script ends
/// and within a bound, and the server runs scripts on the key at once
/// afterwards (#1167).
fn killed_while_queued(io: &str) {
    let server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(long) = c.cmd(&["SCRIPT", "LOAD", COUNTS_BESIDE]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(incrs) = c.cmd(&["SCRIPT", "LOAD", INCRS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &long, "1", "killed", "1"]);
    made_quick(&mut c, &["EVALSHA", &incrs, "1", "killed"]);
    let mut q = Conn::connect(port);
    let V::Int(id) = q.cmd(&["CLIENT", "ID"]) else {
        panic!("CLIENT ID")
    };
    let started = Instant::now();
    let long_run = long_on(port, &long, "killed", "20000000");
    std::thread::sleep(Duration::from_millis(50));
    q.send(&["EVALSHA", &incrs, "1", "killed"]);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(c.cmd(&["CLIENT", "KILL", "ID", &id.to_string()]), V::Int(1));
    // The connection ends: its reply, if its script ran first, then EOF.
    q.writer
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let mut rest = Vec::new();
    let read = q.reader.read_to_end(&mut rest);
    let closed_at = started.elapsed();
    let closed = match &read {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
    };
    assert!(
        closed,
        "{io}: the killed connection did not close: {read:?}"
    );
    assert!(
        closed_at < Duration::from_secs(20),
        "{io}: closed after {closed_at:?}"
    );
    assert!(matches!(long_run.join().unwrap(), V::Int(20000000)));
    let (reply, took) = timed(|| c.cmd(&["EVALSHA", &incrs, "1", "killed"]));
    assert!(matches!(reply, V::Int(_)), "{io}: {reply:?}");
    assert!(took < Duration::from_secs(2), "{io}: {took:?}");
    eprintln!("{io}: closed after {closed_at:?}");
}

#[test]
fn client_kill_of_a_queued_script_ends_it() {
    killed_while_queued("tokio");
}

#[test]
fn client_kill_of_a_queued_script_ends_it_uring() {
    killed_while_queued("uring");
}

/// `SHUTDOWN NOSAVE` while a script past `lua-time-limit` holds a key's
/// turn and scripts are queued for it: the server exits within a bound
/// (#1167). Sent from connections enough for every worker.
fn shutdown_while_queued(io: &str) {
    let mut server = Server::start(&["--io-model", io, "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1"]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(long) = c.cmd(&["SCRIPT", "LOAD", COUNTS_BESIDE]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &long, "1", "down", "1"]);
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "200"]).ok());
    // Its reply is never read: the server exits first.
    let mut long_conn = Conn::connect(port);
    long_conn.send(&["EVALSHA", &long, "1", "down", "100000000000"]);
    std::thread::sleep(Duration::from_millis(100));
    let mut queued: Vec<Conn> = (0..6).map(|_| Conn::connect(port)).collect();
    for q in &mut queued {
        q.send(&["EVALSHA", &long, "1", "down", "1"]);
    }
    std::thread::sleep(Duration::from_millis(400));
    // From connections enough for every worker: under io_uring the long
    // script's own worker reads nothing while the script runs.
    let mut shutdowns: Vec<Conn> = (0..8).map(|_| Conn::connect(port)).collect();
    for s in &mut shutdowns {
        s.send(&["SHUTDOWN", "NOSAVE"]);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if server.child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{io}: still running 20 s after SHUTDOWN NOSAVE"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn shutdown_with_scripts_queued_for_a_key() {
    shutdown_while_queued("tokio");
}

#[test]
fn shutdown_with_scripts_queued_for_a_key_uring() {
    shutdown_while_queued("uring");
}

/// Scripts counted among those running beside others that then run alone
/// (`lua-parallel-scripts tags` set after they were counted, before they
/// ran; `KIVIDB_TEST_COUNTED_HOLD` holds them there): each takes the command
/// gate in turn, and none waits for another. All of them end, and an
/// `EXEC`, a `DBSIZE` and a script beside others are then answered at once.
fn counted_scripts_that_run_alone(io: &str) {
    let dir = tempfile::tempdir().unwrap();
    let hold = dir.path().join("hold");
    let hold_env = format!("@env:KIVIDB_TEST_COUNTED_HOLD={}", hold.display());
    let server = Server::start(&[
        "--io-model",
        io,
        "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1",
        &hold_env,
    ]);
    let port = server.port;
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", COUNTS_BESIDE]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &sha, "1", "held:0", "1"]);
    let before = script_counts(&mut c);
    assert_eq!(c.cmd(&["EVALSHA", &sha, "1", "held:0", "1"]), V::Int(1));
    assert_eq!(
        script_counts(&mut c)["scripts_run_beside_others"] - before["scripts_run_beside_others"],
        1
    );
    let alone = |counts: &std::collections::BTreeMap<String, u64>| -> u64 {
        counts
            .iter()
            .filter(|(name, _)| name.starts_with("scripts_run_alone_"))
            .map(|(_, n)| *n)
            .sum()
    };
    let alone_before = alone(&script_counts(&mut c));

    std::fs::write(&hold, b"").unwrap();
    // Each counts about 20 ms, on a key of its own: no turn is shared. Three,
    // on four workers: under io_uring a held script holds its worker, and
    // one is left to read the `CONFIG SET`.
    let held: Vec<_> = (0..3)
        .map(|i| {
            let sha = sha.clone();
            std::thread::spawn(move || {
                let key = format!("held:{}", i + 1);
                timed(|| {
                    Conn::connect(port).cmd(&[
                        "EVALSHA",
                        &sha,
                        "1",
                        &key,
                        "300000",
                        "counted-hold:1",
                    ])
                })
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    // From a connection on a worker the held scripts leave free. Under
    // io_uring each worker has a listener of its own, and the kernel picks one
    // for each connection: a connection given to a held worker is accepted
    // once the hold is over, and one time in a hundred all of sixteen are.
    // So more are opened until one is answered.
    let (tx, rx) = std::sync::mpsc::channel();
    let deadline = Instant::now() + Duration::from_secs(10);
    let set = loop {
        for _ in 0..16 {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut s = Conn::connect(port);
                s.writer
                    .set_read_timeout(Some(Duration::from_secs(30)))
                    .unwrap();
                let _ = tx.send(s.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "tags"]));
            });
        }
        if let Ok(set) = rx.recv_timeout(Duration::from_millis(500)) {
            break set;
        }
        assert!(Instant::now() < deadline, "{io}: CONFIG SET not answered");
    };
    assert!(set.ok(), "{set:?}");
    std::fs::remove_file(&hold).unwrap();

    for h in held {
        let (reply, took) = h.join().unwrap();
        assert_eq!(reply, V::Int(300000), "{io}");
        assert!(
            took < Duration::from_secs(20),
            "{io}: a held script took {took:?}"
        );
    }
    let alone_after = alone(&script_counts(&mut c));
    eprintln!(
        "{io}: {} of the three ran alone after they were counted",
        alone_after - alone_before
    );
    assert!(
        alone_after - alone_before >= 2,
        "{io}: {alone_before} -> {alone_after}"
    );
    let asked = Instant::now();
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(c.cmd(&["INCR", "after"]), V::Str("QUEUED".into()));
    assert_eq!(c.cmd(&["EXEC"]), V::Arr(vec![V::Int(1)]));
    assert!(matches!(c.cmd(&["DBSIZE"]), V::Int(_)));
    assert!(
        c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
            .ok()
    );
    assert_eq!(c.cmd(&["EVALSHA", &sha, "1", "held:0", "1"]), V::Int(1));
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "{:?}",
        asked.elapsed()
    );
}

#[test]
fn counted_scripts_that_run_alone_take_the_gate_in_turn() {
    counted_scripts_that_run_alone("tokio");
}

#[test]
fn counted_scripts_that_run_alone_take_the_gate_in_turn_uring() {
    counted_scripts_that_run_alone("uring");
}

/// A worker thread that has the turn runs the scripts queued meanwhile; one
/// of them that has to wait for a `MIGRATE` of its key must not wait there,
/// where the thread's other connections would wait with it: it is left to
/// the script-runner thread.
///
/// A pipelines about 150 ms of quick scripts that run alone, so that its
/// thread has the turn nearly all the while and runs what is queued after
/// each of its own. B's script on the key the `MIGRATE` holds comes
/// meanwhile, from a connection on another thread, and is queued. While B
/// waits out the `MIGRATE`, a `PING` and a `GET` on each probe are answered
/// at once. On io_uring, where a connection stays on its thread, the probes
/// that tell are those on A's thread, the one that would have run B.
///
/// Which connection is on which thread is found by a script of about a
/// second run by A, then by B (`threads_held_back`): a connection on the
/// thread running it waits, at some point, for most of that run (half of it
/// at least, however long it took); one on another thread never waits long.
/// (It runs on the connection's thread only as a quick script, and a run that
/// long sends it back to the pool: it is made quick again before each run.)
/// One between the two is left out. So are
/// the connections of the thread the `MIGRATE` waits on (`free_connections`)
/// and those of B's thread: a B that finds the turn free runs its script
/// there, and waits there, as any script that is not queued does. On both
/// I/O loops.
#[test]
fn a_queued_script_waiting_for_a_migrate_does_not_hold_a_worker() {
    queued_script_waiting_for_a_migrate("tokio", false);
}

#[test]
fn a_queued_script_waiting_for_a_migrate_does_not_hold_a_worker_uring() {
    queued_script_waiting_for_a_migrate("uring", false);
}

/// The same with the queued scripts' connections looking for their replies
/// (`KIVIDB_TEST_LOOK`): while keys move, a connection that looks never
/// takes the turn to run what is queued, so B's script is the runner's.
#[test]
fn a_queued_script_waiting_for_a_migrate_is_not_run_by_a_connection_that_looks() {
    queued_script_waiting_for_a_migrate("tokio", true);
}

#[test]
fn a_queued_script_waiting_for_a_migrate_is_not_run_by_a_connection_that_looks_uring() {
    queued_script_waiting_for_a_migrate("uring", true);
}

/// `conn` runs `slow` (a script that runs alone, on `conn`'s thread, for a
/// while) while each of `others` sends `FUNCTION STATS` again and again, which
/// no script holds back but on the thread running it: `conn`, the script's
/// reply, and for each of `others` the longest it waited for one reply.
fn threads_held_back(
    mut conn: Conn,
    slow: Vec<String>,
    others: Vec<Conn>,
) -> (Conn, V, Vec<(Conn, Duration)>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let done = std::sync::Arc::new(AtomicBool::new(false));
    let askers: Vec<_> = others
        .into_iter()
        .map(|mut o| {
            let done = done.clone();
            std::thread::spawn(move || {
                let mut longest = Duration::ZERO;
                while !done.load(Ordering::SeqCst) {
                    let (_, took) = timed(|| o.cmd(&["FUNCTION", "STATS"]));
                    longest = longest.max(took);
                }
                (o, longest)
            })
        })
        .collect();
    let args: Vec<&str> = slow.iter().map(String::as_str).collect();
    let reply = conn.cmd(&args);
    done.store(true, Ordering::SeqCst);
    let others = askers.into_iter().map(|t| t.join().unwrap()).collect();
    (conn, reply, others)
}

/// For a slow script that ran for `took` (`threads_held_back`): how long a
/// connection waited at least to be on the thread that ran it, which held it
/// for most of the run, and at most to be on another, which no script held.
fn held_and_not(took: Duration) -> (Duration, Duration) {
    (took / 2, (took / 4).min(Duration::from_millis(150)))
}

/// A script `sha` called as `args` (its first run) until it has run inline,
/// not on the blocking pool: seen to be quick.
fn made_quick(c: &mut Conn, args: &[&str]) {
    for _ in 0..50 {
        let before = script_counts(c)["scripts_offloaded_to_pool"];
        c.cmd(args);
        if script_counts(c)["scripts_offloaded_to_pool"] == before {
            return;
        }
    }
    panic!("{args:?} never ran inline");
}

fn queued_script_waiting_for_a_migrate(io: &str, look: bool) {
    let server = if look {
        Server::start(&["--io-model", io, LOOK])
    } else {
        Server::start(&["--io-model", io])
    };
    let mut c = server.conn();
    // Counts to ARGV[1], then writes KEYS[1]: quick at 1, slow at millions.
    let counts = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
                  redis.call('SET', KEYS[1], n) return n";
    let V::Str(slow) = c.cmd(&["SCRIPT", "LOAD", counts]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(sets) = c.cmd(&["SCRIPT", "LOAD", SETS_A_KEY]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    made_quick(&mut c, &["EVALSHA", &sets, "1", "m", "v0"]);
    // How many counts take about a second here.
    let (_, took) = timed(|| c.cmd(&["EVALSHA", &slow, "1", "a", "1000000"]));
    let mut count = ((1_000_000.0 / took.as_secs_f64().max(0.0001)) as u64).max(1);
    let slow_call = |key: &str, count: u64| -> Vec<String> {
        ["EVALSHA", &slow, "1", key, &count.to_string()]
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    assert!(c.cmd(&["SET", "other", "o"]).ok());
    let port = server.port;
    let migrate = migrate_to_nowhere(port, "m", 10_000);
    let mut free = free_connections(port, 40, Duration::from_secs(1));
    assert!(free.len() >= 12, "only {} connections answered", free.len());
    let mut a = free.pop().unwrap();
    let mut on_a = Vec::new();
    let mut elsewhere = Vec::new();
    // Where the kernel puts a connection (SO_REUSEPORT) is a hash of its
    // addresses: a set of them may have none on A's thread, or none
    // elsewhere. More connections are opened, and told apart by another of
    // A's slow scripts, until there are some of each (at most 8 rounds). With
    // Tokio a thread's connections move, and only those elsewhere count.
    let enough = |on_a: usize, elsewhere: usize| {
        if io == "uring" {
            on_a >= 3 && elsewhere >= 3
        } else {
            elsewhere >= 1
        }
    };
    for round in 0.. {
        // A's thread. A's slow script holds it only if it runs there, as a
        // quick script: a run of it as long as this one sends it back to the
        // pool, where it holds no worker. So it is made quick before each.
        made_quick(&mut a, &["EVALSHA", &slow, "1", "a", "1"]);
        let ((a_back, reply, others), took) =
            timed(|| threads_held_back(a, slow_call("a", count), free));
        a = a_back;
        assert!(matches!(reply, V::Int(_)), "{reply:?}");
        // Told apart by how long this run took, which on a busy machine may
        // be far from the second measured before.
        let (held, not_held) = held_and_not(took);
        for (conn, longest) in others {
            if longest >= held {
                on_a.push(conn);
            } else if longest < not_held {
                elsewhere.push(conn);
            }
        }
        if enough(on_a.len(), elsewhere.len()) {
            break;
        }
        assert!(
            round < 8,
            "after {round} rounds, {} connections on A's thread and {} elsewhere",
            on_a.len(),
            elsewhere.len()
        );
        // A run that was short makes the next one longer.
        count = (count as f64 / took.as_secs_f64().clamp(0.25, 1.0)) as u64;
        free = free_connections(port, 40, Duration::from_secs(1));
    }
    // B: a connection on another thread than A's; and B's own thread, whose
    // connections are left out.
    let mut b = elsewhere.swap_remove(0);
    made_quick(&mut b, &["EVALSHA", &slow, "1", "b", "1"]);
    let mut probes: Vec<(Conn, bool)> = on_a.into_iter().map(|p| (p, true)).collect();
    probes.extend(elsewhere.into_iter().map(|p| (p, false)));
    let flags: Vec<bool> = probes.iter().map(|(_, on_a)| *on_a).collect();
    let ((b, reply, others), took) = timed(|| {
        threads_held_back(
            b,
            slow_call("b", count),
            probes.into_iter().map(|(p, _)| p).collect(),
        )
    });
    let mut b = b;
    assert!(matches!(reply, V::Int(_)), "{reply:?}");
    let (held, not_held) = held_and_not(took);
    let probes: Vec<(Conn, bool)> = others
        .into_iter()
        .zip(flags)
        // Left out: those B's script held, on B's thread. On io_uring a
        // connection stays where it is, and one that a loaded machine slowed
        // but B's script did not hold stays a probe.
        .filter(|((_, longest), _)| *longest < if io == "uring" { held } else { not_held })
        .map(|((p, _), on_a)| (p, on_a))
        .collect();
    made_quick(&mut a, &["EVALSHA", &slow, "1", "a", "1"]);
    // A sends quick scripts, one pipeline of them: its thread has the turn
    // nearly all the while, and runs what is queued after each of its own.
    // About 150 ms of them (measured first), so that they are over by the
    // time the probes ask: a thread serves the rest of one connection's
    // pipeline before its other connections.
    let call: Vec<String> = ["EVALSHA", &slow, "1", "a", "1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (_, took) = timed(|| a.pipeline(&vec![call.clone(); 1000]));
    let n = ((1000.0 * 0.15 / took.as_secs_f64().max(0.0001)) as usize).clamp(200, 20_000);
    let a_stream = std::thread::spawn(move || {
        let (replies, took) = timed(|| a.pipeline(&vec![call; n]));
        assert!(replies.iter().all(|r| *r == V::Int(1)));
        took
    });
    std::thread::sleep(Duration::from_millis(20));
    // B's script on `m` comes meanwhile, and is queued.
    let b = std::thread::spawn(move || {
        let reply = b.cmd(&["EVALSHA", &sets, "1", "m", "v1"]);
        (reply, Instant::now())
    });
    std::thread::sleep(Duration::from_millis(500));
    let probes: Vec<_> = probes
        .into_iter()
        .map(|(mut probe, on_a)| {
            std::thread::spawn(move || {
                let mut worst = Duration::ZERO;
                for _ in 0..10 {
                    let (pong, took) = timed(|| probe.cmd(&["PING"]));
                    assert_eq!(pong.s(), "PONG");
                    worst = worst.max(took);
                    let (got, took) = timed(|| probe.cmd(&["GET", "other"]));
                    assert_eq!(got, V::Str("o".into()));
                    worst = worst.max(took);
                }
                (worst, on_a)
            })
        })
        .collect();
    let worst: Vec<(Duration, bool)> = probes.into_iter().map(|p| p.join().unwrap()).collect();
    let (written, b_ended) = b.join().unwrap();
    let a_took = a_stream.join().unwrap();
    let (migrated, _, migrate_ended) = migrate.join().unwrap();
    eprintln!(
        "{io}: probes' worst waits {worst:?} (true: on A's thread); A's {n} scripts took {a_took:?}"
    );
    // On io_uring a connection stays on its thread: A's thread is the one
    // that would have run B, and its probes are the ones that tell. With
    // Tokio a thread's connections move: every probe.
    let telling: Vec<Duration> = worst
        .iter()
        .filter(|(_, on_a)| io != "uring" || *on_a)
        .map(|(w, _)| *w)
        .collect();
    assert!(!telling.is_empty(), "no probe on A's thread: {worst:?}");
    assert!(
        telling.iter().all(|w| *w < Duration::from_millis(1000)),
        "connections waited {worst:?} (true: on A's thread) while a queued script waited out \
         the MIGRATE"
    );
    // B did wait for the MIGRATE, which gave up, and then ran.
    assert!(migrated.is_err(), "{migrated:?}");
    assert!(written.ok(), "{written:?}");
    assert!(
        b_ended + Duration::from_millis(500) >= migrate_ended,
        "B was answered {:?} before the MIGRATE ended",
        migrate_ended.duration_since(b_ended)
    );
    assert_eq!(c.cmd(&["GET", "m"]), V::Str("v1".into()));
}

// ── A queued script's connection looks for its reply (#900) ──────────────────

/// Untagged: runs alone, and with several connections at it most calls are
/// queued behind another one's.
const APPEND: &str = "return redis.call('RPUSH', KEYS[1], ARGV[1])";

/// Untagged scripts appending to one list from 8 connections, pipelined, on
/// 2 workers (so the queued scripts' connections look for their replies
/// where the machine has CPUs to spare): each connection's appends are in
/// the list in the order it sent them, every reply is the list's length
/// after its own append, and the list is the same on the master, its
/// replica and after the AOF is replayed. On both I/O loops.
#[test]
fn queued_scripts_append_in_order_on_master_replica_and_aof() {
    queued_appends_end_the_same("tokio");
}

#[test]
fn queued_scripts_append_in_order_on_master_replica_and_aof_uring() {
    queued_appends_end_the_same("uring");
}

fn queued_appends_end_the_same(io: &str) {
    let mut master = Server::start(&[
        "--io-model",
        io,
        "--threads",
        "2",
        "--aof",
        "--appendfsync",
        "always",
        LOOK,
    ]);
    let port = master.port.to_string();
    let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_until("the replica's link to come up", 30, || {
        r.info("replication", "master_link_status") == "up"
    });
    let V::Str(sha) = m.cmd(&["SCRIPT", "LOAD", APPEND]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    const CONNS: usize = 8;
    const CALLS: usize = 600;
    let mp = master.port;
    let clients: Vec<_> = (0..CONNS)
        .map(|client| {
            let sha = sha.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(mp);
                let mut lengths = Vec::new();
                for batch in 0..CALLS / 20 {
                    let calls: Vec<Vec<String>> = (0..20)
                        .map(|i| {
                            let n = batch * 20 + i;
                            vec![
                                "EVALSHA".into(),
                                sha.clone(),
                                "1".into(),
                                "log".into(),
                                format!("c{client}.{n}"),
                            ]
                        })
                        .collect();
                    for reply in c.pipeline(&calls) {
                        let V::Int(len) = reply else {
                            panic!("{reply:?}")
                        };
                        lengths.push(len);
                    }
                }
                lengths
            })
        })
        .collect();
    let mut all_lengths: Vec<i64> = Vec::new();
    for c in clients {
        let lengths = c.join().unwrap();
        // A connection's appends land in the order it sent them.
        assert!(lengths.windows(2).all(|w| w[0] < w[1]), "{lengths:?}");
        all_lengths.extend(lengths);
    }
    // Every reply is the length after its own append: each one once.
    all_lengths.sort_unstable();
    let want: Vec<i64> = (1..=(CONNS * CALLS) as i64).collect();
    assert_eq!(all_lengths, want);
    let V::Arr(on_master) = m.cmd(&["LRANGE", "log", "0", "-1"]) else {
        panic!("LRANGE")
    };
    assert_eq!(on_master.len(), CONNS * CALLS);
    for client in 0..CONNS {
        let prefix = format!("c{client}.");
        let mine: Vec<usize> = on_master
            .iter()
            .filter_map(|v| v.s().strip_prefix(&prefix)?.parse().ok())
            .collect();
        assert_eq!(mine, (0..CALLS).collect::<Vec<_>>(), "connection {client}");
    }
    assert!(m.cmd(&["SET", "last", "1"]).ok());
    wait_caught_up(&mut m, &mut r);
    let V::Arr(on_replica) = r.cmd(&["LRANGE", "log", "0", "-1"]) else {
        panic!("LRANGE")
    };
    assert_eq!(on_replica, on_master, "replica");
    wait_until("the writes to reach the AOF", 10, || {
        count(&master.aof(), b"$4\r\nlast\r\n") == 1
    });
    master.kill_and_restart();
    let mut m = master.conn();
    let V::Arr(replayed) = m.cmd(&["LRANGE", "log", "0", "-1"]) else {
        panic!("LRANGE")
    };
    assert_eq!(replayed, on_master, "AOF replay");
}

/// A connection that goes while its script is queued: its script still runs
/// (it was read before the connection went), and the other connections'
/// scripts are all answered. On both I/O loops.
#[test]
fn a_connection_gone_while_its_script_is_queued_leaves_the_others_answered() {
    gone_while_queued("tokio");
}

#[test]
fn a_connection_gone_while_its_script_is_queued_leaves_the_others_answered_uring() {
    gone_while_queued("uring");
}

fn gone_while_queued(io: &str) {
    let server = Server::start(&["--io-model", io, "--threads", "2", LOOK]);
    let mut c = server.conn();
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", APPEND]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    // Seen to be quick, so the next ones run on the workers and queue there.
    assert!(matches!(
        c.cmd(&["EVALSHA", &sha, "1", "warm", "x"]),
        V::Int(1)
    ));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let V::Str(three) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    assert!(matches!(
        c.cmd(&["EVALSHA", &three, "3", "b1", "b2", "b3"]),
        V::Int(1)
    ));
    let streams = script_stream(server.port, &three, &["b1", "b2", "b3"], 4, &stop);
    // Connections that each send one append and go without reading.
    const GONE: usize = 40;
    for i in 0..GONE {
        let mut g = server.conn();
        let v = format!("g{i}");
        let call = format!(
            "*5\r\n$7\r\nEVALSHA\r\n${}\r\n{}\r\n$1\r\n1\r\n$4\r\ngone\r\n${}\r\n{}\r\n",
            sha.len(),
            sha,
            v.len(),
            v
        );
        g.writer.write_all(call.as_bytes()).unwrap();
        // Read by the server before the connection goes.
        std::thread::sleep(Duration::from_millis(2));
        drop(g);
    }
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let ran: usize = streams.into_iter().map(|s| s.join().unwrap()).sum();
    assert!(ran > 0);
    wait_until("every gone connection's append", 10, || {
        c.cmd(&["LLEN", "gone"]) == V::Int(GONE as i64)
    });
    // Every script of the others ran once, and was answered.
    assert_eq!(c.cmd(&["GET", "b1"]).s(), (ran + 1).to_string());
}

/// A connection that looks, runs queued scripts and leaves some (every run
/// ends after one script here), and goes while it looks: killed by
/// `CLIENT KILL`, or gone by itself. The scripts it left are still run, and
/// the other connections' scripts are each answered within a bound. 50
/// connections go so, one after another, while 3 others stream scripts. On
/// both I/O loops.
#[test]
fn scripts_left_by_a_looking_connection_that_goes_are_run() {
    left_by_one_that_goes("tokio");
}

#[test]
fn scripts_left_by_a_looking_connection_that_goes_are_run_uring() {
    left_by_one_that_goes("uring");
}

fn left_by_one_that_goes(io: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let server = Server::start(&["--io-model", io, "--threads", "2", LOOK, TINY_RUNS]);
    let mut c = server.conn();
    let V::Str(three) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    for _ in 0..4 {
        assert!(matches!(
            c.cmd(&["EVALSHA", &three, "3", "g1", "g2", "g3"]),
            V::Int(_)
        ));
    }
    let port = server.port;
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    // Each round of each stream is answered within the bound, or it waits
    // until the read times out and fails.
    let streams: Vec<_> = (0..3)
        .map(|_| {
            let stop = stop.clone();
            let call: Vec<String> = ["EVALSHA", &three, "3", "g1", "g2", "g3"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                c.reader
                    .get_ref()
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let calls = vec![call; 8];
                let (mut ran, mut worst) = (0usize, Duration::ZERO);
                while !stop.load(Ordering::Relaxed) {
                    let (replies, took) = timed(|| c.pipeline(&calls));
                    assert!(
                        replies.iter().all(|r| matches!(r, V::Int(_))),
                        "{replies:?}"
                    );
                    ran += replies.len();
                    worst = worst.max(took);
                }
                (ran, worst)
            })
        })
        .collect();
    let mut killer = server.conn();
    for i in 0..50 {
        let mut g = server.conn();
        let V::Int(id) = g.cmd(&["CLIENT", "ID"]) else {
            panic!("CLIENT ID")
        };
        let call = format!(
            "*6\r\n$7\r\nEVALSHA\r\n${}\r\n{}\r\n$1\r\n3\r\n$2\r\ng1\r\n$2\r\ng2\r\n$2\r\ng3\r\n",
            three.len(),
            three
        );
        // A pipeline of scripts, queued behind the streams' as they come.
        g.writer.write_all(call.repeat(16).as_bytes()).unwrap();
        std::thread::sleep(Duration::from_micros(300));
        if i % 2 == 0 {
            assert_eq!(
                killer.cmd(&["CLIENT", "KILL", "ID", &id.to_string()]),
                V::Int(1)
            );
        } else {
            let _ = g.writer.shutdown(std::net::Shutdown::Both);
        }
        drop(g);
    }
    std::thread::sleep(Duration::from_millis(200));
    stop.store(true, Ordering::Relaxed);
    let results: Vec<(usize, Duration)> = streams.into_iter().map(|s| s.join().unwrap()).collect();
    let worst = results.iter().map(|r| r.1).max().unwrap();
    assert!(results.iter().all(|r| r.0 > 0), "{results:?}");
    assert!(worst < Duration::from_secs(2), "a round waited {worst:?}");
    // Nothing is left queued: a script now is answered at once.
    let (reply, took) = timed(|| c.cmd(&["EVALSHA", &three, "3", "g1", "g2", "g3"]));
    assert!(matches!(reply, V::Int(_)), "{reply:?}");
    assert!(took < Duration::from_secs(1), "{took:?}");
    let info = c.cmd(&["INFO", "stats"]);
    let V::Str(info) = info else { panic!("INFO") };
    assert!(info.contains("scripts_handed_to_runner:"), "{info}");
}

/// The same, with nobody else sending. A script runs about 3 ms on one
/// connection; 100 others each queue one script meanwhile and, their look
/// over, wait to be woken; a last one queues its script behind theirs as the
/// long one ends, and looks: it takes the turn and runs what is ahead of its
/// own, one script a run (every run ends after one here), and goes, killed
/// or by itself, before its own comes. The 100 are each answered within 2 s:
/// what it left is not left queued with the turn free and the runner asleep.
/// 20 rounds, on both I/O loops.
#[test]
fn scripts_left_by_a_looking_connection_that_goes_are_run_when_nobody_sends() {
    left_by_one_that_goes_idle("tokio");
}

#[test]
fn scripts_left_by_a_looking_connection_that_goes_are_run_when_nobody_sends_uring() {
    left_by_one_that_goes_idle("uring");
}

fn left_by_one_that_goes_idle(io: &str) {
    const WAITERS: usize = 100;
    let server = Server::start(&["--io-model", io, LOOK, TINY_RUNS]);
    let mut c = server.conn();
    let counts = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
                  redis.call('SET', KEYS[1], n) return n";
    let V::Str(slow) = c.cmd(&["SCRIPT", "LOAD", counts]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    let V::Str(three) = c.cmd(&["SCRIPT", "LOAD", THREE_KEYS]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    for _ in 0..4 {
        assert_eq!(c.cmd(&["EVALSHA", &slow, "1", "s", "1"]), V::Int(1));
        assert!(matches!(
            c.cmd(&["EVALSHA", &three, "3", "i1", "i2", "i3"]),
            V::Int(_)
        ));
    }
    // How many counts take about 3 ms: a quick script stays quick up to 5.
    let (_, took) = timed(|| c.cmd(&["EVALSHA", &slow, "1", "s", "100000"]));
    let count =
        ((100_000.0 * 0.003 / took.as_secs_f64().max(0.000_001)) as u64).clamp(1, 10_000_000);
    let port = server.port;
    let mut waiters: Vec<Conn> = (0..WAITERS).map(|_| Conn::connect(port)).collect();
    for w in &waiters {
        w.reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
    }
    let mut a = Conn::connect(port);
    let mut killer = Conn::connect(port);
    let one = format!(
        "*6\r\n$7\r\nEVALSHA\r\n${}\r\n{}\r\n$1\r\n3\r\n$2\r\ni1\r\n$2\r\ni2\r\n$2\r\ni3\r\n",
        three.len(),
        three
    );
    let long = format!(
        "*5\r\n$7\r\nEVALSHA\r\n${}\r\n{}\r\n$1\r\n1\r\n$1\r\ns\r\n${}\r\n{}\r\n",
        slow.len(),
        slow,
        count.to_string().len(),
        count
    );
    for round in 0..20 {
        let mut v = Conn::connect(port);
        let V::Int(id) = v.cmd(&["CLIENT", "ID"]) else {
            panic!("CLIENT ID")
        };
        let started = Instant::now();
        a.writer.write_all(long.as_bytes()).unwrap();
        std::thread::sleep(Duration::from_micros(200));
        for w in &mut waiters {
            w.writer.write_all(one.as_bytes()).unwrap();
        }
        // Its script behind theirs, as the long one ends.
        let end = Duration::from_micros(2_700);
        if let Some(rest) = end.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
        v.writer.write_all(one.as_bytes()).unwrap();
        std::thread::sleep(Duration::from_micros(700));
        if round % 2 == 0 {
            assert_eq!(
                killer.cmd(&["CLIENT", "KILL", "ID", &id.to_string()]),
                V::Int(1)
            );
        } else {
            let _ = v.writer.shutdown(std::net::Shutdown::Both);
        }
        drop(v);
        assert!(matches!(a.read(), V::Int(_)));
        for (i, w) in waiters.iter_mut().enumerate() {
            let (reply, took) = timed(|| w.read());
            assert!(
                matches!(reply, V::Int(_)),
                "round {round}, waiter {i}: {reply:?}"
            );
            assert!(
                took < Duration::from_secs(2),
                "round {round}, waiter {i}: {took:?}"
            );
        }
    }
}

// ── Scripts that keep to their keys, none of them tagged (#1049) ────────────

/// yii2-redis's `Mutex::release()`, as it sends it with every call: the lock
/// is deleted only if it holds this caller's token.
const COMPARE_AND_DELETE: &str = "if redis.call(\"GET\",KEYS[1])==ARGV[1] then \
     return redis.call(\"DEL\",KEYS[1]) else return 0 end";

/// Sets `KEYS[1]` to `ARGV[2]` if it holds `ARGV[1]`: 1 if it did.
const CHECK_THEN_SET: &str = "if redis.call('GET', KEYS[1]) == ARGV[1] then \
     redis.call('SET', KEYS[1], ARGV[2]) return 1 end return 0";

/// One more on each of its two keys, one `redis.call` at a time.
const BOTH_UP: &str = "redis.call('INCR', KEYS[1]) return redis.call('INCR', KEYS[2])";

/// `KIVIDB_TEST_KEEP_FAST_SCRIPTS`: a script seen once to be quick stays so
/// on a loaded test machine (debug builds only).
const KEEP_FAST: &str = "@env:KIVIDB_TEST_KEEP_FAST_SCRIPTS=1";

/// Runs `args` until a run of it is counted beside others, and says how the
/// runs before were counted.
fn until_beside_others(c: &mut Conn, args: &[&str], before_each: &mut dyn FnMut(&mut Conn)) {
    for _ in 0..30 {
        before_each(c);
        let counted = moved(c, |c| {
            c.cmd(args);
        });
        if counted == one(&["scripts_run_beside_others"]) {
            return;
        }
        assert!(
            counted
                .iter()
                .any(|(name, _)| name == "scripts_run_alone_no_tag"),
            "{args:?} counted {counted:?}"
        );
    }
    panic!("{args:?} never ran beside others");
}

/// Whether one run of `args` counted as having run alone for a key with no
/// tag (after its first runs, which are on the pool).
fn runs_alone_no_tag(c: &mut Conn, args: &[&str]) -> bool {
    made_quick(c, args);
    moved(c, |c| {
        c.cmd(args);
    }) == one(&[
        "scripts_alone_runs",
        "scripts_in_alone_runs",
        "scripts_run_alone_no_tag",
    ])
}

/// A script none of whose keys has a hash tag, and whose source names no key
/// but `KEYS[n]` with commands whose keys are known, runs beside others once
/// it has been seen to be quick: its first run alone switches on the locks
/// of keys without a tag. A script that builds a key, passes `KEYS` on or
/// keeps a key in a local, or mixes a tagged key with one without a tag,
/// runs alone, as do all of them inside a transaction and with the setting
/// off; switched on again, the next such script runs alone once more, and
/// then beside others.
#[test]
fn a_script_that_keeps_to_its_untagged_keys_runs_beside_others() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let release = ["EVAL", COMPARE_AND_DELETE, "1", "lock", "tok"];
    let mut lock = |c: &mut Conn| assert!(c.cmd(&["SET", "lock", "tok", "NX", "PX", "30000"]).ok());
    until_beside_others(&mut c, &release, &mut lock);
    lock(&mut c);
    assert_eq!(c.cmd(&release), V::Int(1), "it ran, and deleted the lock");
    assert_eq!(c.cmd(&["EXISTS", "lock"]), V::Int(0));
    assert_eq!(c.cmd(&release), V::Int(0), "nothing to delete");
    // By its digest too.
    let V::Str(sha) = c.cmd(&["SCRIPT", "LOAD", COMPARE_AND_DELETE]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    until_beside_others(&mut c, &["EVALSHA", &sha, "1", "lock", "tok"], &mut lock);

    for keeps_elsewhere in [
        "return redis.call('GET', ARGV[1])",
        "local k = KEYS[1] return redis.call('GET', k)",
        "return redis.call('MGET', unpack(KEYS))",
        "return redis.call('GET', KEYS[1] .. ':x')",
        "local r = redis return r.call('GET', KEYS[1])",
    ] {
        assert!(
            runs_alone_no_tag(&mut c, &["EVAL", keeps_elsewhere, "1", "lock", "lock"]),
            "{keeps_elsewhere}"
        );
    }
    // A read-only form.
    assert!(runs_alone_no_tag(
        &mut c,
        &["EVAL_RO", "return redis.call('GET', KEYS[1])", "1", "lock"]
    ));
    // A key with a tag beside one without.
    assert!(runs_alone_no_tag(
        &mut c,
        &[
            "EVAL",
            "return redis.call('MGET', KEYS[1], KEYS[2])",
            "2",
            "{q}:a",
            "plain"
        ]
    ));
    // Inside a transaction.
    assert_eq!(
        moved(&mut c, |c| {
            assert!(c.cmd(&["MULTI"]).ok());
            assert_eq!(c.cmd(&release).s(), "QUEUED");
            assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)));
        }),
        one(&["scripts_run_alone_in_transaction"])
    );
    // Switched off, and on again.
    assert!(c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "no"]).ok());
    lock(&mut c);
    assert_eq!(
        moved(&mut c, |c| assert_eq!(c.cmd(&release), V::Int(1))),
        one(&[
            "scripts_alone_runs",
            "scripts_in_alone_runs",
            "scripts_run_alone_parallel_off"
        ])
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
            .ok()
    );
    lock(&mut c);
    assert_eq!(
        moved(&mut c, |c| assert_eq!(c.cmd(&release), V::Int(1))),
        one(&[
            "scripts_alone_runs",
            "scripts_in_alone_runs",
            "scripts_run_alone_no_tag"
        ])
    );
    lock(&mut c);
    assert_eq!(
        moved(&mut c, |c| assert_eq!(c.cmd(&release), V::Int(1))),
        one(&["scripts_run_beside_others"])
    );
}

/// With keys that can be evicted (`maxmemory` with a policy that evicts), a
/// script that keeps to its untagged keys runs beside others all the same:
/// eviction leaves the keys it holds (see
/// `switching_eviction_under_keys_only_scripts_ends_the_same_on_replica_and_aof`).
#[test]
fn with_keys_that_can_be_evicted_such_a_script_runs_beside_others() {
    let server = Server::start(&[
        "--maxmemory",
        "1073741824",
        "--maxmemory-policy",
        "allkeys-lru",
    ]);
    let mut c = server.conn();
    let release = ["EVAL", COMPARE_AND_DELETE, "1", "lock", "tok"];
    until_beside_others(&mut c, &release, &mut |c| {
        assert!(c.cmd(&["SET", "lock", "tok"]).ok());
    });
}

/// What the hammer below did, to be checked against what the keys hold.
#[derive(Default)]
struct Done {
    /// Per counter key: check-then-sets that took, and plain `INCR`s.
    set: Vec<i64>,
    incr: Vec<i64>,
    /// Locks taken (and each given up by its own holder).
    locks: i64,
    /// `BOTH_UP` scripts and transactions run on the pair.
    pairs: i64,
}

const COUNTERS: usize = 4;

/// Clients beside each other on keys without a tag, `rounds` each: four
/// shared counters, each moved by check-then-set scripts (read, then set
/// the next number if nobody changed it) and by plain `INCR`s; one lock,
/// taken with `SET NX PX` and given up with the compare-and-delete; and a
/// pair of keys moved by `BOTH_UP` and by a `MULTI` of the same two
/// `INCR`s, read with `MGET` meanwhile. Panics if a holder of the lock
/// finds it not its own, if its release does not delete it, or if a read
/// of the pair finds it uneven.
fn hammer(port: u16, rounds: usize) -> Done {
    let mut c = Conn::connect(port);
    for i in 0..COUNTERS {
        assert!(c.cmd(&["SET", &format!("n{i}"), "0"]).ok());
    }
    let cas = |c: &mut Conn, sha: &str, i: usize| -> bool {
        let key = format!("n{i}");
        let now: i64 = c.cmd(&["GET", &key]).s().parse().unwrap();
        let next = (now + 1).to_string();
        match c.cmd(&["EVALSHA", sha, "1", &key, &now.to_string(), &next]) {
            V::Int(1) => true,
            V::Int(0) => false,
            other => panic!("check-then-set: {other:?}"),
        }
    };
    let V::Str(cas_sha) = c.cmd(&["SCRIPT", "LOAD", CHECK_THEN_SET]) else {
        panic!("SCRIPT LOAD")
    };
    let V::Str(pair_sha) = c.cmd(&["SCRIPT", "LOAD", BOTH_UP]) else {
        panic!("SCRIPT LOAD")
    };
    let mut threads: Vec<std::thread::JoinHandle<Done>> = Vec::new();
    for client in 0..6 {
        let sha = cas_sha.clone();
        threads.push(std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut done = Done {
                set: vec![0; COUNTERS],
                incr: vec![0; COUNTERS],
                ..Done::default()
            };
            for round in 0..rounds {
                let i = (client + round) % COUNTERS;
                if cas(&mut c, &sha, i) {
                    done.set[i] += 1;
                }
            }
            done
        }));
    }
    for client in 0..2 {
        threads.push(std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut done = Done {
                set: vec![0; COUNTERS],
                incr: vec![0; COUNTERS],
                ..Done::default()
            };
            for round in 0..rounds {
                let i = (client * 3 + round) % COUNTERS;
                assert!(matches!(c.cmd(&["INCR", &format!("n{i}")]), V::Int(_)));
                done.incr[i] += 1;
            }
            done
        }));
    }
    for client in 0..4 {
        threads.push(std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut done = Done::default();
            for round in 0..rounds {
                let token = format!("c{client}.{round}");
                if !c.cmd(&["SET", "mutex", &token, "NX", "PX", "30000"]).ok() {
                    continue;
                }
                assert_eq!(c.cmd(&["GET", "mutex"]), V::Str(token.clone()), "the lock");
                let released = c.cmd(&["EVAL", COMPARE_AND_DELETE, "1", "mutex", &token]);
                assert_eq!(released, V::Int(1), "{token} could not give up its lock");
                done.locks += 1;
            }
            done
        }));
    }
    // A key a script writes twice (`HALF`): only its lock keeps a reader
    // from finding the first write, which no other client may see.
    threads.push(std::thread::spawn(move || {
        let mut c = Conn::connect(port);
        for round in 0..rounds {
            let reply = c.cmd(&["EVAL", HALF, "1", "half:k", "100", &format!("v{round}")]);
            assert_eq!(reply, V::Int(1), "{reply:?}");
        }
        Done::default()
    }));
    for client in 0..3 {
        let sha = pair_sha.clone();
        threads.push(std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut done = Done::default();
            for round in 0..rounds {
                if client == 2 && round % 2 == 0 {
                    assert!(c.cmd(&["MULTI"]).ok());
                    c.cmd(&["INCR", "pair:a"]);
                    c.cmd(&["INCR", "pair:b"]);
                    assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)));
                } else {
                    let reply = c.cmd(&["EVALSHA", &sha, "2", "pair:a", "pair:b"]);
                    assert!(matches!(reply, V::Int(_)), "{reply:?}");
                }
                done.pairs += 1;
            }
            done
        }));
    }
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let readers: Vec<_> = (0..2)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut r = Conn::connect(port);
                let mut reads = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) || reads < 100 {
                    let V::Arr(values) = r.cmd(&["MGET", "pair:a", "pair:b"]) else {
                        panic!("MGET did not answer with an array")
                    };
                    assert_eq!(values[0], values[1], "the pair seen half moved");
                    assert_ne!(
                        r.cmd(&["GET", "half:k"]),
                        V::Str("tmp".into()),
                        "a script's first write seen"
                    );
                    reads += 1;
                }
                reads
            })
        })
        .collect();
    let mut all = Done {
        set: vec![0; COUNTERS],
        incr: vec![0; COUNTERS],
        ..Done::default()
    };
    for thread in threads {
        let done = thread.join().unwrap();
        for i in 0..done.set.len() {
            all.set[i] += done.set[i];
            all.incr[i] += done.incr[i];
        }
        all.locks += done.locks;
        all.pairs += done.pairs;
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    for reader in readers {
        assert!(reader.join().unwrap() >= 100);
    }
    all
}

/// What `hammer`'s keys hold must be what its clients did: every counter
/// the check-then-sets that took plus the `INCR`s (a write between a
/// script's read and its set would be lost, or a set would take that should
/// not), the pair even and moved once per call, the lock gone.
fn check_hammered(c: &mut Conn, done: &Done) {
    for i in 0..COUNTERS {
        let held: i64 = c.cmd(&["GET", &format!("n{i}")]).s().parse().unwrap();
        assert_eq!(held, done.set[i] + done.incr[i], "n{i}");
    }
    let pair = c.cmd(&["MGET", "pair:a", "pair:b"]);
    let want = V::Str(done.pairs.to_string());
    assert_eq!(pair, V::Arr(vec![want.clone(), want]));
    assert_eq!(c.cmd(&["EXISTS", "mutex"]), V::Int(0));
    assert!(done.locks > 0);
}

/// Scripts on keys with no tag beside each other, beside plain writes to
/// the same keys, transactions and reads: no write is lost between a
/// script's read and its write, no lock is deleted by anyone but its
/// holder, and no read finds a script or a transaction half applied. Most
/// of the scripts ran beside others. On both I/O loops.
#[test]
fn untagged_scripts_beside_plain_writes_lose_nothing() {
    untagged_scripts_lose_nothing("tokio");
}

#[test]
fn untagged_scripts_beside_plain_writes_lose_nothing_uring() {
    untagged_scripts_lose_nothing("uring");
}

fn untagged_scripts_lose_nothing(io: &str) {
    let server = Server::start(&["--io-model", io, KEEP_FAST]);
    let mut c = server.conn();
    let before = script_counts(&mut c);
    let done = hammer(server.port, 1500);
    check_hammered(&mut c, &done);
    let after = script_counts(&mut c);
    let beside = after["scripts_run_beside_others"] - before["scripts_run_beside_others"];
    let alone = after["scripts_run_alone_no_tag"] - before["scripts_run_alone_no_tag"];
    eprintln!("{io}: {beside} scripts beside others, {alone} alone");
    assert!(beside > 10 * alone.max(1), "{beside} beside, {alone} alone");
}

/// The same clients, on a master with an AOF and a replica: the replica,
/// and the master restarted from its AOF, hold what the master held.
#[test]
fn untagged_scripts_end_the_same_on_master_replica_and_aof() {
    untagged_scripts_end_the_same("tokio");
}

#[test]
fn untagged_scripts_end_the_same_on_master_replica_and_aof_uring() {
    untagged_scripts_end_the_same("uring");
}

fn untagged_scripts_end_the_same(io: &str) {
    let mut master = Server::start(&[
        "--io-model",
        io,
        KEEP_FAST,
        "--aof",
        "--appendfsync",
        "always",
    ]);
    let port = master.port.to_string();
    let replica = Server::start(&["--io-model", io, "--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_until("the replica's link to come up", 30, || {
        r.info("replication", "master_link_status") == "up"
    });
    let done = hammer(master.port, 400);
    check_hammered(&mut m, &done);
    assert!(m.cmd(&["SET", "last", "1"]).ok());
    let keys: Vec<String> = (0..COUNTERS)
        .map(|i| format!("n{i}"))
        .chain(["pair:a", "pair:b", "mutex", "half:k", "last"].map(String::from))
        .collect();
    let dump = |c: &mut Conn| -> Vec<V> { keys.iter().map(|k| c.cmd(&["GET", k])).collect() };
    let before = dump(&mut m);
    wait_caught_up(&mut m, &mut r);
    assert_eq!(dump(&mut r), before, "the replica");
    check_hammered(&mut r, &done);
    wait_until("the writes to reach the AOF", 10, || {
        count(&master.aof(), b"$4\r\nlast\r\n") == 1
    });
    master.kill_and_restart();
    let mut m = master.conn();
    assert_eq!(dump(&mut m), before, "the AOF replayed");
}

/// A key a `MULTI` watches, written by a script that runs beside others,
/// makes the `EXEC` fail; one the script left alone does not.
#[test]
fn a_script_beside_others_writing_a_watched_key_fails_the_exec() {
    let server = Server::start(&[KEEP_FAST]);
    let (mut a, mut b) = (server.conn(), server.conn());
    assert!(a.cmd(&["SET", "w", "0"]).ok());
    let cas =
        |c: &mut Conn, from: &str, to: &str| c.cmd(&["EVAL", CHECK_THEN_SET, "1", "w", from, to]);
    let mut at = 0;
    for _ in 0..30 {
        let counted = moved(&mut b, |b| {
            assert_eq!(cas(b, &at.to_string(), &(at + 1).to_string()), V::Int(1));
        });
        at += 1;
        if counted == one(&["scripts_run_beside_others"]) {
            break;
        }
    }
    assert!(script_counts(&mut b)["scripts_run_beside_others"] > 0);
    // Written by the script meanwhile: the transaction is not run.
    assert!(a.cmd(&["WATCH", "w"]).ok());
    assert_eq!(
        moved(&mut b, |b| assert_eq!(
            cas(b, &at.to_string(), "changed"),
            V::Int(1)
        )),
        one(&["scripts_run_beside_others"])
    );
    assert!(a.cmd(&["MULTI"]).ok());
    assert_eq!(a.cmd(&["SET", "w", "mine"]).s(), "QUEUED");
    assert_eq!(a.cmd(&["EXEC"]), V::Nil);
    assert_eq!(a.cmd(&["GET", "w"]), V::Str("changed".into()));
    // A script that did not write it (its check failed): run.
    assert!(a.cmd(&["WATCH", "w"]).ok());
    assert_eq!(cas(&mut b, "not-this", "other"), V::Int(0));
    assert!(a.cmd(&["MULTI"]).ok());
    assert_eq!(a.cmd(&["SET", "w", "mine"]).s(), "QUEUED");
    assert_eq!(a.cmd(&["EXEC"]), V::Arr(vec![V::Str("OK".into())]));
    assert_eq!(a.cmd(&["GET", "w"]), V::Str("mine".into()));
}

// ── Keys without a tag: switches, and what runs beside such scripts ─────────

/// Writes `KEYS[1]` twice, with work between: `tmp`, then `ARGV[2]`. A
/// read that finds `tmp` found the script half done: only the key's lock
/// keeps reads out (its order keeps out writes, not reads).
const HALF: &str = "redis.call('SET', KEYS[1], 'tmp') \
     for i = 1, tonumber(ARGV[1]) do end \
     redis.call('SET', KEYS[1], ARGV[2]) return 1";

/// Makes `KEYS[1]` and deletes it again: nobody may ever see it.
const MAKES_AND_DROPS: &str = "redis.call('SET', KEYS[1], 'here') \
     for i = 1, tonumber(ARGV[1]) do end \
     redis.call('DEL', KEYS[1]) return 1";

/// `THREE_KEYS` and `SETS_A_KEY` as they were written before they were
/// made to run alone: these keep to their keys, and run beside others.
const THREE_KEYS_DIRECT: &str = "local n = redis.call('INCR', KEYS[1]) \
     redis.call('SET', KEYS[2], n) redis.call('SET', KEYS[3], n) return n";
const SETS_A_KEY_DIRECT: &str = "return redis.call('SET', KEYS[1], ARGV[1])";

/// A server's `INFO stats` field, as a number.
fn stat(c: &mut Conn, field: &str) -> u64 {
    c.info("stats", field).parse().unwrap()
}

/// Every key of database 0 and what `GET` (or, for a hash, `HGETALL`; for
/// a list, `LRANGE`) gives for it, sorted.
fn every_key(c: &mut Conn) -> Vec<(String, V)> {
    let mut cursor = "0".to_string();
    let mut keys = Vec::new();
    loop {
        let V::Arr(reply) = c.cmd(&["SCAN", &cursor, "COUNT", "1000"]) else {
            panic!("SCAN")
        };
        cursor = reply[0].s().to_string();
        if let V::Arr(found) = &reply[1] {
            keys.extend(found.iter().map(|k| k.s().to_string()));
        }
        if cursor == "0" {
            break;
        }
    }
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .map(|k| {
            let v = match c.cmd(&["TYPE", &k]).s() {
                "hash" => c.cmd(&["HGETALL", &k]),
                "list" => c.cmd(&["LRANGE", &k, "0", "-1"]),
                _ => c.cmd(&["GET", &k]),
            };
            (k, v)
        })
        .collect()
}

/// `clients` connections running `HALF` on keys `h0`..`h3` for `secs`, and
/// readers of those keys: returns how many reads found a script half done
/// (must be 0) and how many scripts ran.
fn half_scripts_and_readers(port: u16, clients: usize, readers: usize, secs: f64) -> (u64, u64) {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..clients)
        .map(|client| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut ran = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let key = format!("h{}", (client + ran as usize) % 4);
                    let value = format!("c{client}.{ran}");
                    match c.cmd(&["EVAL", HALF, "1", &key, "300", &value]) {
                        V::Int(1) => ran += 1,
                        // Under a `maxmemory` with no room left to make.
                        V::Err(e) if e.starts_with("OOM") => {}
                        other => panic!("{other:?}"),
                    }
                }
                ran
            })
        })
        .collect();
    let readers: Vec<_> = (0..readers)
        .map(|r| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut half = 0u64;
                let mut n = 0usize;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let key = format!("h{}", (r + n) % 4);
                    if c.cmd(&["GET", &key]) == V::Str("tmp".into()) {
                        half += 1;
                    }
                    let V::Arr(both) = c.cmd(&["MGET", "h0", "h1", "h2", "h3"]) else {
                        panic!("MGET")
                    };
                    half += both.iter().filter(|v| **v == V::Str("tmp".into())).count() as u64;
                    n += 1;
                }
                half
            })
        })
        .collect();
    std::thread::sleep(Duration::from_secs_f64(secs));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let ran = writers.into_iter().map(|w| w.join().unwrap()).sum();
    let half = readers.into_iter().map(|r| r.join().unwrap()).sum();
    (half, ran)
}

/// While scripts on keys without a tag run beside others and readers read
/// those keys, another connection switches `lua-parallel-scripts` between
/// `yes`, `tags` and `no`, from each to each, again and again: no read
/// finds a script half done, whichever way each script was decided before
/// the command gate. The first switch of keys without a tag is made with
/// the readers already queued at the gate. On both I/O loops.
#[test]
fn switching_the_setting_under_load_shows_no_script_half_done() {
    setting_flips_under_load("tokio");
}

#[test]
fn switching_the_setting_under_load_shows_no_script_half_done_uring() {
    setting_flips_under_load("uring");
}

fn setting_flips_under_load(io: &str) {
    let server = Server::start(&["--io-model", io, KEEP_FAST]);
    let port = server.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flipper = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            // The readers and the scripts first: the first switch of keys
            // without a tag comes with commands at the gate.
            std::thread::sleep(Duration::from_millis(500));
            let mut flips = 0u64;
            // Every value to every other: yes, no, tags, yes, tags, no.
            let values = ["no", "tags", "yes", "tags", "no", "yes"];
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let to = values[flips as usize % values.len()];
                assert!(c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", to]).ok());
                flips += 1;
                std::thread::sleep(Duration::from_millis(3));
            }
            assert!(
                c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
                    .ok()
            );
            flips
        })
    };
    let (half, ran) = half_scripts_and_readers(port, 6, 4, 4.0);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let flips = flipper.join().unwrap();
    let mut c = server.conn();
    let beside = stat(&mut c, "scripts_run_beside_others");
    let (on, off) = (
        stat(&mut c, "untagged_key_locks_on"),
        stat(&mut c, "untagged_key_locks_off"),
    );
    eprintln!(
        "{io}: {ran} scripts, {beside} beside others, {flips} flips, key locks on {on} off {off}"
    );
    assert_eq!(half, 0, "reads found a script half done");
    assert!(beside > 0 && flips > 50 && on > 1 && off > 0);
}

/// While scripts on keys without a tag run beside others on a master with an
/// AOF and a replica, another connection switches eviction on and off
/// (`maxmemory` just under what is used, `allkeys-lru`): the replica, and
/// the master restarted from its AOF, hold what the master held, evictions
/// included.
#[test]
fn switching_eviction_under_keys_only_scripts_ends_the_same_on_replica_and_aof() {
    let mut master = Server::start(&[
        KEEP_FAST,
        "--aof",
        "--appendfsync",
        "always",
        "--maxmemory-policy",
        "allkeys-lru",
    ]);
    let port = master.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    wait_until("the replica's link to come up", 30, || {
        r.info("replication", "master_link_status") == "up"
    });
    let filler: Vec<Vec<String>> = (0..20_000)
        .map(|i| vec!["SET".into(), format!("f{i}"), "x".repeat(100)])
        .collect();
    for chunk in filler.chunks(500) {
        for reply in m.pipeline(chunk) {
            assert!(reply.ok());
        }
    }
    // What `maxmemory` is measured against: the replication backlog and
    // what is on its way to the AOF and the replica are not counted.
    let used: u64 = m.info("memory", "used_memory").parse::<u64>().unwrap()
        - m.info("memory", "mem_not_counted_for_evict")
            .parse::<u64>()
            .unwrap();
    let mp = master.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flipper = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(mp);
            let mut i = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let limit = if i.is_multiple_of(2) {
                    (used - used / 50).to_string()
                } else {
                    "0".to_string()
                };
                assert!(c.cmd(&["CONFIG", "SET", "maxmemory", &limit]).ok());
                // Writes that make room while the limit is low.
                for j in 0..50 {
                    c.cmd(&["SET", &format!("w{}", i * 50 + j), &"y".repeat(100)]);
                }
                i += 1;
            }
            assert!(c.cmd(&["CONFIG", "SET", "maxmemory", "0"]).ok());
        })
    };
    // A script refused room part way (`OOM` from its second write) has made
    // its first: the reads are not judged here.
    let (_, ran) = half_scripts_and_readers(mp, 6, 2, 3.0);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    flipper.join().unwrap();
    let evicted = m.info("stats", "evicted_keys");
    eprintln!("{ran} scripts, {evicted} keys evicted");
    assert!(evicted.parse::<u64>().unwrap() > 0, "nothing was evicted");
    assert!(m.cmd(&["SET", "last", "1"]).ok());
    let before = every_key(&mut m);
    wait_caught_up(&mut m, &mut r);
    assert!(every_key(&mut r) == before, "the replica differs");
    wait_until("the writes to reach the AOF", 10, || {
        count(&master.aof(), b"$4\r\nlast\r\n") == 1
    });
    master.kill_and_restart();
    let mut m = master.conn();
    assert!(every_key(&mut m) == before, "the AOF replayed differs");
}

/// Makes the weight `w_1` 3 for a moment, and then 1 again.
const WEIGHT: &str = "redis.call('SET', KEYS[1], '3') for i = 1, 300 do end      redis.call('SET', KEYS[1], '1') return 1";

/// No connection ever finds a key a script makes and deletes again, beside
/// others: not by `GET`, `EXISTS`, `KEYS`, `SCAN` or `SORT ... BY` a pattern
/// that names it.
#[test]
fn nothing_finds_a_key_a_script_makes_and_drops() {
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    assert_eq!(c.cmd(&["RPUSH", "l", "1", "2"]), V::Int(2));
    assert!(c.cmd(&["SET", "w_1", "1"]).ok());
    assert!(c.cmd(&["SET", "w_2", "2"]).ok());
    let drop = ["EVAL", MAKES_AND_DROPS, "1", "s:gone", "300"];
    until_beside_others(&mut c, &drop, &mut |_| {});
    let weight = ["EVAL", WEIGHT, "1", "w_1"];
    until_beside_others(&mut c, &weight, &mut |_| {});
    let port = server.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let scripts: Vec<_> = (0..4)
        .map(|n| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    if n % 2 == 0 {
                        assert_eq!(
                            c.cmd(&["EVAL", MAKES_AND_DROPS, "1", "s:gone", "300"]),
                            V::Int(1)
                        );
                    } else {
                        assert_eq!(c.cmd(&["EVAL", WEIGHT, "1", "w_1"]), V::Int(1));
                    }
                }
            })
        })
        .collect();
    let mut r = server.conn();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut looks = 0;
    while Instant::now() < deadline {
        assert_eq!(r.cmd(&["GET", "s:gone"]), V::Nil);
        assert_eq!(r.cmd(&["EXISTS", "s:gone"]), V::Int(0));
        assert_eq!(r.cmd(&["KEYS", "s:*"]), V::Arr(vec![]));
        let V::Arr(page) = r.cmd(&["SCAN", "0", "MATCH", "s:*", "COUNT", "1000"]) else {
            panic!("SCAN")
        };
        assert_eq!(page[1], V::Arr(vec![]));
        assert_eq!(
            r.cmd(&["SORT", "l", "BY", "w_*"]),
            V::Arr(vec![V::Str("1".into()), V::Str("2".into())]),
            "SORT saw a weight half changed"
        );
        looks += 1;
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    for s in scripts {
        s.join().unwrap();
    }
    assert!(looks > 50);
}

/// A key a script sets with a time to live of 1 ms is there for the whole of
/// the script, beside others, while active expiry runs: the script's time
/// stands still, and expiry leaves a key whose lock a script holds. It is
/// gone soon after.
#[test]
fn a_key_expiring_during_a_script_beside_others_is_there_for_it() {
    let server = Server::start(&[KEEP_FAST, "--hz", "100"]);
    let mut c = server.conn();
    let script = "redis.call('SET', KEYS[1], 'v', 'PX', '1') \
                  for i = 1, 20000 do end \
                  return redis.call('GET', KEYS[1])";
    let args = ["EVAL", script, "1", "brief"];
    until_beside_others(&mut c, &args, &mut |_| {});
    for _ in 0..50 {
        let counted = moved(&mut c, |c| assert_eq!(c.cmd(&args), V::Str("v".into())));
        assert_eq!(counted, one(&["scripts_run_beside_others"]));
    }
    wait_until("the key to expire", 10, || {
        c.cmd(&["EXISTS", "brief"]) == V::Int(0)
    });
}

/// A `BLPOP` on a key without a tag is woken by a script that runs beside
/// others and pushes to it.
#[test]
fn a_blpop_is_woken_by_a_script_beside_others() {
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    let push = "return redis.call('RPUSH', KEYS[1], ARGV[1])";
    until_beside_others(&mut c, &["EVAL", push, "1", "warm", "x"], &mut |_| {});
    let port = server.port;
    let waiter = std::thread::spawn(move || {
        let mut w = Conn::connect(port);
        w.cmd(&["BLPOP", "queue", "10"])
    });
    wait_until("the BLPOP to block", 10, || {
        c.info("clients", "blocked_clients") == "1"
    });
    let counted = moved(&mut c, |c| {
        assert_eq!(c.cmd(&["EVAL", push, "1", "queue", "job"]), V::Int(1))
    });
    assert_eq!(counted, one(&["scripts_run_beside_others"]));
    assert_eq!(
        waiter.join().unwrap(),
        V::Arr(vec![V::Str("queue".into()), V::Str("job".into())])
    );
}

/// The lock of each key a script names is taken once however it is named:
/// the same key twice, two keys on one lock, and scripts naming two keys
/// the one way and the other at once all end, beside others.
#[test]
fn keys_named_twice_on_one_lock_and_in_both_orders_do_not_wait_for_ever() {
    // FNV-1a over 1024 locks, as `tag_locks::stripe_of`.
    let lock_of = |key: &str| {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in key.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        ((hash ^ (hash >> 32)) as usize) & 1023
    };
    let first = "same:0".to_string();
    let other = (1..100_000)
        .map(|i| format!("same:{i}"))
        .find(|k| lock_of(k) == lock_of(&first))
        .unwrap();
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    for keys in [
        [first.as_str(), first.as_str()],
        [first.as_str(), other.as_str()],
    ] {
        let args = ["EVAL", BOTH_UP, "2", keys[0], keys[1]];
        until_beside_others(&mut c, &args, &mut |_| {});
    }
    let port = server.port;
    let clients: Vec<_> = (0..8)
        .map(|n| {
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                for _ in 0..300 {
                    let (a, b) = if n % 2 == 0 {
                        ("x:a", "x:b")
                    } else {
                        ("x:b", "x:a")
                    };
                    assert!(matches!(c.cmd(&["EVAL", BOTH_UP, "2", a, b]), V::Int(_)));
                }
            })
        })
        .collect();
    let (_, took) = timed(|| {
        for client in clients {
            client.join().unwrap();
        }
    });
    assert!(took < Duration::from_secs(60), "{took:?}");
    assert_eq!(
        c.cmd(&["MGET", "x:a", "x:b"]),
        V::Arr(vec![V::Str("2400".into()), V::Str("2400".into())])
    );
}

/// A search index over hashes a script writes, beside others: a search
/// never finds a hash as it was part way through the script.
#[test]
fn a_search_never_finds_a_hash_a_script_is_part_way_through() {
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "idx",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "doc:",
            "SCHEMA",
            "n",
            "NUMERIC"
        ])
        .ok()
    );
    let script = "redis.call('HSET', KEYS[1], 'n', '-1') \
                  for i = 1, tonumber(ARGV[1]) do end \
                  return redis.call('HSET', KEYS[1], 'n', ARGV[2])";
    until_beside_others(
        &mut c,
        &["EVAL", script, "1", "doc:1", "300", "1"],
        &mut |_| {},
    );
    let port = server.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut i = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                i += 1;
                c.cmd(&[
                    "EVAL",
                    script,
                    "1",
                    &format!("doc:{}", i % 3),
                    "300",
                    &i.to_string(),
                ]);
            }
        })
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut looks = 0;
    while Instant::now() < deadline {
        let found = c.cmd(&["FT.SEARCH", "idx", "@n:[-1 -1]", "LIMIT", "0", "0"]);
        let V::Arr(found) = found else {
            panic!("{found:?}")
        };
        assert_eq!(found[0], V::Int(0), "a hash found part way through");
        looks += 1;
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    writer.join().unwrap();
    assert!(looks > 20);
}

/// A script that runs beside others announces its writes as any write does:
/// keyspace notifications to subscribers, invalidations to tracking clients.
#[test]
fn a_script_beside_others_notifies_and_invalidates() {
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "notify-keyspace-events", "KA"])
            .ok()
    );
    let set = ["EVAL", SETS_A_KEY_DIRECT, "1", "watched", "1"];
    until_beside_others(&mut c, &set, &mut |_| {});
    let mut sub = server.conn();
    assert!(matches!(
        sub.cmd(&["SUBSCRIBE", "__keyspace@0__:watched"]),
        V::Arr(_)
    ));
    let mut inval = server.conn();
    let V::Int(inval_id) = inval.cmd(&["CLIENT", "ID"]) else {
        panic!("CLIENT ID")
    };
    assert!(matches!(
        inval.cmd(&["SUBSCRIBE", "__redis__:invalidate"]),
        V::Arr(_)
    ));
    let mut tracked = server.conn();
    assert!(
        tracked
            .cmd(&[
                "CLIENT",
                "TRACKING",
                "ON",
                "REDIRECT",
                &inval_id.to_string()
            ])
            .ok()
    );
    assert_eq!(tracked.cmd(&["GET", "watched"]), V::Str("1".into()));
    let counted = moved(&mut c, |c| {
        assert!(
            c.cmd(&["EVAL", SETS_A_KEY_DIRECT, "1", "watched", "2"])
                .ok()
        )
    });
    assert_eq!(counted, one(&["scripts_run_beside_others"]));
    assert_eq!(
        sub.read(),
        V::Arr(vec![
            V::Str("message".into()),
            V::Str("__keyspace@0__:watched".into()),
            V::Str("set".into())
        ])
    );
    let V::Arr(message) = inval.read() else {
        panic!("no invalidation")
    };
    assert_eq!(message[1], V::Str("__redis__:invalidate".into()));
    assert_eq!(message[2], V::Arr(vec![V::Str("watched".into())]));
}

/// `THREE_KEYS` and `SETS_A_KEY` as first written name only `KEYS[n]`: they
/// run beside others.
#[test]
fn scripts_written_with_keys_n_only_run_beside_others() {
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    until_beside_others(
        &mut c,
        &["EVAL", THREE_KEYS_DIRECT, "3", "n", "n:a", "n:b"],
        &mut |_| {},
    );
    until_beside_others(
        &mut c,
        &["EVAL", SETS_A_KEY_DIRECT, "1", "m", "v"],
        &mut |_| {},
    );
}

/// Keys without a tag stop being locked once no script that keeps to its
/// keys has run for the quiet time (here 300 ms), and `INFO` counts each
/// switch; the next such script runs alone once, switching them on again.
#[test]
fn keys_without_a_tag_stop_being_locked_after_a_quiet_time() {
    let server = Server::start(&[KEEP_FAST, "@env:KIVIDB_TEST_KEY_LOCKS_QUIET_MS=300"]);
    let mut c = server.conn();
    let set = ["EVAL", SETS_A_KEY_DIRECT, "1", "q", "v"];
    until_beside_others(&mut c, &set, &mut |_| {});
    assert_eq!(c.info("stats", "untagged_key_locks"), "1");
    assert_eq!(stat(&mut c, "untagged_key_locks_on"), 1);
    wait_until("the key locks to be switched off", 10, || {
        c.info("stats", "untagged_key_locks") == "0"
    });
    assert_eq!(stat(&mut c, "untagged_key_locks_off"), 1);
    assert_eq!(
        moved(&mut c, |c| assert!(c.cmd(&set).ok())),
        one(&[
            "scripts_alone_runs",
            "scripts_in_alone_runs",
            "scripts_run_alone_no_tag"
        ])
    );
    assert_eq!(stat(&mut c, "untagged_key_locks_on"), 2);
    assert_eq!(
        moved(&mut c, |c| assert!(c.cmd(&set).ok())),
        one(&["scripts_run_beside_others"])
    );
}

/// A `MIGRATE` in a cluster of a key without a tag, back and forth between
/// two nodes, while scripts that keep to their keys check and set it beside
/// others on the node that has it: no set that took is lost.
#[test]
fn a_migrate_of_a_key_scripts_check_and_set_loses_no_set() {
    let a = Server::start_cluster(&[KEEP_FAST]);
    let b = Server::start(&[KEEP_FAST]);
    let mut ca = a.conn();
    assert!(ca.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).ok());
    wait_until("the slots to be served", 30, || {
        ca.cmd(&["CLUSTER", "INFO"])
            .s()
            .contains("cluster_state:ok")
    });
    assert!(ca.cmd(&["SET", "moved", "0"]).ok());
    let cas = |c: &mut Conn| -> Option<bool> {
        let now = match c.cmd(&["GET", "moved"]) {
            V::Str(now) => now,
            _ => return None,
        };
        let next = (now.parse::<u64>().unwrap() + 1).to_string();
        match c.cmd(&["EVAL", CHECK_THEN_SET, "1", "moved", &now, &next]) {
            V::Int(1) => Some(true),
            V::Int(0) => Some(false),
            V::Err(e)
                if e.starts_with("ASK") || e.starts_with("MOVED") || e.starts_with("TRYAGAIN") =>
            {
                None
            }
            other => panic!("check-then-set: {other:?}"),
        }
    };
    until_beside_others(
        &mut ca,
        &["EVAL", CHECK_THEN_SET, "1", "warm", "x", "y"],
        &mut |_| {},
    );
    let (pa, pb) = (a.port, b.port);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let setters: Vec<_> = (0..4)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(pa);
                let mut took = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    if cas(&mut c) == Some(true) {
                        took += 1;
                    }
                }
                took
            })
        })
        .collect();
    let mut cb = b.conn();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(20));
        let there = ca.cmd(&[
            "MIGRATE",
            "127.0.0.1",
            &pb.to_string(),
            "moved",
            "0",
            "5000",
        ]);
        assert!(there.ok(), "{there:?}");
        std::thread::sleep(Duration::from_millis(5));
        let back = cb.cmd(&[
            "MIGRATE",
            "127.0.0.1",
            &pa.to_string(),
            "moved",
            "0",
            "5000",
        ]);
        assert!(back.ok(), "{back:?}");
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let took: u64 = setters.into_iter().map(|s| s.join().unwrap()).sum();
    assert!(took > 0);
    assert_eq!(
        ca.cmd(&["GET", "moved"]),
        V::Str(took.to_string()),
        "a set was lost"
    );
}

/// `clients` connections running `HALF` on keys `h0`..`h3` beside others,
/// and `readers` connections sending `read` (keys without a tag before or
/// after a tagged one) for `secs`: how many replies found a script half
/// done (must be 0) and how many scripts ran.
fn half_scripts_and(
    port: u16,
    clients: usize,
    readers: usize,
    secs: f64,
    read: &'static [&'static str],
) -> (u64, u64) {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..clients)
        .map(|client| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut ran = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let key = format!("h{}", (client + ran as usize) % 4);
                    let value = format!("c{client}.{ran}");
                    assert_eq!(c.cmd(&["EVAL", HALF, "1", &key, "300", &value]), V::Int(1));
                    ran += 1;
                }
                ran
            })
        })
        .collect();
    let readers: Vec<_> = (0..readers)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut half = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let V::Arr(got) = c.cmd(read) else {
                        panic!("{read:?}")
                    };
                    half += got.iter().filter(|v| **v == V::Str("tmp".into())).count() as u64;
                }
                half
            })
        })
        .collect();
    std::thread::sleep(Duration::from_secs_f64(secs));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let ran = writers.into_iter().map(|w| w.join().unwrap()).sum();
    let half = readers.into_iter().map(|r| r.join().unwrap()).sum();
    (half, ran)
}

/// A reader whose keys without a tag come before a tagged one (`MGET h0 h1
/// h2 h3 {t}:x`) never finds a script that keeps to those keys half done
/// beside it: once keys without a tag are locked, every key a command names
/// is, from its first. Nor does one with the tagged key first, nor one of
/// 19 keys, two of them tagged.
#[test]
fn a_reader_naming_keys_before_a_tagged_one_never_sees_a_script_half_done() {
    let server = Server::start(&[KEEP_FAST]);
    let mut c = server.conn();
    until_beside_others(&mut c, &["EVAL", HALF, "1", "h0", "300", "v"], &mut |_| {});
    for read in [
        &["MGET", "h0", "h1", "h2", "h3", "{t}:x"][..],
        &["MGET", "{t}:x", "h0", "h1", "h2", "h3"][..],
        // More than a command keeps inline (16): the rest sorted after.
        &[
            "MGET", "p0", "{u}:a", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10",
            "p11", "p12", "h0", "h1", "h2", "{t}:x", "h3",
        ][..],
    ] {
        let before = stat(&mut c, "scripts_run_beside_others");
        let (half, ran) = half_scripts_and(server.port, 6, 4, 2.0, read);
        let beside = stat(&mut c, "scripts_run_beside_others") - before;
        eprintln!("{read:?}: {ran} scripts, {beside} beside others");
        assert_eq!(half, 0, "{read:?} found a script half done");
        assert!(beside > 0);
    }
}

/// Keys without a tag stop being locked after the quiet time while scripts
/// on tagged keys keep running beside others: only scripts under their keys'
/// locks hold the switch off back.
#[test]
fn keys_stop_being_locked_while_tagged_scripts_keep_running() {
    let server = Server::start(&[KEEP_FAST, "@env:KIVIDB_TEST_KEY_LOCKS_QUIET_MS=300"]);
    let mut c = server.conn();
    until_beside_others(
        &mut c,
        &["EVAL", SETS_A_KEY_DIRECT, "1", "q", "v"],
        &mut |_| {},
    );
    until_tagged_beside_others(&mut c, &["EVAL", SETS_A_KEY_DIRECT, "1", "{t}:q", "v"]);
    let port = server.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let tagged: Vec<_> = (0..8)
        .map(|client| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let key = format!("{{t{client}}}:q");
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    assert!(c.cmd(&["EVAL", SETS_A_KEY_DIRECT, "1", &key, "v"]).ok());
                }
            })
        })
        .collect();
    let before = stat(&mut c, "scripts_run_beside_others");
    wait_until("the key locks to be switched off", 10, || {
        c.info("stats", "untagged_key_locks") == "0"
    });
    std::thread::sleep(Duration::from_millis(200));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    for t in tagged {
        t.join().unwrap();
    }
    assert!(stat(&mut c, "scripts_run_beside_others") > before + 100);
}

/// How long `n` connections each waited for a `GET` of a key without a
/// tag at most while `during` ran: the shortest of those. A connection on
/// the thread a long script holds waits for it whatever the gate does, and
/// which connections land there is the server's choice; one that did not
/// waited only for the gate.
fn get_waits_during(port: u16, n: usize, during: impl FnOnce()) -> Duration {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let getters: Vec<_> = (0..n)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut longest = Duration::ZERO;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let (_, took) = timed(|| c.cmd(&["GET", "plain"]));
                    longest = longest.max(took);
                    std::thread::sleep(Duration::from_millis(2));
                }
                longest
            })
        })
        .collect();
    during();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    getters
        .into_iter()
        .map(|g| g.join().unwrap())
        .min()
        .unwrap()
}

/// The switch of keys without a tag off does not wait for the command gate
/// while a script beside others holds it for long (here 1.5 s, on a tagged
/// key): it tries for a moment, leaves it for the next round, and commands
/// on the other threads go on meanwhile. Once the script has ended the keys
/// stop being locked.
#[test]
fn switching_key_locks_off_does_not_wait_for_a_long_script() {
    let server = Server::start(&[
        KEEP_FAST,
        "@env:KIVIDB_TEST_KEY_LOCKS_QUIET_MS=300",
        "@env:KIVIDB_TEST_SCRIPT_STALL_MS=1500",
    ]);
    let mut c = server.conn();
    let held = "redis.call('SET', KEYS[1], 'x') redis.call('ECHO', ARGV[1]) return 1";
    until_tagged_beside_others(&mut c, &["EVAL", held, "1", "{s}:k", "no-stall"]);
    until_beside_others(
        &mut c,
        &["EVAL", SETS_A_KEY_DIRECT, "1", "q", "v"],
        &mut |_| {},
    );
    assert_eq!(c.info("stats", "untagged_key_locks"), "1");
    let port = server.port;
    let stall = server.dir.join("script-stall.held");
    let longest = get_waits_during(port, 8, || {
        let script = std::thread::spawn(move || {
            Conn::connect(port).cmd(&["EVAL", held, "1", "{s}:k", "script-stall:1"])
        });
        wait_until("the script to be held", 10, || stall.exists());
        // The quiet time passes while the script is held.
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(c.info("stats", "untagged_key_locks"), "1");
        assert_eq!(script.join().unwrap(), V::Int(1));
    });
    assert!(stat(&mut c, "untagged_key_locks_off_later") > 0);
    assert!(
        longest < Duration::from_millis(400),
        "a GET waited {longest:?}"
    );
    wait_until("the key locks to be switched off", 10, || {
        c.info("stats", "untagged_key_locks") == "0"
    });
}

/// Nor while clients are paused: the switch waits for the pause to end,
/// reads go on during it, and the keys stop being locked after it.
#[test]
fn switching_key_locks_off_waits_out_a_client_pause() {
    let server = Server::start(&[KEEP_FAST, "@env:KIVIDB_TEST_KEY_LOCKS_QUIET_MS=300"]);
    let mut c = server.conn();
    until_beside_others(
        &mut c,
        &["EVAL", SETS_A_KEY_DIRECT, "1", "q", "v"],
        &mut |_| {},
    );
    let port = server.port;
    let longest = get_waits_during(port, 8, || {
        assert!(c.cmd(&["CLIENT", "PAUSE", "1500", "WRITE"]).ok());
        let write = std::thread::spawn(move || Conn::connect(port).cmd(&["SET", "w", "1"]));
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(c.info("stats", "untagged_key_locks"), "1");
        assert!(write.join().unwrap().ok());
    });
    assert!(
        longest < Duration::from_millis(400),
        "a GET waited {longest:?}"
    );
    wait_until("the key locks to be switched off", 10, || {
        c.info("stats", "untagged_key_locks") == "0"
    });
}

/// Runs `args`, a script on tagged keys, until a run of it is counted
/// beside others: its first runs are on the pool, until it is seen to be
/// quick.
fn until_tagged_beside_others(c: &mut Conn, args: &[&str]) {
    for _ in 0..30 {
        let counted = moved(c, |c| {
            c.cmd(args);
        });
        if counted == one(&["scripts_run_beside_others"]) {
            return;
        }
    }
    panic!("{args:?} never ran beside others");
}

/// A writer on one tag fills a server at its `maxmemory` while another
/// connection reads a long list of that tag again and again, holding the
/// tag's lock most of the time: eviction makes room under the writer as it
/// does with nobody at the tag, though every key it may evict is of that
/// tag. A client's command at a key is no reason to leave it.
#[test]
fn eviction_is_not_held_back_by_a_command_at_the_tag() {
    let server = Server::start(&[
        "--maxmemory",
        "16mb",
        "--maxmemory-policy",
        "volatile-random",
    ]);
    let mut c = server.conn();
    let items: Vec<String> = (0..2000).map(|n| format!("item{n}")).collect();
    for _ in 0..50 {
        let mut push = vec!["RPUSH", "{hot}:big"];
        push.extend(items.iter().map(String::as_str));
        assert!(matches!(c.cmd(&push), V::Int(_)));
    }
    let port = server.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut reads = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                assert!(matches!(
                    c.cmd(&["LRANGE", "{hot}:big", "0", "-1"]),
                    V::Arr(_)
                ));
                reads += 1;
            }
            reads
        })
    };
    let value = "x".repeat(2000);
    let mut refused = 0;
    for n in 0..12_000 {
        match c.cmd(&["SET", &format!("{{hot}}:{n}"), &value, "EX", "1000"]) {
            reply if reply.ok() => {}
            V::Err(e) if e.starts_with("OOM") => refused += 1,
            other => panic!("{other:?}"),
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let reads = reader.join().unwrap();
    let evicted = stat(&mut c, "evicted_keys");
    eprintln!("{reads} reads of the list, {evicted} evicted, {refused} refused");
    assert_eq!(refused, 0, "writes refused for want of room");
    assert!(evicted > 1000 && reads > 0);
}

/// A key a script beside others holds is not evicted while it runs, however
/// much eviction there is meanwhile: the script reads back what it wrote.
#[test]
fn a_key_a_script_holds_is_not_evicted() {
    let server = Server::start(&[
        KEEP_FAST,
        "@env:KIVIDB_TEST_SCRIPT_STALL_MS=1500",
        "--maxmemory",
        "16mb",
        "--maxmemory-policy",
        "allkeys-random",
    ]);
    let mut c = server.conn();
    let held = "redis.call('SET', KEYS[1], 'mine') redis.call('ECHO', ARGV[1]) \
                return redis.call('GET', KEYS[1])";
    until_tagged_beside_others(&mut c, &["EVAL", held, "1", "{s}:k", "no-stall"]);
    let port = server.port;
    let stall = server.dir.join("script-stall.held");
    let script = std::thread::spawn(move || {
        Conn::connect(port).cmd(&["EVAL", held, "1", "{s}:k", "script-stall:1"])
    });
    wait_until("the script to be held", 10, || stall.exists());
    let before = stat(&mut c, "evicted_keys");
    // Four writers, each on a connection of its own: whichever thread each
    // lands on, they fill the server while the script holds its key.
    let writers: Vec<_> = (0..4)
        .map(|w| {
            let stall = stall.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let value = "x".repeat(10_000);
                let mut n = 0u64;
                while stall.exists() {
                    let reply = c.cmd(&["SET", &format!("fill:{w}:{n}"), &value]);
                    assert!(reply.ok(), "{reply:?}");
                    n += 1;
                }
                n
            })
        })
        .collect();
    let written: u64 = writers.into_iter().map(|w| w.join().unwrap()).sum();
    assert_eq!(script.join().unwrap(), V::Str("mine".into()));
    let evicted = stat(&mut c, "evicted_keys") - before;
    eprintln!("{written} written, {evicted} evicted while the script held its key");
    assert!(evicted > 100);
}

/// `lua-parallel-scripts tags`: a script on tagged keys runs beside others,
/// one that keeps to keys without a tag runs alone, and keys without a tag
/// are never locked. Switched to `yes`, the second kind runs beside others
/// too; back to `tags`, alone again, and the keys stop being locked.
#[test]
fn with_tags_only_scripts_on_tagged_keys_run_beside_others() {
    let server = Server::start(&[KEEP_FAST, "--lua-parallel-scripts", "tags"]);
    let mut c = server.conn();
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "lua-parallel-scripts"]),
        V::Arr(vec![
            V::Str("lua-parallel-scripts".into()),
            V::Str("tags".into())
        ])
    );
    let keys_only = ["EVAL", SETS_A_KEY_DIRECT, "1", "q", "v"];
    until_tagged_beside_others(&mut c, &["EVAL", SETS_A_KEY_DIRECT, "1", "{t}:q", "v"]);
    for _ in 0..5 {
        assert!(runs_alone_no_tag(&mut c, &keys_only));
    }
    assert_eq!(c.info("stats", "untagged_key_locks"), "0");
    assert_eq!(stat(&mut c, "untagged_key_locks_on"), 0);
    assert!(
        c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
            .ok()
    );
    until_beside_others(&mut c, &keys_only, &mut |_| {});
    assert!(
        c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "tags"])
            .ok()
    );
    assert_eq!(c.info("stats", "untagged_key_locks"), "0");
    assert!(runs_alone_no_tag(&mut c, &keys_only));
    assert!(
        c.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "maybe"])
            .is_err()
    );
}

// ── MIGRATE of keys under several tags (key_moves) ───────────────────────────

/// A `MIGRATE` of keys under several hash tags (one tag named by two of
/// them, and a key without one), from a client while a script that runs
/// beside others holds one of the tags, and then from a script that runs
/// alone: the first waits for the script on its tag and moves every key, the
/// second moves them back from inside the script; neither waits on the
/// other's locks. On both I/O loops.
#[test]
fn migrate_of_keys_under_several_tags_beside_a_script_on_one() {
    migrate_of_keys_under_several_tags("tokio");
}

#[test]
fn migrate_of_keys_under_several_tags_beside_a_script_on_one_uring() {
    migrate_of_keys_under_several_tags("uring");
}

fn migrate_of_keys_under_several_tags(io: &str) {
    let src = Server::start(&[
        "--io-model",
        io,
        KEEP_FAST,
        "@env:KIVIDB_TEST_SCRIPT_STALL_MS=500",
    ]);
    let dst = Server::start(&["--io-model", io]);
    let mut s = src.conn();
    let mut d = dst.conn();
    let port = dst.port.to_string();
    let keys = ["{a}1", "{a}2", "{b}1", "{c}1", "plain"];
    for key in keys {
        assert!(s.cmd(&["SET", key, "v"]).ok());
    }
    // A script on `{b}` that keeps its tag's lock for as long as it counts:
    // seen to be quick first, it then runs beside others. Its slow run is
    // held at its start for 500 ms (`script-stall:`, in the tag's lock), so
    // that the `MIGRATE` is sent once it is seen to be running, and then
    // counts for about 700 ms, timed with a copy under another digest (see
    // `scripts_on_two_tags_run_at_once_and_a_command_waits_for_its_own`).
    let held_then_counts = format!("redis.call('ECHO', ARGV[3]) {COUNTS}");
    let V::Str(sha) = s.cmd(&["SCRIPT", "LOAD", &held_then_counts]) else {
        panic!("SCRIPT LOAD did not answer with a digest")
    };
    for _ in 0..4 {
        assert_eq!(
            s.cmd(&["EVALSHA", &sha, "1", "{b}2", "1", "v", "no-stall"]),
            V::Int(1)
        );
    }
    let steps = {
        const MEASURE: u64 = 5_000_000;
        let copy = format!("{COUNTS} -- timed once to size the slow run");
        let (reply, took) =
            timed(|| s.cmd(&["EVAL", &copy, "1", "{z}k", &MEASURE.to_string(), "x"]));
        assert_eq!(reply, V::Int(MEASURE as i64));
        ((0.7 / (took.as_secs_f64() / MEASURE as f64)) as u64).max(MEASURE)
    };
    let port_src = src.port;
    let stall = src.dir.join("script-stall.held");
    let script = std::thread::spawn(move || {
        let mut c = Conn::connect(port_src);
        let steps = steps.to_string();
        let (r, took) = timed(|| {
            c.cmd(&[
                "EVALSHA",
                &sha,
                "1",
                "{b}2",
                &steps,
                "script",
                "script-stall:1",
            ])
        });
        (r, took, Instant::now())
    });
    wait_until("the script to be running", 10, || stall.exists());
    let mut migrate = vec!["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"];
    migrate.extend(keys);
    let (r, took) = timed(|| s.cmd(&migrate));
    let migrated_at = Instant::now();
    assert!(r.ok(), "{io}: MIGRATE: {r:?}");
    let (r, script_took, script_ended) = script.join().unwrap();
    assert!(matches!(r, V::Int(_)), "{io}: script: {r:?}");
    eprintln!("{io}: MIGRATE took {took:?}, the script {script_took:?}");
    assert!(
        migrated_at + Duration::from_millis(50) >= script_ended,
        "{io}: the MIGRATE ended {:?} before the script on one of its tags",
        script_ended.duration_since(migrated_at)
    );
    for key in keys {
        assert_eq!(d.cmd(&["GET", key]), V::Str("v".into()), "{io}: {key}");
        assert_eq!(s.cmd(&["GET", key]), V::Nil, "{io}: {key}");
    }
    assert_eq!(s.cmd(&["GET", "{b}2"]), V::Str("script".into()));

    // Back, from a script that runs alone (its KEYS do not all carry a tag).
    let port_back = src.port.to_string();
    let from_script = "return redis.call('MIGRATE', ARGV[1], ARGV[2], '', 0, 5000, \
                       'KEYS', KEYS[1], KEYS[2], KEYS[3], KEYS[4], KEYS[5])";
    let mut eval = vec!["EVAL", from_script, "5"];
    eval.extend(keys);
    eval.extend(["127.0.0.1", port_back.as_str()]);
    let r = d.cmd(&eval);
    assert!(r.ok(), "{io}: MIGRATE from a script: {r:?}");
    for key in keys {
        assert_eq!(s.cmd(&["GET", key]), V::Str("v".into()), "{io}: {key}");
        assert_eq!(d.cmd(&["GET", key]), V::Nil, "{io}: {key}");
    }
}

// ── Read-only library tables and globals ─────────────────────────────────────

/// Runs `ARGV[1]` as Lua.
const RUNS_ARGV: &str = "return load(ARGV[1])()";

/// A script run beside others, on its thread's own VM, cannot change a
/// library table or a global any more than one run alone: the write is
/// refused and the scripts after it, on that connection and another, find
/// the functions as they were. What a script wrote to the dataset before it
/// was refused stays and is what the replica is sent, and the replica's own
/// scripts are untouched.
#[test]
fn a_script_beside_others_cannot_change_a_library_table() {
    let server = Server::start(&["--lua-parallel-scripts", "true"]);
    let port = server.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let (mut c, mut other, mut r) = (server.conn(), server.conn(), replica.conn());

    let uses = "return string.format('%d', 5) .. tostring(math.floor(2.5)) \
                .. type(redis.call) .. type(table.insert)";
    let unchanged = "52functionfunction";
    let run = |c: &mut Conn, code: &str| c.cmd(&["EVAL", RUNS_ARGV, "1", "{ro}:k", code]);
    let mut runs = 0;
    while moved(&mut c, |c| assert_eq!(run(c, uses).s(), unchanged))
        != one(&["scripts_run_beside_others"])
    {
        runs += 1;
        assert!(runs < 20, "the script was never run beside others");
    }

    for code in [
        "string.format = function() return 'x' end",
        "table.insert = nil",
        "redis.call = nil",
        "tostring = nil",
        "_G.tostring = nil",
        "added = 1",
        "rawset(string, 'format', nil)",
        "rawset(_G, 'tostring', nil)",
        "table.insert(string, 1)",
        "setmetatable(string, {})",
        "setmetatable(_G, {})",
        "getmetatable('').__index.format = nil",
        "getmetatable(_G).__index = nil",
    ] {
        let counted = moved(&mut c, |c| {
            let reply = run(c, code);
            assert!(
                reply.is_err() && reply.s().contains("Attempt to modify a readonly table"),
                "{code}: {reply:?}"
            );
        });
        assert_eq!(counted, one(&["scripts_run_beside_others"]), "{code}");
        assert_eq!(run(&mut c, uses).s(), unchanged, "after {code}");
        assert_eq!(run(&mut other, uses).s(), unchanged, "after {code}");
    }
    // A new VM for each thread after a flush, as closed as the first.
    assert!(c.cmd(&["SCRIPT", "FLUSH"]).ok());
    assert!(run(&mut c, "string.format = nil").is_err());
    assert_eq!(run(&mut c, uses).s(), unchanged);

    let reply = c.cmd(&[
        "EVAL",
        "redis.call('SET', KEYS[1], 'before') string.format = nil redis.call('SET', KEYS[1], 'after')",
        "1",
        "{ro}:k",
    ]);
    assert!(reply.is_err(), "{reply:?}");
    assert_eq!(c.cmd(&["GET", "{ro}:k"]).s(), "before");
    wait_caught_up(&mut c, &mut r);
    assert_eq!(r.cmd(&["GET", "{ro}:k"]).s(), "before");
    assert_eq!(r.cmd(&["EVAL", uses, "0"]).s(), unchanged);
}
