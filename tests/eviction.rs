#![allow(clippy::disallowed_methods)]
// tests/eviction.rs
//
// `maxmemory-policy`: what the server does when it reaches `maxmemory`. Real
// `kividb` processes, one per test: the limit is on what the process has
// allocated, and a server inside the test process would be sharing that
// with the tests.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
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

    /// `DUMP key`, as bytes: a payload is not text.
    fn dump(&mut self, key: &str) -> Vec<u8> {
        self.writer
            .write_all(format!("*2\r\n$4\r\nDUMP\r\n${}\r\n{key}\r\n", key.len()).as_bytes())
            .unwrap();
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("reply");
        let len: usize = line.trim_end().strip_prefix('$').unwrap().parse().unwrap();
        let mut data = vec![0u8; len + 2];
        self.reader.read_exact(&mut data).unwrap();
        data.truncate(len);
        data
    }

    /// `RESTORE key 0 payload` and then `extra`.
    fn restore(&mut self, key: &str, payload: &[u8], extra: &[&str]) -> V {
        let mut buf = format!("*{}\r\n", 4 + extra.len()).into_bytes();
        for arg in [&b"RESTORE"[..], key.as_bytes(), b"0", payload]
            .into_iter()
            .chain(extra.iter().map(|a| a.as_bytes()))
        {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
        self.read()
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

    fn used_memory(&mut self) -> i64 {
        self.info("memory", "used_memory").parse().unwrap()
    }

    fn evicted(&mut self) -> i64 {
        self.info("stats", "evicted_keys").parse().unwrap()
    }

    /// Allow the server `room` bytes more than it is using now.
    fn limit_to(&mut self, room: i64) -> i64 {
        let limit = self.counted_now() + room;
        assert!(
            self.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
                .ok()
        );
        limit
    }

    /// Take the limit away, to count what is there.
    ///
    /// Over the limit, room is made before any command runs — one that only
    /// reads too, as in Redis — and a server that has just evicted its way
    /// under the limit is within a reply's worth of memory of being over it
    /// again: with the limit in place, the counting would be of a dataset
    /// that the counting itself may take a key from.
    fn lift_the_limit(&mut self) {
        assert!(self.cmd(&["CONFIG", "SET", "maxmemory", "0"]).ok());
    }

    /// How many of `prefix0 .. prefix{count-1}` exist.
    fn surviving(&mut self, prefix: &str, count: usize) -> usize {
        (0..count)
            .filter(|i| self.cmd(&["EXISTS", &format!("{prefix}{i}")]).i() == 1)
            .count()
    }
}

// ── Server fixture ────────────────────────────────────────────────────────────

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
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

impl Server {
    fn start(extra: &[&str]) -> Self {
        Self::start_in(tempfile::tempdir().unwrap().keep(), extra)
    }

    /// Start one in `dir`, on whatever is saved there.
    fn start_in(dir: PathBuf, extra: &[&str]) -> Self {
        Self::start_in_env(dir, extra, &[])
    }

    /// [`Server::start_in`], with `env` in its environment.
    fn start_in_env(dir: PathBuf, extra: &[&str], env: &[(&str, &str)]) -> Self {
        let port = free_port();
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("server.log"))
            .unwrap();
        // The tokio loop, unless the test names its own.
        let io_model: &[&str] = if extra.contains(&"--io-model") {
            &[]
        } else {
            &["--io-model", "tokio"]
        };
        let child = Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(&dir)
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
            .args(io_model)
            .args(extra)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, dir, child };
        // Its own answer: another test's server can be on the same port.
        let info = server.conn().cmd(&["INFO", "server"]);
        let of = format!("process_id:{}\r", server.child.id());
        assert!(info.s().contains(&of), "port {port} is another server's");
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }
}

impl Server {
    /// Kill it — no final save — and leave what it wrote on disk.
    fn kill_keeping_its_files(mut self) -> PathBuf {
        let _ = self.child.kill();
        let _ = self.child.wait();
        std::mem::take(&mut self.dir)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if !self.dir.as_os_str().is_empty() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

const KB: i64 = 1024;
const MB: i64 = 1024 * KB;

fn value() -> String {
    "v".repeat(1000)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// The default. A write that would add to memory is refused; one that frees
/// it is not — a server that is full has to be able to be emptied.
#[test]
fn noeviction_refuses_what_adds_and_allows_what_frees() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert_eq!(c.info("memory", "maxmemory_policy"), "noeviction");
    let limit = c.limit_to(4 * MB);

    let value = value();
    let mut written = 0;
    let refused = loop {
        let reply = c.cmd(&["SET", &format!("k{written}"), &value]);
        if reply.is_err() {
            break reply;
        }
        written += 1;
        assert!(written < 20_000, "20 MB were written under a 4 MB limit");
    };
    assert!(
        refused.s().starts_with("OOM command not allowed"),
        "{refused:?}"
    );
    // About 4 MB of 1 KB values got in, not a handful and not twice as many.
    assert!((2_000..6_000).contains(&written), "{written} keys");
    assert_eq!(c.evicted(), 0);
    assert_eq!(c.cmd(&["DBSIZE"]).i(), written);

    // Reading is unaffected, and so are the commands that make room.
    assert_eq!(c.cmd(&["GET", "k0"]).s(), value);
    assert_eq!(c.cmd(&["EXPIRE", "k1", "1000"]).i(), 1);
    for i in 0..written / 2 {
        assert_eq!(c.cmd(&["DEL", &format!("k{i}")]).i(), 1);
    }
    // With room again, writes are accepted — the memory freed was seen.
    assert!(c.used_memory() < limit);
    assert!(c.cmd(&["SET", "again", &value]).ok());
}

/// While writes are paused nothing is evicted, as in Redis: a read over the
/// limit, or a lower limit, leaves the dataset as it is, and eviction goes
/// on once the pause is over (#424). Eviction's `DEL`s used to go on, and
/// moved the replication offset a paused master had reported.
#[test]
fn nothing_is_evicted_while_writes_are_paused() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-random"]);
    let mut c = server.conn();
    let value = value();
    for i in 0..2000 {
        assert!(c.cmd(&["SET", &format!("k{i}"), &value]).ok());
    }
    let used = c.used_memory();

    assert!(c.cmd(&["CLIENT", "PAUSE", "10000", "WRITE"]).ok());
    c.limit_to(-used / 2);
    for i in 0..100 {
        assert_eq!(c.cmd(&["GET", &format!("k{i}")]).s(), value);
    }
    assert_eq!(c.evicted(), 0);
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 2000);

    assert!(c.cmd(&["CLIENT", "UNPAUSE"]).ok());
    c.cmd(&["GET", "k0"]);
    assert!(c.evicted() > 0);
    assert!(c.cmd(&["DBSIZE"]).i() < 2000);
}

/// The least recently used keys go, to keep the server under its limit, and
/// no write is refused.
#[test]
fn allkeys_lru_makes_room_by_deleting_what_was_used_longest_ago() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    assert_eq!(c.info("memory", "maxmemory_policy"), "allkeys-lru");
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "maxmemory-policy"]),
        V::Arr(vec![
            V::Str("maxmemory-policy".into()),
            V::Str("allkeys-lru".into())
        ])
    );
    // Room for about 5,300 of the 6,200 keys written below, at about 1,080
    // bytes a key (a key and its 1,000-byte value are one block of 1,024):
    // some 900 go. At 6 MB too few went to tell; at 5 MB, so many of the
    // old keys went that a sample with none of them in it was common, and
    // a hot key went instead about one run in three.
    let limit = c.limit_to(11 * MB / 2);
    let value = value();

    for i in 0..3000 {
        assert!(c.cmd(&["SET", &format!("old{i}"), &value]).ok());
    }
    // The clock keys are aged by has a resolution of a second.
    std::thread::sleep(Duration::from_millis(2100));
    for i in 0..200 {
        assert!(c.cmd(&["SET", &format!("hot{i}"), &value]).ok());
    }
    assert_eq!(c.evicted(), 0);

    // More than fits. The hot keys go on being read all the while.
    for i in 0..3000 {
        let reply = c.cmd(&["SET", &format!("new{i}"), &value]);
        assert!(reply.ok(), "write {i} was refused: {reply:?}");
        c.cmd(&["GET", &format!("hot{}", i % 200)]);
    }

    let used = c.used_memory();
    assert!(used <= limit + MB, "{used} in use, the limit is {limit}");
    c.lift_the_limit();
    let evicted = c.evicted();
    assert!(evicted > 500, "only {evicted} keys were evicted");

    let (old, hot, new) = (
        c.surviving("old", 3000),
        c.surviving("hot", 200),
        c.surviving("new", 3000),
    );
    // What went was what had not been touched: the choice is from a sample,
    // so not to the last key, but nearly.
    assert!(old < 2600, "{old} old keys are left");
    assert!(hot >= 190, "only {hot} of 200 hot keys are left");
    assert!(new >= 2850, "only {new} of 3000 new keys are left");
    assert_eq!(c.cmd(&["DBSIZE"]).i() as usize, old + hot + new);

    // How long since a key was used can be asked; how often cannot, here.
    // (Of a key that is there: up to ten of the hot keys may have gone, and
    // `hot0` was now and then one of them. The limit is lifted, so writing
    // it again evicts nothing.)
    assert!(c.cmd(&["SET", "hot0", &value]).ok());
    c.cmd(&["GET", "hot0"]);
    assert!(c.cmd(&["OBJECT", "IDLETIME", "hot0"]).i() <= 2);
    assert!(
        c.cmd(&["OBJECT", "FREQ", "hot0"])
            .s()
            .starts_with("ERR An LFU maxmemory policy is not selected")
    );
}

/// A `volatile-` policy touches only keys that have a TTL; `volatile-ttl`
/// takes the ones nearest to expiring first. When there are none left, the
/// write is refused.
#[test]
fn volatile_ttl_deletes_only_keys_with_a_ttl_the_nearest_to_expiring_first() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "volatile-ttl"])
            .ok()
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "volatile-mru"])
            .is_err()
    );
    assert_eq!(c.info("memory", "maxmemory_policy"), "volatile-ttl");
    c.limit_to(5 * MB);
    let value = value();

    for i in 0..500 {
        assert!(
            c.cmd(&["SET", &format!("soon{i}"), &value, "EX", "1000"])
                .ok()
        );
        assert!(
            c.cmd(&["SET", &format!("later{i}"), &value, "EX", "1000000"])
                .ok()
        );
        assert!(c.cmd(&["SET", &format!("keep{i}"), &value]).ok());
    }

    // Keys without a TTL, until about half of those with one have had to go.
    let mut more = 0;
    while c.evicted() < 500 {
        for _ in 0..100 {
            assert!(c.cmd(&["SET", &format!("more{more}"), &value]).ok());
            more += 1;
        }
        assert!(more < 20_000, "nothing is being evicted");
    }
    let (soon, later) = (c.surviving("soon", 500), c.surviving("later", 500));
    assert!(
        soon + 150 < later,
        "{soon} keys expiring soon are left and {later} expiring later"
    );
    assert_eq!(c.surviving("keep", 500), 500);

    // And on, until there is nothing with a TTL left to delete.
    let refused = loop {
        let reply = c.cmd(&["SET", &format!("more{more}"), &value]);
        if reply.is_err() {
            break reply;
        }
        more += 1;
        assert!(more < 20_000, "20 MB were written under a 5 MB limit");
    };
    assert!(
        refused.s().starts_with("OOM command not allowed"),
        "{refused:?}"
    );
    assert_eq!(c.evicted(), 1000);
    assert_eq!(c.surviving("soon", 500) + c.surviving("later", 500), 0);
    assert_eq!(c.surviving("keep", 500), 500);
    assert_eq!(c.cmd(&["DBSIZE"]).i(), 500 + more as i64);
}

/// With an LFU policy the keys used least often go, and how often a key has
/// been used can be asked.
#[test]
fn allkeys_lfu_keeps_what_is_used_often() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lfu"]);
    let mut c = server.conn();
    let limit = c.limit_to(5 * MB);
    let value = value();

    for i in 0..100 {
        assert!(c.cmd(&["SET", &format!("busy{i}"), &value]).ok());
    }
    // Used often: the count is logarithmic, so often means often.
    for _ in 0..300 {
        for i in 0..100 {
            c.cmd(&["GET", &format!("busy{i}")]);
        }
    }
    assert!(c.cmd(&["SET", "idle", &value]).ok());
    let (busy, idle) = (
        c.cmd(&["OBJECT", "FREQ", "busy0"]).i(),
        c.cmd(&["OBJECT", "FREQ", "idle"]).i(),
    );
    assert!(busy > idle && idle >= 5, "busy {busy}, idle {idle}");
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "busy0"])
            .s()
            .starts_with("ERR An LFU maxmemory policy is selected")
    );
    assert_eq!(c.cmd(&["OBJECT", "FREQ", "nothere"]), V::Nil);

    for i in 0..8000 {
        let reply = c.cmd(&["SET", &format!("once{i}"), &value]);
        assert!(reply.ok(), "write {i} was refused: {reply:?}");
    }
    assert!(c.used_memory() <= limit + MB);
    c.lift_the_limit();
    assert!(c.evicted() > 2000);
    let busy = c.surviving("busy", 100);
    assert!(busy >= 95, "only {busy} of 100 busy keys are left");
}

/// A set of keys read again and again outlives a stream of keys written
/// once and never read, under `allkeys-lfu`: what goes is what was not read.
/// The keys looked at for an eviction were a run of buckets from a random
/// one, and in time the runs held nothing but read keys, of which one went:
/// at a larger size of this, a quarter of the read keys went (Redis 8.10
/// keeps 96% of them).
#[test]
fn allkeys_lfu_keeps_a_read_set_under_a_stream_of_new_keys() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lfu"]);
    let mut c = server.conn();
    // Room for about 3,800 keys of 1 KB, of which the read set is a third.
    c.limit_to(4 * MB);
    let value = value();
    const READ: usize = 1_200;
    for i in 0..READ {
        assert!(c.cmd(&["SET", &format!("read{i}"), &value]).ok());
    }
    // Each new key followed by a read of one of the set, picked at random.
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    for i in 0..16_000 {
        let reply = c.cmd(&["SET", &format!("once{i}"), &value]);
        assert!(reply.ok(), "write {i} was refused: {reply:?}");
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        c.cmd(&["GET", &format!("read{}", x % READ as u64)]);
    }
    c.lift_the_limit();
    assert!(c.evicted() > 10_000, "{} evicted", c.evicted());
    let left = c.surviving("read", READ);
    assert!(
        left >= READ * 88 / 100,
        "only {left} of {READ} read keys are left"
    );
}

/// What a master evicts, its replicas delete: an eviction is sent to them
/// like any other deletion.
#[test]
fn evictions_reach_replicas() {
    // The backlog Redis keeps by default: it is counted in what is in use,
    // and the 64 MB KiviDB keeps would not fit under the limit below.
    let master = Server::start(&[
        "--maxmemory-policy",
        "allkeys-random",
        "--repl-backlog-size",
        "1048576",
    ]);
    let replica = Server::start(&[]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while r.info("replication", "master_link_status") != "up" {
        assert!(Instant::now() < deadline, "the replica did not connect");
        std::thread::sleep(Duration::from_millis(50));
    }

    m.limit_to(4 * MB);
    let value = value();
    for i in 0..8000 {
        let reply = m.cmd(&["SET", &format!("k{i}"), &value]);
        assert!(reply.ok(), "write {i} was refused: {reply:?}");
    }
    m.lift_the_limit();
    let evicted = m.evicted();
    assert!(evicted > 2000, "only {evicted} keys were evicted");
    assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1);

    // The replica has no limit of its own, and evicted nothing itself.
    assert_eq!(r.evicted(), 0);
    let keys = m.cmd(&["DBSIZE"]).i();
    assert_eq!(keys, 8000 - evicted);
    assert_eq!(r.cmd(&["DBSIZE"]).i(), keys);
    for i in (0..8000).step_by(97) {
        let key = format!("k{i}");
        assert_eq!(
            m.cmd(&["EXISTS", &key]),
            r.cmd(&["EXISTS", &key]),
            "{key} is on one and not the other"
        );
    }
}

/// A policy the server does not know is not a server that starts.
#[test]
fn an_unknown_policy_is_refused_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir.path())
        .args([
            "--port",
            &free_port().to_string(),
            "--maxmemory-policy",
            "allkeys-mru",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let said = String::from_utf8_lossy(&output.stderr).to_string()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("maxmemory-policy"), "{said}");
}

/// The limit is on what clients may add, not on what the server already
/// holds: a dataset larger than `maxmemory` is loaded whole at startup — the
/// append-only file replayed without a write of it being refused or a key
/// evicted to make room for the next.
#[test]
fn what_is_on_disk_is_loaded_whatever_the_limit() {
    let value = value();
    let keys = 4000;
    // A limit that an empty server is well under and this dataset — some
    // 5 MB — is well over.
    let (dir, limit) = {
        let server = Server::start(&["--aof"]);
        let mut c = server.conn();
        let limit = c.used_memory() + 2 * MB;
        for i in 0..keys {
            assert!(c.cmd(&["SET", &format!("k{i}"), &value]).ok());
        }
        assert!(c.used_memory() > limit + MB);
        // Killed, not shut down: the next start has the log to replay, not
        // a snapshot to load. The log is synced every second.
        std::thread::sleep(Duration::from_millis(2500));
        (server.kill_keeping_its_files(), limit.to_string())
    };

    for policy in ["noeviction", "allkeys-random"] {
        let server = Server::start_in(
            dir.clone(),
            &["--aof", "--maxmemory", &limit, "--maxmemory-policy", policy],
        );
        let mut c = server.conn();
        if policy == "noeviction" {
            assert_eq!(c.cmd(&["DBSIZE"]).i(), keys);
            assert_eq!(c.evicted(), 0);
            // The limit is there for what comes next.
            let reply = c.cmd(&["SET", "one-more", &value]);
            assert!(reply.s().starts_with("OOM"), "{reply:?}");
            // For the next round: what is on disk is still everything.
            let _ = server.kill_keeping_its_files();
        } else {
            // Nothing was evicted while loading: every key was there when
            // the first client arrived. The limit applies from that client's
            // first command — whatever the command, as in Redis — so what is
            // counted is what is left and what that eviction removed, and
            // together they are everything.
            let before = c.evicted();
            let left = c.cmd(&["DBSIZE"]).i();
            let after = c.evicted();
            assert!(
                before <= keys - left && keys - left <= after,
                "{left} of {keys} keys are left, {before} to {after} were evicted"
            );
            assert!(after > 500 && after < keys, "{after} evicted");
            let reply = c.cmd(&["SET", "one-more", &value]);
            assert!(reply.ok(), "{reply:?}");
            c.lift_the_limit();
            assert_eq!(c.cmd(&["DBSIZE"]).i(), keys + 1 - c.evicted());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// At its limit a server frees a block for every block it takes, and what
/// the slabs hold beyond the blocks in them is memory the process holds and
/// cannot use: it stays small (#202). Used again only once a quarter of
/// them was free, the slabs settled about 14% (1 KB values) and 25%
/// (100-byte values) above what was in them.
#[test]
fn at_the_limit_the_slabs_stay_full() {
    // (value size, room under the limit, keys written): about four times
    // what fits.
    for (size, room, keys) in [(1000, 16 * MB, 64_000), (100, 4 * MB, 128_000)] {
        let server = Server::start(&["--maxmemory-policy", "allkeys-random"]);
        let mut c = server.conn();
        c.limit_to(room);
        let value = "v".repeat(size);
        // Pipelined, a thousand at a time; the keys evicted are spread over
        // the slabs at random.
        for batch in 0..keys / 1000 {
            let mut buf = Vec::new();
            for i in 0..1000 {
                let key = format!("k{}", batch * 1000 + i);
                buf.extend_from_slice(
                    format!(
                        "*3\r\n$3\r\nSET\r\n${}\r\n{key}\r\n${size}\r\n{value}\r\n",
                        key.len()
                    )
                    .as_bytes(),
                );
            }
            c.writer.write_all(&buf).unwrap();
            for _ in 0..1000 {
                let reply = c.read();
                assert!(reply.ok(), "{reply:?}");
            }
        }
        let evicted = c.evicted();
        assert!(evicted > keys as i64 / 2, "{evicted} evicted of {keys}");
        let slabs: i64 = c.info("memory", "value_slab_bytes").parse().unwrap();
        let live: i64 = c.info("memory", "value_slab_live_bytes").parse().unwrap();
        assert!(
            slabs - live <= live / 25 + 256 * KB,
            "values of {size} bytes: {slabs} bytes of slabs for {live} bytes in them"
        );
    }
}

/// `RESTORE ... IDLETIME` and `FREQ` give the restored key the standing it
/// had where it was dumped (#21). They were read and thrown away.
#[test]
fn restore_keeps_a_keys_idle_time_or_frequency() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "foo", "bar"]).ok());
    let payload = c.dump("foo");
    c.cmd(&["DEL", "foo"]);
    // Older than the server: a key can have been idle for longer than this
    // one has been up.
    assert!(c.restore("foo", &payload, &["IDLETIME", "1000"]).ok());
    let idle = c.cmd(&["OBJECT", "IDLETIME", "foo"]).i();
    assert!((1000..=1010).contains(&idle), "idle {idle}");
    assert_eq!(c.cmd(&["GET", "foo"]).s(), "bar");
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
        "a read uses it"
    );

    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lfu"])
            .ok()
    );
    c.cmd(&["DEL", "foo"]);
    assert!(c.restore("foo", &payload, &["FREQ", "100"]).ok());
    let freq = c.cmd(&["OBJECT", "FREQ", "foo"]).i();
    // 99 if a minute turned between the two: the count decays by one a minute.
    assert!((99..=100).contains(&freq), "freq {freq}");

    for (extra, error) in [
        (
            &["IDLETIME", "-1"][..],
            "ERR Invalid IDLETIME value, must be >= 0",
        ),
        (
            &["FREQ", "256"],
            "ERR Invalid FREQ value, must be >= 0 and <= 255",
        ),
        (
            &["IDLETIME", "1", "FREQ", "1"],
            "ERR IDLETIME and FREQ cannot be set at the same time.",
        ),
        (&["IDLETIME"], "ERR syntax error"),
    ] {
        let mut args = vec!["REPLACE"];
        args.extend_from_slice(extra);
        assert_eq!(
            c.restore("foo", &payload, &args),
            V::Err(error.into()),
            "{extra:?}"
        );
    }
}

/// By default (`key-access-tracking no`) a key's idle time is not kept under
/// `noeviction`: 0. `CONFIG SET` can turn it on and off, and only a value that
/// is yes or no is taken.
#[test]
fn key_access_tracking_is_off_by_default() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let get = |c: &mut Conn, name: &str| match c.cmd(&["CONFIG", "GET", name]) {
        V::Arr(row) => row[1].s().to_string(),
        other => panic!("{other:?}"),
    };
    assert_eq!(get(&mut c, "maxmemory-policy"), "noeviction");
    assert_eq!(get(&mut c, "key-access-tracking"), "no");
    assert!(c.cmd(&["SET", "untracked", "bar"]).ok());
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(c.cmd(&["OBJECT", "IDLETIME", "untracked"]).i(), 0);
    assert!(
        c.cmd(&["CONFIG", "SET", "key-access-tracking", "maybe"])
            .is_err()
    );
    assert!(c.cmd(&["CONFIG", "SET", "key-access-tracking", "yes"]).ok());
    assert_eq!(get(&mut c, "key-access-tracking"), "yes");
    assert!(c.cmd(&["CONFIG", "SET", "key-access-tracking", "no"]).ok());
    assert_eq!(get(&mut c, "key-access-tracking"), "no");
}

/// With `key-access-tracking yes`, a key's idle time is kept under
/// `noeviction` too, and only a use of the key resets it: not `TTL`, `TYPE`,
/// `EXISTS` or `OBJECT` (#21).
#[test]
fn key_access_tracking_keeps_idle_time_under_noeviction() {
    let get = |c: &mut Conn, name: &str| match c.cmd(&["CONFIG", "GET", name]) {
        V::Arr(row) => row[1].s().to_string(),
        other => panic!("{other:?}"),
    };

    let server = Server::start(&["--key-access-tracking", "yes"]);
    let mut c = server.conn();
    assert_eq!(get(&mut c, "maxmemory-policy"), "noeviction");
    assert_eq!(get(&mut c, "key-access-tracking"), "yes");
    assert!(c.cmd(&["SET", "foo", "bar"]).ok());
    assert!(c.cmd(&["SET", "other", "bar"]).ok());
    std::thread::sleep(Duration::from_millis(2100));
    for command in ["TTL", "PTTL", "TYPE", "EXISTS", "EXPIRETIME"] {
        assert!(!c.cmd(&[command, "foo"]).is_err(), "{command}");
    }
    c.cmd(&["OBJECT", "ENCODING", "foo"]);
    let idle = c.cmd(&["OBJECT", "IDLETIME", "foo"]).i();
    assert!(idle >= 2, "idle {idle} after TTL, TYPE, EXISTS and OBJECT");

    assert_eq!(c.cmd(&["TOUCH", "foo"]).i(), 1);
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
        "TOUCH uses it"
    );
    c.cmd(&["GET", "other"]);
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "other"]).i() < 2,
        "GET uses it"
    );
    // As in Redis 8.10.2: no count under a policy that is not LFU, and a
    // missing key has neither.
    assert!(
        c.cmd(&["OBJECT", "FREQ", "foo"])
            .s()
            .starts_with("ERR An LFU maxmemory policy is not selected")
    );
    assert_eq!(c.cmd(&["OBJECT", "IDLETIME", "nokey"]), V::Nil);
}

/// `CLIENT NO-TOUCH` keeps the client's reads from counting as a use of
/// the keys they find — `TOUCH` still touches, and its writes count as
/// uses — until `NO-TOUCH OFF` or `RESET`, under either I/O model (#566).
#[test]
fn client_no_touch_leaves_a_keys_use_alone() {
    let models: &[&str] = if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    };
    for &model in models {
        let server = Server::start(&["--io-model", model, "--key-access-tracking", "yes"]);
        let mut c = server.conn();
        let mut other = server.conn();
        assert!(c.cmd(&["SET", "foo", "bar"]).ok());
        assert_eq!(c.cmd(&["RPUSH", "sorted", "2", "1"]).i(), 2);
        std::thread::sleep(Duration::from_millis(2100));
        assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 2, "{model}");

        assert!(c.cmd(&["CLIENT", "NO-TOUCH", "ON"]).ok());
        // A `SORT` that stores nothing is a read, as in Redis.
        assert!(matches!(c.cmd(&["SORT", "sorted"]), V::Arr(_)));
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "sorted"]).i() >= 2,
            "{model}: a no-touch SORT is no use"
        );
        // What Redis calls the `T` flag, in `CLIENT INFO` and `CLIENT LIST`.
        assert!(c.cmd(&["CLIENT", "INFO"]).s().contains("flags=T"));
        assert!(c.cmd(&["CLIENT", "LIST"]).s().contains("flags=T"));

        // Its reads are no use of the key; `TOUCH` still touches, as in
        // Redis.
        assert_eq!(c.cmd(&["GET", "foo"]).s(), "bar");
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 2,
            "{model}: a no-touch read is no use"
        );
        assert_eq!(c.cmd(&["TOUCH", "foo"]).i(), 1);
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
            "{model}: but a no-touch TOUCH touches"
        );
        std::thread::sleep(Duration::from_millis(2100));

        // Its writes count as uses: a key one makes is born used, not at
        // the start of time, and a key it writes is used all the same.
        assert!(c.cmd(&["SET", "made", "1"]).ok());
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "made"]).i() < 2,
            "{model}: a key a no-touch client makes is born used"
        );
        assert!(c.cmd(&["SET", "foo", "baz"]).ok());
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
            "{model}: and a write is a use of it"
        );

        // `SET`s inside a transaction count the same — the EXEC fast
        // path.
        std::thread::sleep(Duration::from_millis(2100));
        assert_eq!(c.cmd(&["MULTI"]).s(), "OK");
        assert_eq!(c.cmd(&["SET", "execmade", "1"]).s(), "QUEUED");
        assert_eq!(c.cmd(&["SET", "foo", "qux"]).s(), "QUEUED");
        assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)));
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "execmade"]).i() < 2,
            "{model}"
        );
        assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2, "{model}");

        // A `CLIENT` queued inside a transaction takes hold with what is
        // queued after it: here the flag drops, and the `GET` is a use.
        std::thread::sleep(Duration::from_millis(2100));
        assert_eq!(c.cmd(&["MULTI"]).s(), "OK");
        assert_eq!(c.cmd(&["CLIENT", "NO-TOUCH", "OFF"]).s(), "QUEUED");
        assert_eq!(c.cmd(&["GET", "foo"]).s(), "QUEUED");
        assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)));
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
            "{model}: a queued NO-TOUCH OFF takes hold mid-EXEC"
        );
        // And one queued ON holds for the commands after the `EXEC`.
        assert_eq!(c.cmd(&["MULTI"]).s(), "OK");
        assert_eq!(c.cmd(&["CLIENT", "NO-TOUCH", "ON"]).s(), "QUEUED");
        assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)));
        // No `CLIENT` before the `GET`: that would read the flag back itself.
        std::thread::sleep(Duration::from_millis(2100));
        assert_eq!(c.cmd(&["GET", "foo"]).s(), "qux");
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 2,
            "{model}: a queued NO-TOUCH ON holds after the EXEC"
        );
        assert!(c.cmd(&["CLIENT", "INFO"]).s().contains("flags=T"));

        // Under LFU its reads count nothing, while a key it makes is born
        // at the initial count and a key it writes is counted: at a count
        // of 5 the next use always rises.
        assert!(
            c.cmd(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lfu"])
                .ok()
        );
        assert!(c.cmd(&["SET", "counted", "1"]).ok());
        assert_eq!(
            c.cmd(&["OBJECT", "FREQ", "counted"]).i(),
            5,
            "{model}: born at the initial count"
        );
        for _ in 0..5 {
            c.cmd(&["GET", "counted"]);
        }
        assert_eq!(
            c.cmd(&["OBJECT", "FREQ", "counted"]).i(),
            5,
            "{model}: its reads do not count"
        );
        assert!(c.cmd(&["SET", "counted", "2"]).ok());
        assert_eq!(
            c.cmd(&["OBJECT", "FREQ", "counted"]).i(),
            6,
            "{model}: but its writes do"
        );
        assert!(c.cmd(&["SET", "counted2", "1"]).ok());
        assert_eq!(other.cmd(&["GET", "counted2"]).s(), "1");
        assert_eq!(
            c.cmd(&["OBJECT", "FREQ", "counted2"]).i(),
            6,
            "{model}: and another client's reads still do"
        );
        // Under an LRU policy too, a key it makes is born used, not taken
        // for the oldest key there is.
        assert!(
            c.cmd(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lru"])
                .ok()
        );
        assert!(c.cmd(&["SET", "lru-made", "1"]).ok());
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "lru-made"]).i() < 2,
            "{model}: a key it makes under allkeys-lru is born used"
        );
        assert!(
            c.cmd(&["CONFIG", "SET", "maxmemory-policy", "noeviction"])
                .ok()
        );

        // Every other connection's commands still are uses.
        std::thread::sleep(Duration::from_millis(2100));
        assert_eq!(other.cmd(&["GET", "foo"]).s(), "qux");
        assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2, "{model}");
        std::thread::sleep(Duration::from_millis(2100));
        c.cmd(&["GET", "foo"]);
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 2,
            "{model}: still no use from the no-touch client"
        );

        // A script that may write counts its declared keys as used, under
        // NO-TOUCH as without — a key it makes is born used — while a
        // read-only script's are not.
        #[cfg(feature = "lua")]
        {
            c.cmd(&[
                "EVAL",
                "return redis.call('SET', KEYS[1], '9')",
                "1",
                "scripted",
            ]);
            assert!(
                c.cmd(&["OBJECT", "IDLETIME", "scripted"]).i() < 2,
                "{model}: a key a script makes is born used"
            );
            std::thread::sleep(Duration::from_millis(2100));
            c.cmd(&["EVAL", "return redis.call('GET', KEYS[1])", "1", "foo"]);
            assert!(
                c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
                "{model}: a script's declared keys count as used"
            );
            std::thread::sleep(Duration::from_millis(2100));
            c.cmd(&["EVAL_RO", "return redis.call('GET', KEYS[1])", "1", "foo"]);
            assert!(
                c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 2,
                "{model}: a read-only script's are not"
            );
        }

        // `RESET` puts it back, and `NO-TOUCH OFF` takes it off.
        assert_eq!(c.cmd(&["RESET"]).s(), "RESET");
        assert!(c.cmd(&["CLIENT", "INFO"]).s().contains("flags=N"));
        c.cmd(&["GET", "foo"]);
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
            "{model}: a use again after RESET"
        );
        assert!(c.cmd(&["CLIENT", "NO-TOUCH", "ON"]).ok());
        assert!(c.cmd(&["CLIENT", "NO-TOUCH", "OFF"]).ok());
        assert!(c.cmd(&["CLIENT", "INFO"]).s().contains("flags=N"));
        std::thread::sleep(Duration::from_millis(2100));
        c.cmd(&["GET", "foo"]);
        assert!(
            c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
            "{model}: a use again once it is off"
        );
    }
}

/// `RESTORE ... IDLETIME` and `FREQ`, and what `OBJECT IDLETIME` and `FREQ`
/// then say, with `key-access-tracking yes` under `noeviction`, as Redis 8.10.2 answers
/// them (#21). `IDLETIME` is kept; `FREQ` is a count, and there is none
/// without an LFU policy, so it is ignored, as Redis ignores it.
#[test]
fn restore_idle_time_and_frequency_under_noeviction_with_tracking_on() {
    let server = Server::start(&["--key-access-tracking", "yes"]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "foo", "bar"]).ok());
    let payload = c.dump("foo");
    c.cmd(&["DEL", "foo"]);

    assert!(c.restore("foo", &payload, &["IDLETIME", "1000"]).ok());
    let idle = c.cmd(&["OBJECT", "IDLETIME", "foo"]).i();
    assert!((1000..=1010).contains(&idle), "idle {idle}");
    assert_eq!(c.cmd(&["GET", "foo"]).s(), "bar");
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2,
        "a read uses it"
    );

    // FREQ under noeviction: accepted, not applied; the key is new.
    c.cmd(&["DEL", "foo"]);
    assert!(c.restore("foo", &payload, &["FREQ", "100"]).ok());
    assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2);

    // With an LFU policy it is the count, and there is no idle time.
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lfu"])
            .ok()
    );
    c.cmd(&["DEL", "foo"]);
    assert!(c.restore("foo", &payload, &["FREQ", "100"]).ok());
    let freq = c.cmd(&["OBJECT", "FREQ", "foo"]).i();
    // 99 if a minute turned between the two: the count decays by one a minute.
    assert!((99..=100).contains(&freq), "freq {freq}");
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "foo"])
            .s()
            .starts_with("ERR An LFU maxmemory policy is selected, idle time not tracked")
    );
    // IDLETIME under LFU is ignored: the key starts at the initial count.
    c.cmd(&["DEL", "foo"]);
    assert!(c.restore("foo", &payload, &["IDLETIME", "1000"]).ok());
    assert_eq!(c.cmd(&["OBJECT", "FREQ", "foo"]).i(), 5);
}

/// `CONFIG SET maxmemory-policy` between the LRU and LFU kinds at runtime:
/// what a key's word held for the other kind counts as nothing known (a
/// count of 5, an idle time as long as the server has run) until the key
/// is used again. Under an LRM policy only a write is a use.
#[test]
fn switching_between_lru_and_lfu_at_runtime_starts_each_key_afresh() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    let set_policy = |c: &mut Conn, policy: &str| {
        assert!(
            c.cmd(&["CONFIG", "SET", "maxmemory-policy", policy]).ok(),
            "{policy}"
        );
    };
    assert!(c.cmd(&["SET", "foo", "bar"]).ok());
    std::thread::sleep(Duration::from_millis(2100));
    assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 2);

    set_policy(&mut c, "allkeys-lfu");
    assert_eq!(
        c.cmd(&["OBJECT", "FREQ", "foo"]).i(),
        5,
        "a clock is no count"
    );
    for _ in 0..3 {
        c.cmd(&["GET", "foo"]);
    }
    let freq = c.cmd(&["OBJECT", "FREQ", "foo"]).i();
    assert!((6..=8).contains(&freq), "freq {freq} after three uses");
    // OBJECT, TYPE and EXISTS are not uses.
    c.cmd(&["TYPE", "foo"]);
    c.cmd(&["EXISTS", "foo"]);
    assert_eq!(c.cmd(&["OBJECT", "FREQ", "foo"]).i(), freq);
    // A value written over keeps its count, as in Redis.
    assert!(c.cmd(&["SET", "foo", "baz"]).ok());
    assert!(c.cmd(&["OBJECT", "FREQ", "foo"]).i() >= freq);

    set_policy(&mut c, "volatile-lru");
    let idle = c.cmd(&["OBJECT", "IDLETIME", "foo"]).i();
    assert!(idle >= 2, "a count is no clock: idle {idle}");
    c.cmd(&["GET", "foo"]);
    assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() < 2);

    set_policy(&mut c, "allkeys-lrm");
    assert!(c.cmd(&["SET", "bar", "1"]).ok());
    std::thread::sleep(Duration::from_millis(2100));
    c.cmd(&["GET", "bar"]);
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "bar"]).i() >= 2,
        "a read is no modification"
    );
    assert_eq!(c.cmd(&["INCR", "bar"]).i(), 2);
    assert!(c.cmd(&["OBJECT", "IDLETIME", "bar"]).i() < 2);
}

/// A command that finds a key it does not act on leaves the key as it was:
/// its LFU count and its time to live (#221). `GETDEL` of a key of another
/// type took the key out and put a new one in, which started at 5, as did
/// `MOVE` to a database that has the key, and `RENAME` of a key to itself.
/// Each looks the key up, a use of it, as Redis does. A key `MOVE` does move
/// keeps its count and its time to live, as its object does in Redis.
#[test]
fn a_key_left_where_it_was_keeps_its_count() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lfu"]);
    let mut c = server.conn();
    // Every use counted, nothing decays: the counts are exact.
    for (name, value) in [("lfu-log-factor", "0"), ("lfu-decay-time", "0")] {
        assert!(c.cmd(&["CONFIG", "SET", name, value]).ok(), "{name}");
    }
    let freq = |c: &mut Conn, key: &str| c.cmd(&["OBJECT", "FREQ", key]).i();
    let ttl_kept = |c: &mut Conn, key: &str| {
        let ttl = c.cmd(&["PTTL", key]).i();
        assert!(ttl > 50_000, "{key}: pttl {ttl}");
    };
    for key in ["h", "m", "r"] {
        assert_eq!(c.cmd(&["HSET", key, "f", "v"]).i(), 1);
        for _ in 0..20 {
            c.cmd(&["HGET", key, "f"]);
        }
        assert_eq!(c.cmd(&["PEXPIRE", key, "100000"]).i(), 1);
    }

    let before = freq(&mut c, "h");
    assert!(before > 20, "freq {before}");
    let refused = c.cmd(&["GETDEL", "h"]);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(freq(&mut c, "h"), before + 1, "GETDEL of a hash");
    ttl_kept(&mut c, "h");

    let before = freq(&mut c, "m");
    assert!(c.cmd(&["SELECT", "1"]).ok());
    assert!(c.cmd(&["SET", "m", "there"]).ok());
    assert!(c.cmd(&["SELECT", "0"]).ok());
    assert_eq!(c.cmd(&["MOVE", "m", "1"]).i(), 0);
    assert_eq!(
        freq(&mut c, "m"),
        before + 1,
        "MOVE to a database that has it"
    );
    ttl_kept(&mut c, "m");
    assert!(c.cmd(&["SELECT", "1"]).ok());
    assert_eq!(c.cmd(&["DEL", "m"]).i(), 1);
    assert!(c.cmd(&["SELECT", "0"]).ok());
    assert_eq!(c.cmd(&["MOVE", "m", "1"]).i(), 1);
    assert_eq!(c.cmd(&["EXISTS", "m"]).i(), 0);
    assert!(c.cmd(&["SELECT", "1"]).ok());
    assert_eq!(freq(&mut c, "m"), before + 2, "MOVE");
    ttl_kept(&mut c, "m");
    assert_eq!(c.cmd(&["HGET", "m", "f"]).s(), "v");
    assert!(c.cmd(&["SELECT", "0"]).ok());

    let before = freq(&mut c, "r");
    assert!(c.cmd(&["RENAME", "r", "r"]).ok());
    // Named twice, so counted twice (see `each_command_family_uses_its_keys_once`).
    assert_eq!(freq(&mut c, "r"), before + 2, "RENAME to itself");
    ttl_kept(&mut c, "r");
    assert!(c.cmd(&["RENAME", "nothere", "nothere"]).is_err());
}

/// Which commands are a use of which keys, family by family: each command
/// that reads or writes a key counts once (LFU, every use counted:
/// `lfu-log-factor 0`), and what only asks about a key never does. The use
/// is written by the command's own lookup of its key; these are the counts
/// it had when it was written after the command, by a second lookup.
#[test]
fn each_command_family_uses_its_keys_once() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lfu"]);
    let mut c = server.conn();
    for (name, value) in [("lfu-log-factor", "0"), ("lfu-decay-time", "0")] {
        assert!(c.cmd(&["CONFIG", "SET", name, value]).ok(), "{name}");
    }
    type Case<'a> = (
        &'a [&'a [&'a str]],
        &'a [&'a [&'a str]],
        &'a [(&'a str, i64)],
    );
    let cases: &[Case] = &[
        // strings
        (&[&["SET", "a", "1"]], &[&["GET", "a"]], &[("a", 1)]),
        (&[&["SET", "a", "1"]], &[&["SET", "a", "2"]], &[("a", 1)]),
        (
            &[&["SET", "a", "1", "EX", "100"]],
            &[&["SET", "a", "2", "EX", "100"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["SET", "a", "2", "NX"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["SET", "a", "2", "GET"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["SET", "a", "2", "BOGUS"]],
            &[("a", 1)],
        ),
        (&[&["SET", "a", "1"]], &[&["GETSET", "a", "2"]], &[("a", 1)]),
        (
            &[&["SET", "a", "1"]],
            &[&["SETEX", "a", "100", "2"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["GETEX", "a", "EX", "100"]],
            &[("a", 1)],
        ),
        (&[&["SET", "a", "1"]], &[&["INCR", "a"]], &[("a", 1)]),
        (&[&["SET", "a", "x"]], &[&["INCR", "a"]], &[("a", 1)]),
        (
            &[&["SET", "a", "1"]],
            &[&["INCRBYFLOAT", "a", "1.5"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "hello"]],
            &[&["APPEND", "a", "!"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "hello"]],
            &[&["SETRANGE", "a", "1", "E"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "1"], &["SET", "b", "1"]],
            &[&["MGET", "a", "b", "zz"]],
            &[("a", 1), ("b", 1)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["MSET", "a", "2", "b", "3"]],
            &[("a", 1)],
        ),
        // Named twice, used twice, as Redis counts each lookup; INCR looks
        // its key up twice and names it once.
        (&[&["SET", "a", "1"]], &[&["MGET", "a", "a"]], &[("a", 2)]),
        (
            &[&["SADD", "a", "x"]],
            &[&["SUNION", "a", "a"]],
            &[("a", 2)],
        ),
        (
            &[&["RPUSH", "a", "x", "y"]],
            &[&["LMOVE", "a", "a", "LEFT", "RIGHT"]],
            &[("a", 2)],
        ),
        (&[&["SET", "a", "1"]], &[&["STRLEN", "a"]], &[("a", 1)]),
        (
            &[&["SET", "a", "1"]],
            &[&["SETBIT", "a", "3", "1"]],
            &[("a", 1)],
        ),
        (&[&["PFADD", "a", "x"]], &[&["PFCOUNT", "a"]], &[("a", 1)]),
        // collections
        (
            &[&["RPUSH", "a", "x"]],
            &[&["LPUSH", "a", "y"]],
            &[("a", 1)],
        ),
        (
            &[&["RPUSH", "a", "x"]],
            &[&["LRANGE", "a", "0", "-1"]],
            &[("a", 1)],
        ),
        (
            &[&["RPUSH", "a", "x", "y"], &["RPUSH", "b", "z"]],
            &[&["LMOVE", "a", "b", "LEFT", "RIGHT"]],
            &[("a", 1), ("b", 1)],
        ),
        (&[&["SET", "a", "1"]], &[&["LPUSH", "a", "x"]], &[("a", 1)]),
        (
            &[&["HSET", "a", "f", "1"]],
            &[&["HGET", "a", "f"]],
            &[("a", 1)],
        ),
        (
            &[&["HSET", "a", "f", "1"]],
            &[&["HINCRBY", "a", "f", "2"]],
            &[("a", 1)],
        ),
        (
            &[&["SADD", "a", "x"]],
            &[&["SISMEMBER", "a", "x"]],
            &[("a", 1)],
        ),
        (
            &[
                &["SADD", "a", "x"],
                &["SADD", "b", "x"],
                &["SADD", "d", "q"],
            ],
            &[&["SINTERSTORE", "d", "a", "b"]],
            &[("a", 1), ("b", 1), ("d", 1)],
        ),
        (
            &[&["ZADD", "a", "1", "x"]],
            &[&["ZINCRBY", "a", "2", "x"]],
            &[("a", 1)],
        ),
        (
            &[&["ZADD", "a", "1", "x"]],
            &[&["ZRANGE", "a", "0", "-1"]],
            &[("a", 1)],
        ),
        (
            &[&["XADD", "a", "*", "f", "1"]],
            &[&["XRANGE", "a", "-", "+"]],
            &[("a", 1)],
        ),
        // keys
        (
            &[&["SET", "a", "1"]],
            &[&["EXPIRE", "a", "100"]],
            &[("a", 1)],
        ),
        (
            &[&["SET", "a", "1", "EX", "100"]],
            &[&["PERSIST", "a"]],
            &[("a", 1)],
        ),
        (&[&["SET", "a", "1"]], &[&["PERSIST", "a"]], &[("a", 1)]),
        (
            &[&["SET", "a", "1"], &["SET", "b", "1"]],
            &[&["TOUCH", "a", "b"]],
            &[("a", 1), ("b", 1)],
        ),
        (&[&["SET", "a", "1"]], &[&["DUMP", "a"]], &[("a", 1)]),
        (
            &[&["SET", "a", "1"], &["SET", "b", "2"]],
            &[&["COPY", "a", "b", "REPLACE"]],
            &[("a", 1), ("b", 1)],
        ),
        (
            &[&["RPUSH", "a", "2", "1"], &["SET", "w_1", "1"]],
            &[&["SORT", "a", "BY", "w_*"]],
            &[("a", 1), ("w_1", 0)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["MEMORY", "USAGE", "a"]],
            &[("a", 1)],
        ),
        // transactions, the plain one and the one under WATCH alike
        (
            &[&["SET", "a", "1"]],
            &[&["MULTI"], &["SET", "a", "2"], &["GET", "a"], &["EXEC"]],
            &[("a", 2)],
        ),
        (
            &[&["SET", "a", "1"]],
            &[&["WATCH", "a"], &["MULTI"], &["SET", "a", "2"], &["EXEC"]],
            &[("a", 1)],
        ),
        // only asking
        (
            &[&["SET", "a", "1"]],
            &[&["OBJECT", "ENCODING", "a"]],
            &[("a", 0)],
        ),
        (&[&["SET", "a", "1"]], &[&["TYPE", "a"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["TTL", "a"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["EXPIRETIME", "a"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["EXISTS", "a"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["SCAN", "0"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["KEYS", "*"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["RANDOMKEY"]], &[("a", 0)]),
        (&[&["SET", "a", "1"]], &[&["GET", "zz"]], &[("a", 0)]),
    ];
    for (setup, commands, keys) in cases {
        c.cmd(&["FLUSHALL"]);
        for command in *setup {
            c.cmd(command);
        }
        let before: Vec<i64> = keys
            .iter()
            .map(|(k, _)| c.cmd(&["OBJECT", "FREQ", k]).i())
            .collect();
        for command in *commands {
            c.cmd(command);
        }
        for ((key, uses), before) in keys.iter().zip(before) {
            let after = c.cmd(&["OBJECT", "FREQ", key]).i();
            assert_eq!(after - before, *uses, "{key} after {commands:?}");
        }
    }

    // Under an LRU policy, the same lookups reset the idle time.
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lru"])
            .ok()
    );
    c.cmd(&["FLUSHALL"]);
    let families: &[&[&str]] = &[
        &["GET", "s"],
        &["SET", "s2", "x"],
        &["INCR", "n"],
        &["APPEND", "s3", "!"],
        &["LPUSH", "l", "y"],
        &["HGET", "h", "f"],
        &["SADD", "t", "y"],
        &["ZSCORE", "z", "x"],
        &["EXPIRE", "s4", "100"],
    ];
    for setup in [
        &["SET", "s", "x"][..],
        &["SET", "s2", "x"],
        &["SET", "n", "1"],
        &["SET", "s3", "x"],
        &["SET", "s4", "x"],
        &["SET", "q", "x"],
        &["RPUSH", "l", "x"],
        &["HSET", "h", "f", "1"],
        &["SADD", "t", "x"],
        &["ZADD", "z", "1", "x"],
    ] {
        c.cmd(setup);
    }
    std::thread::sleep(Duration::from_millis(2100));
    for command in families {
        c.cmd(command);
        let idle = c.cmd(&["OBJECT", "IDLETIME", command[1]]).i();
        assert!(idle < 2, "idle {idle} after {command:?}");
    }
    for command in [&["TYPE", "q"][..], &["TTL", "q"], &["EXISTS", "q"]] {
        c.cmd(command);
    }
    assert!(
        c.cmd(&["OBJECT", "IDLETIME", "q"]).i() >= 2,
        "only asked about"
    );
}

// ── Snapshots (#284) ──────────────────────────────────────────────────────────
//
// A snapshot captures the dataset at one instant and writes it out after:
// it holds each string's entry, and a key written over, deleted or evicted
// meanwhile stays allocated until the snapshot has written it. That is
// memory evicting keys does not give back (in Redis it is the forked
// child's, outside `used_memory`). Counted against `maxmemory`, each write
// during a snapshot evicted a key to no effect, and the next, until nearly
// every key was gone. The servers here stop each snapshot once it has
// captured the dataset (`failpoint.snapshot-writing.<n>` in their
// directory), for as long as the test needs.

/// Keys of 8 KB values: kept on their own, not in the key's entry, as in
/// the report.
const SNAPSHOT_KEYS: usize = 3000;

fn big_value(fill: char) -> String {
    std::iter::repeat_n(fill, 8 * 1024).collect()
}

impl Server {
    /// One whose snapshots stop once they have captured the dataset.
    fn start_holding_snapshots(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        Self::start_in_env(
            dir,
            extra,
            &[("KIVIDB_TEST_FAILPOINTS", "snapshot-writing")],
        )
    }

    /// Wait for the `n`th snapshot to have captured the dataset and
    /// stopped. Removing the file returned lets it go on.
    fn snapshot_held(&self, n: u32) -> PathBuf {
        let path = self.dir.join(format!("failpoint.snapshot-writing.{n}"));
        let deadline = Instant::now() + Duration::from_secs(30);
        while !path.exists() {
            assert!(Instant::now() < deadline, "no snapshot reached {path:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
        path
    }
}

impl Conn {
    fn not_counted(&mut self) -> i64 {
        self.info("memory", "mem_not_counted_for_evict")
            .parse()
            .unwrap()
    }

    /// What is not counted against `maxmemory` besides the replication
    /// backlog, which stays (`mem_replication_backlog`): what is on its way
    /// somewhere, and left out only while it is.
    fn not_counted_besides_the_backlog(&mut self) -> i64 {
        let fields = self.memory_fields(&["mem_not_counted_for_evict", "mem_replication_backlog"]);
        fields[0] - fields[1]
    }

    /// Fill `s0 ..` with 8 KB values, and limit the server to 4 MB more
    /// than it then uses.
    fn fill_to_the_limit(&mut self) -> i64 {
        let value = big_value('a');
        for i in 0..SNAPSHOT_KEYS {
            assert!(self.cmd(&["SET", &format!("s{i}"), &value]).ok());
        }
        self.limit_to(4 * MB)
    }

    /// While a snapshot holds every key: write over every one, a tenth of
    /// them deleted first. Not a key is evicted for it, and nothing is
    /// refused: what the snapshot holds is not counted.
    fn write_over_everything(&mut self) {
        let value = big_value('b');
        for i in 0..SNAPSHOT_KEYS / 10 {
            assert_eq!(self.cmd(&["DEL", &format!("s{i}")]).i(), 1);
        }
        for i in 0..SNAPSHOT_KEYS {
            let reply = self.cmd(&["SET", &format!("s{i}"), &value]);
            assert!(reply.ok(), "write {i} was refused: {reply:?}");
        }
        assert_eq!(self.evicted(), 0, "keys were evicted for the snapshot");
        let held = self.not_counted();
        assert!(
            held > 16 * MB,
            "the snapshot holds 24 MB of values written over; {held} bytes are not counted"
        );
    }

    /// Once the snapshot is written: what it held is freed, nothing is left
    /// uncounted, and the server is under its limit with every key.
    fn snapshot_let_go(&mut self, limit: i64) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let held = self.not_counted_besides_the_backlog();
            if held == 0 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{held} bytes are still not counted"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let used = self.used_memory();
        assert!(
            used <= limit,
            "{used} bytes used, over the limit of {limit}"
        );
        assert_eq!(self.evicted(), 0);
        assert_eq!(self.cmd(&["DBSIZE"]).i(), SNAPSHOT_KEYS as i64);
        assert_eq!(self.cmd(&["GET", "s0"]).s(), big_value('b'));
    }

    fn wait_for(&mut self, section: &str, field: &str, value: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.info(section, field) != value {
            assert!(Instant::now() < deadline, "{field} never became {value}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn writes_during_a_bgsave_evict_nothing_that_fits() {
    let server = Server::start_holding_snapshots(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    let limit = c.fill_to_the_limit();
    assert_eq!(c.cmd(&["BGSAVE"]).s(), "Background saving started");
    let held = server.snapshot_held(1);
    c.write_over_everything();
    std::fs::remove_file(held).unwrap();
    c.wait_for("persistence", "rdb_bgsave_in_progress", "0");
    assert_eq!(c.info("persistence", "rdb_last_bgsave_status"), "ok");
    c.snapshot_let_go(limit);
}

#[test]
fn writes_during_an_aof_rewrite_evict_nothing_that_fits() {
    let server = Server::start_holding_snapshots(&["--maxmemory-policy", "allkeys-lru", "--aof"]);
    let mut c = server.conn();
    let limit = c.fill_to_the_limit();
    assert!(c.cmd(&["BGREWRITEAOF"]).s().contains("rewriting started"));
    let held = server.snapshot_held(1);
    c.write_over_everything();
    std::fs::remove_file(held).unwrap();
    c.wait_for("persistence", "aof_rewrite_in_progress", "0");
    c.snapshot_let_go(limit);
}

/// #848. A snapshot encodes every value that is not a string into buffers
/// as it captures the dataset, with writes held. Those bytes are in
/// `used_memory` from the first element encoded, and were counted as not
/// to be evicted for only once the capture was done: for as long as it
/// took, `used_memory - mem_not_counted_for_evict` (what `maxmemory` is
/// measured against, and what monitoring and autoscalers read) was high by
/// the size of the encoded collections. Here the capture is held once it
/// has laid everything out (`snapshot-captured`). The two numbers move
/// together and once the snapshot is written nothing stays uncounted.
/// Each spill writer has an 8 MiB buffer budget (#825). Wait for room in
/// its queue to make that bound independent of disk speed.
#[test]
fn what_a_capture_lays_out_is_not_counted_as_it_is_made() {
    // Roughly 30 MB but below the split threshold, even on a large machine.
    check_list_capture_memory(120, 250, 1);
}

#[test]
fn a_split_list_stays_within_the_capture_workers_buffer_budget() {
    // This one list can use up to four workers. Its 60 MB of payload
    // exceeds even their combined budget, catching a full extra copy.
    let slots = kividb::cpus::available_parallelism().map_or(1, |n| n.get().min(8));
    let workers = if slots < 4 { 1 } else { slots.div_ceil(2) };
    check_list_capture_memory(300, 200, workers as i64);
}

fn check_list_capture_memory(batches: i64, width: usize, workers: i64) {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &[],
        &[(
            "KIVIDB_TEST_FAILPOINTS",
            "snapshot-captured,snapshot-spill-waits",
        )],
    );
    let mut c = server.conn();
    let element = "e".repeat(width);
    for batch in 1..=batches {
        let mut args = vec!["RPUSH", "big"];
        args.extend(std::iter::repeat_n(element.as_str(), 1000));
        assert_eq!(c.cmd(&args).i(), batch * 1000);
    }
    assert_eq!(c.not_counted(), 0);
    let before = c.used_memory() - c.not_counted();

    assert_eq!(c.cmd(&["BGSAVE"]).s(), "Background saving started");
    let held = server.dir.join("failpoint.snapshot-captured.1");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !held.exists() {
        assert!(Instant::now() < deadline, "no capture reached {held:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    let used = c.used_memory();
    let not_counted = c.not_counted();
    let counted = used - not_counted;
    // What the capture holds is in `used_memory` and in the other number:
    // its spill buffers, at most 8 MiB per worker (#825).
    assert!(
        (MB..=workers * 8 * MB + 64 * KB).contains(&not_counted),
        "{not_counted} bytes excluded from eviction for {workers} capture workers"
    );
    // What is counted is what it was: the list, once, and no more than a
    // little besides. Before, it read the encoded list over.
    assert!(
        counted < before + 4 * MB,
        "counted {counted} bytes during the capture, {before} before; {used} used, \
         {not_counted} not counted"
    );
    std::fs::remove_file(held).unwrap();
    c.wait_for("persistence", "rdb_bgsave_in_progress", "0");
    assert_eq!(c.info("persistence", "rdb_last_bgsave_status"), "ok");
    let deadline = Instant::now() + Duration::from_secs(20);
    while c.not_counted() != 0 {
        assert!(
            Instant::now() < deadline,
            "{} bytes are still not counted",
            c.not_counted()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(c.cmd(&["LLEN", "big"]).i(), batches * 1000);
}

/// The document order section of a snapshot (an index's documents' keys,
/// first written first) is laid out after the capture, as it is written:
/// what it holds, the numbers and ids copied at the capture and the list
/// of keys it sorts, is counted as not to be evicted for while it is, and
/// given back once it is written (`snapshot-order-section` holds the save
/// with the list made).
#[test]
fn the_document_order_a_save_lays_out_is_not_counted() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &[],
        &[("KIVIDB_TEST_FAILPOINTS", "snapshot-order-section")],
    );
    let mut c = server.conn();
    c.cmd(&[
        "FT.CREATE",
        "ix",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "d:",
        "SCHEMA",
        "t",
        "NUMERIC",
        "SORTABLE",
    ]);
    const DOCS: i64 = 200_000;
    for batch in 0..DOCS / 1000 {
        let mut buf = Vec::new();
        for i in 0..1000 {
            let key = format!("d:{}", batch * 1000 + i);
            buf.extend_from_slice(
                format!(
                    "*4\r\n$4\r\nHSET\r\n${}\r\n{key}\r\n$1\r\nt\r\n$1\r\n5\r\n",
                    key.len()
                )
                .as_bytes(),
            );
        }
        c.writer.write_all(&buf).unwrap();
        for _ in 0..1000 {
            c.read();
        }
    }
    assert_eq!(c.not_counted(), 0);
    // The index merges its NUMERIC list in the background after writes, and
    // a merge holds the list twice (some 3 MB here) until it ends: both
    // figures are read with the index quiet.
    let (before, _) = c.quiet_index_memory("ix");

    assert_eq!(c.cmd(&["BGSAVE"]).s(), "Background saving started");
    let held = server.dir.join("failpoint.snapshot-order-section.1");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !held.exists() {
        assert!(Instant::now() < deadline, "no save reached {held:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Deleted meanwhile: the save keeps their keys, and counts them.
    for i in 0..1000 {
        c.cmd(&["DEL", &format!("d:{i}")]);
    }
    let (counted, not_counted) = c.quiet_index_memory("ix");
    // At least the sorted list: a number and a key's pointer a document.
    assert!(
        not_counted >= DOCS * 24,
        "{not_counted} bytes not counted while the order section is written"
    );
    // Counted besides: the save's file buffer and the buffer it reads its
    // spilled pieces back into, a megabyte each, and a little room; well
    // short of what one structure of 16 bytes a document would add.
    const SAVE_BUFFERS: i64 = 2 * MB;
    assert!(
        counted < before + SAVE_BUFFERS + MB / 4,
        "counted {counted} bytes while the order section is written, {before} before"
    );
    std::fs::remove_file(held).unwrap();
    c.wait_for("persistence", "rdb_bgsave_in_progress", "0");
    assert_eq!(c.info("persistence", "rdb_last_bgsave_status"), "ok");
    let deadline = Instant::now() + Duration::from_secs(20);
    while c.not_counted() != 0 {
        assert!(
            Instant::now() < deadline,
            "{} bytes are still not counted",
            c.not_counted()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The sorted sets of `feeds` of 800 members each (Mastodon's home feeds,
/// #825).
fn load_feeds(c: &mut Conn, feeds: std::ops::Range<usize>) {
    for feed in feeds {
        let key = format!("feed:{feed}");
        let ids: Vec<String> = (0..800)
            .map(|m| (110_000_000_000_000_000u64 + (feed * 800 + m) as u64).to_string())
            .collect();
        let mut args = vec!["ZADD", key.as_str()];
        for id in &ids {
            args.push(id);
            args.push(id);
        }
        assert_eq!(c.cmd(&args).i(), 800);
    }
}

/// #825. A capture for `dump.kdb` lays the values that are not strings out
/// in 1 MiB buffers, each handed to a spill writer once full: 8 MiB of
/// buffers a capture thread. Held once the capture is done
/// (`snapshot-captured`; `snapshot-spill-waits` makes a full buffer wait
/// for the writer, so that the bound does not depend on the disk), the
/// capture holds at most that at 200 feeds and at 2,000 (a 48 MB dump),
/// and the dump it writes is whole. At 2,000, through the named spill file
/// (`snapshot-spill-named`), as where there is no `O_TMPFILE`.
#[test]
fn a_capture_holds_at_most_its_budget_however_large_the_dataset() {
    for feeds in [200, 2_000] {
        let dir = tempfile::tempdir().unwrap().keep();
        let points = if feeds == 2_000 {
            "snapshot-captured,snapshot-spill-waits,snapshot-spill-named"
        } else {
            "snapshot-captured,snapshot-spill-waits"
        };
        let server = Server::start_in_env(dir, &[], &[("KIVIDB_TEST_FAILPOINTS", points)]);
        let mut c = server.conn();
        load_feeds(&mut c, 0..feeds);
        let last_key = format!("feed:{}", feeds - 1);
        let last = (110_000_000_000_000_000u64 + (feeds * 800 - 1) as u64).to_string();
        let score = c.cmd(&["ZSCORE", &last_key, &last]).s().to_string();
        assert_eq!(c.not_counted(), 0);
        assert_eq!(c.cmd(&["BGSAVE"]).s(), "Background saving started");
        let held = server.dir.join("failpoint.snapshot-captured.1");
        let deadline = Instant::now() + Duration::from_secs(60);
        while !held.exists() {
            assert!(Instant::now() < deadline, "no capture reached {held:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
        let not_counted = c.not_counted();
        assert!(
            not_counted <= 8 * MB + 64 * KB,
            "{feeds} feeds: the capture holds {not_counted} bytes"
        );
        std::fs::remove_file(held).unwrap();
        c.wait_for("persistence", "rdb_bgsave_in_progress", "0");
        assert_eq!(c.info("persistence", "rdb_last_bgsave_status"), "ok");
        let dump = std::fs::metadata(server.dir.join("dump.kdb"))
            .unwrap()
            .len() as i64;
        if feeds == 2_000 {
            assert!(dump > 40 * MB, "a dump of {dump} bytes");
        }
        // Loaded again, it has every feed and every member.
        drop(c);
        let dir = server.kill_keeping_its_files();
        let server = Server::start_in(dir, &[]);
        let mut c = server.conn();
        assert_eq!(c.cmd(&["DBSIZE"]).i(), feeds as i64);
        assert_eq!(c.cmd(&["ZCARD", &last_key]).i(), 800);
        assert_eq!(c.cmd(&["ZSCORE", &last_key, &last]).s(), score);
    }
}

/// The files under `dir` the server has open with no name left (a spill
/// file), on Linux; empty elsewhere.
fn unnamed_files_open(server: &Server, dir: &std::path::Path) -> Vec<String> {
    let Ok(fds) = std::fs::read_dir(format!("/proc/{}/fd", server.child.id())) else {
        return Vec::new();
    };
    let dir = dir.to_string_lossy().into_owned();
    fds.filter_map(|fd| std::fs::read_link(fd.ok()?.path()).ok())
        .map(|target| target.to_string_lossy().into_owned())
        .filter(|target| target.starts_with(&dir) && target.ends_with(" (deleted)"))
        .collect()
}

/// #825. A save whose spill fails, at whichever step: the file cannot be
/// made (`snapshot-spill-open-fails`), a write fails once the file is open
/// and partly written (`snapshot-spill-fails`: the disk is full, say), it
/// cannot be read back when the dump is written (`snapshot-spill-read-fails`)
/// or reads back otherwise than it was written (`snapshot-spill-reads-wrong`,
/// caught by the xxh3 of each part). The save fails, writes go on at once,
/// the dump saved before is left as it was, nothing is left in the
/// directory, and the spill files are closed. So with the AOF on, for its
/// checkpoint: one that fails once the log is turned over keeps the log
/// before as `appendonly.aof.prev`, as any checkpoint whose snapshot is not
/// written does, and a restart has every write.
#[test]
fn a_save_whose_spill_fails_leaves_the_dump_before_it() {
    for point in [
        "snapshot-spill-open-fails",
        "snapshot-spill-fails",
        "snapshot-spill-read-fails",
        "snapshot-spill-reads-wrong",
    ] {
        for aof in [false, true] {
            let dir = tempfile::tempdir().unwrap().keep();
            let extra: &[&str] = if aof { &["--appendonly", "yes"] } else { &[] };
            let server = Server::start_in_env(dir, extra, &[("KIVIDB_TEST_FAILPOINTS", point)]);
            let mut c = server.conn();
            // Under one buffer: nothing is spilled, and the save works.
            load_feeds(&mut c, 0..10);
            assert!(c.cmd(&["SAVE"]).ok(), "{point}, aof {aof}: the first save");
            let saved = std::fs::read(server.dir.join("dump.kdb")).unwrap();
            let listing = || {
                let mut names: Vec<String> = std::fs::read_dir(&server.dir)
                    .unwrap()
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|name| name != "server.log")
                    .collect();
                names.sort();
                names
            };
            let before = listing();

            load_feeds(&mut c, 10..500);
            let failed = c.cmd(&["SAVE"]);
            assert!(
                failed.is_err(),
                "{point}, aof {aof}: SAVE of 12 MB of feeds: {failed:?}"
            );
            let started = Instant::now();
            assert!(c.cmd(&["SET", "after", "1"]).ok());
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "{point}, aof {aof}: a write waited {:?} after the failed save",
                started.elapsed()
            );
            if !aof {
                assert_eq!(c.cmd(&["BGSAVE"]).s(), "Background saving started");
                c.wait_for("persistence", "rdb_bgsave_in_progress", "0");
                assert_eq!(c.info("persistence", "rdb_last_bgsave_status"), "err");
            }
            assert!(
                std::fs::read(server.dir.join("dump.kdb")).unwrap() == saved,
                "{point}, aof {aof}: the dump saved before was changed"
            );
            let mut left = listing();
            if aof {
                left.retain(|name| name != "appendonly.aof.prev");
            }
            assert_eq!(
                left, before,
                "{point}, aof {aof}: what is left in the directory"
            );
            // A writer that a failed capture left closes its file itself.
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let open = unnamed_files_open(&server, &server.dir);
                if open.is_empty() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "{point}, aof {aof}: spill files still open: {open:?}"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(c.cmd(&["ZCARD", "feed:499"]).i(), 800);
            if aof {
                drop(c);
                let dir = server.kill_keeping_its_files();
                let server = Server::start_in(dir, &["--appendonly", "yes"]);
                let mut c = server.conn();
                assert_eq!(c.cmd(&["DBSIZE"]).i(), 501, "{point}: after a restart");
                assert_eq!(c.cmd(&["ZCARD", "feed:499"]).i(), 800);
                assert_eq!(c.cmd(&["GET", "after"]).s(), "1");
            }
        }
    }
}

/// Memory that evicting keys does not give back, here what a snapshot
/// holds counted as it was before #284 (`snapshot-held-counted`), with the
/// snapshot's keys the only ones to evict (`volatile-lru`, and only they
/// have a time to live): eviction stops after a little and writes are
/// refused with OOM, rather than every key being evicted to no effect.
/// Once the snapshot lets go, writes are let through again.
#[test]
fn eviction_that_gives_nothing_back_stops_and_writes_are_refused() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &["--maxmemory-policy", "volatile-lru"],
        &[(
            "KIVIDB_TEST_FAILPOINTS",
            "snapshot-writing,snapshot-held-counted",
        )],
    );
    let mut c = server.conn();
    let value = big_value('a');
    for i in 0..SNAPSHOT_KEYS {
        let reply = c.cmd(&["SET", &format!("s{i}"), &value, "EX", "100000"]);
        assert!(reply.ok(), "{reply:?}");
    }
    c.limit_to(4 * MB);
    assert_eq!(c.cmd(&["BGSAVE"]).s(), "Background saving started");
    let held = server.snapshot_held(1);
    // 8 MB of keys with no time to live: half fit, and for the rest only
    // the snapshot's keys can be evicted, which gives nothing back.
    let mut refused = 0;
    for i in 0..1000 {
        let reply = c.cmd(&["SET", &format!("n{i}"), &value]);
        if reply.is_err() {
            assert!(
                reply.s().starts_with("OOM command not allowed"),
                "{reply:?}"
            );
            refused += 1;
        }
    }
    let evicted = c.evicted();
    assert!(
        refused > 300,
        "{refused} of 1000 writes refused, {evicted} keys evicted"
    );
    assert!(
        evicted < SNAPSHOT_KEYS as i64 / 10,
        "{evicted} keys evicted for memory that evicting does not give back"
    );
    std::fs::remove_file(held).unwrap();
    c.wait_for("persistence", "rdb_bgsave_in_progress", "0");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let reply = c.cmd(&["SET", "after", &value]);
        if reply.ok() {
            break;
        }
        assert!(Instant::now() < deadline, "still refused: {reply:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Other threads' writes can keep memory use as high while one thread
/// evicts key after key and frees each (#520). Here they are taken to
/// allocate twice what each evicted key took, 8 MB in all
/// (`eviction-others-allocate`): eviction goes on until memory use is under
/// the limit, and no write is refused. Under an allkeys policy, as in
/// Redis, a write is refused only when nothing is left to evict.
#[test]
fn eviction_goes_on_while_other_writers_keep_memory_use_up() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &["--maxmemory-policy", "allkeys-lru"],
        &[("KIVIDB_TEST_FAILPOINTS", "eviction-others-allocate")],
    );
    let mut c = server.conn();
    let value = big_value('a');
    for i in 0..SNAPSHOT_KEYS {
        assert!(c.cmd(&["SET", &format!("s{i}"), &value]).ok());
    }
    c.limit_to(4 * MB);
    for i in 0..1000 {
        let reply = c.cmd(&["SET", &format!("n{i}"), &value]);
        assert!(
            reply.ok(),
            "write {i} was refused with {} keys evicted: {reply:?}",
            c.evicted()
        );
    }
    let evicted = c.evicted();
    assert!(evicted > 0, "nothing was evicted");
    // 4 MB of room, 8 MB of new keys and 8 MB the others allocated.
    let kept = c.cmd(&["DBSIZE"]).i();
    assert!(
        kept > SNAPSHOT_KEYS as i64 / 2,
        "{kept} keys kept, {evicted} evicted"
    );
}

impl Server {
    /// One whose evictions hold a collection a second before freeing it
    /// (`eviction-frees-slowly`), under `policy`.
    fn start_freeing_slowly(policy: &str) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        Self::start_in_env(
            dir,
            &["--maxmemory-policy", policy],
            &[("KIVIDB_TEST_FAILPOINTS", "eviction-frees-slowly")],
        )
    }
}

impl Conn {
    /// A list `key` of 100,000 elements of 100 bytes, each kept apart: about
    /// 14 MB, freed element by element once it is evicted, and reckoned by
    /// eviction before it frees it at what its deque and blocks take, about
    /// 12 MB, from the elements' lengths. (Its first element,
    /// longer than a chunk of packed elements holds, keeps them apart; a
    /// packed list is reckoned at what its chunks take, exactly.)
    fn big_list(&mut self, key: &str) {
        let element = "e".repeat(100);
        let long = "L".repeat(1025);
        self.cmd(&["RPUSH", key, &long]);
        let mut push = vec!["RPUSH", key];
        push.extend(std::iter::repeat_n(element.as_str(), 2000));
        for _ in 0..50 {
            self.cmd(&push);
        }
        self.cmd(&["LPOP", key]);
        assert_eq!(self.cmd(&["LLEN", key]).i(), 100_000);
        assert_eq!(self.cmd(&["OBJECT", "ENCODING", key]).s(), "quicklist");
    }

    /// The same 100,000 elements of 100 bytes in a packed list: about
    /// 10.4 MB of chunks, which eviction reckons at exactly that before it
    /// frees them.
    fn big_packed_list(&mut self, key: &str) {
        let element = "e".repeat(100);
        let mut push = vec!["RPUSH", key];
        push.extend(std::iter::repeat_n(element.as_str(), 2000));
        for _ in 0..50 {
            self.cmd(&push);
        }
        assert_eq!(self.cmd(&["LLEN", key]).i(), 100_000);
        let usage = self.cmd(&["MEMORY", "USAGE", key]).i();
        assert!(
            (10_000_000..11_000_000).contains(&usage),
            "a packed list of 100,000 elements of 100 bytes takes {usage}"
        );
    }

    /// `used_memory` less `mem_not_counted_for_evict`: what is measured
    /// against `maxmemory`.
    fn counted(&mut self) -> i64 {
        self.used_memory() - self.not_counted()
    }

    /// [`Conn::counted`] less what the clients' buffers hold
    /// (`mem_clients_normal`), read at one moment: what writes let in
    /// added, not the writes on their way in.
    fn counted_less_clients(&mut self) -> i64 {
        let reply = self.cmd(&["INFO", "memory"]);
        let field = |name: &str| -> i64 {
            reply
                .s()
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{name}:")))
                .unwrap_or_else(|| panic!("no {name} in INFO memory"))
                .trim()
                .parse()
                .unwrap()
        };
        field("used_memory") - field("mem_not_counted_for_evict") - field("mem_clients_normal")
    }
}

/// The bytes of `args` as a client sends them, a RESP array of bulk strings.
fn resp_len(args: &[&str]) -> usize {
    let header = |n: usize| 1 + n.to_string().len() + 2;
    header(args.len())
        + args
            .iter()
            .map(|a| header(a.len()) + a.len() + 2)
            .sum::<usize>()
}

/// Connections made and served before a test holds a thread of the server:
/// one made while it is held may wait to be accepted.
fn ready_conns(server: &Server, n: usize) -> Vec<Conn> {
    let mut conns: Vec<Conn> = (0..n).map(|_| server.conn()).collect();
    for conn in &mut conns {
        assert_eq!(conn.cmd(&["PING"]).s(), "PONG");
    }
    conns
}

/// Lower the limit to `limit` from another client: `CONFIG SET` evicts at
/// once, here the one big list `big`, which it frees a second on. Returns
/// once `c`, a client served before, sees the list gone: it is being
/// freed.
fn lower_limit(server: &Server, c: &mut Conn, limit: i64) -> std::thread::JoinHandle<V> {
    let mut setter = server.conn();
    let limit = limit.to_string();
    let lowered = std::thread::spawn(move || setter.cmd(&["CONFIG", "SET", "maxmemory", &limit]));
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.cmd(&["EXISTS", "big"]).i() != 0 {
        assert!(Instant::now() < deadline, "the list was not evicted");
        std::thread::sleep(Duration::from_millis(10));
    }
    lowered
}

/// A packed list of more than 64 KB goes through the freeing path too, and
/// is reckoned at what its chunks take: with a limit 8 MB under what is used
/// (less than the 10.4 MB these chunks take), what is being freed makes the
/// room, so a write meanwhile is let through, and memory is under the limit
/// once the list is freed.
#[test]
fn a_packed_list_being_freed_is_reckoned_at_its_chunks() {
    let server = Server::start_freeing_slowly("allkeys-lru");
    let mut c = server.conn();
    c.big_packed_list("big");
    let mut conn = ready_conns(&server, 1).pop().unwrap();
    let limit = c.used_memory() - 8 * MB;
    let lowered = lower_limit(&server, &mut c, limit);
    let reply = conn.cmd(&["SET", "w", &big_value('v')]);
    assert!(reply.ok(), "a write meanwhile: {reply:?}");
    assert!(lowered.join().unwrap().ok());
    assert_eq!(c.cmd(&["EXISTS", "big"]).i(), 0);
    let counted = c.counted();
    assert!(
        counted <= limit,
        "{counted} counted once freed, limit {limit}"
    );
}

/// The last key evicted, a list of 100,000 elements, and still being freed
/// (here held a second before it is, `eviction-frees-slowly`): a write from
/// another client meanwhile finds nothing left to evict and memory still
/// over the limit. Under `allkeys-lru`, with what is being freed enough to
/// bring memory under the limit, it is let through, not refused with OOM
/// (#520).
#[test]
fn a_write_while_the_last_key_evicted_is_being_freed_is_let_through() {
    let server = Server::start_freeing_slowly("allkeys-lru");
    let mut c = server.conn();
    c.big_list("big");
    let conns = ready_conns(&server, 6);
    // 2 MB under what is used: the list's 12 MB or so make the room.
    let limit = c.used_memory() - 2 * MB;
    let lowered = lower_limit(&server, &mut c, limit);
    // From several clients, so that some are served by another thread than
    // the one freeing.
    let value = big_value('v');
    let writes: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut conn)| {
            let value = value.clone();
            std::thread::spawn(move || conn.cmd(&["SET", &format!("w{i}"), &value]))
        })
        .collect();
    for write in writes {
        let reply = write.join().unwrap();
        assert!(reply.ok(), "a write meanwhile: {reply:?}");
    }
    assert!(lowered.join().unwrap().ok());
    // A write let through may itself have been evicted for the next, while
    // the list was still being freed.
    assert!(c.evicted() >= 1);
    assert_eq!(c.cmd(&["EXISTS", "big"]).i(), 0);
    let counted = c.counted();
    assert!(
        counted <= limit,
        "{counted} counted once freed, limit {limit}"
    );
}

/// Under `allkeys-lfu` a collection used often is kept while every other
/// key goes, and can be the last key left. An evicted collection's bytes
/// are counted as being freed before its key leaves the shard: writes from
/// other clients while it is out of the keyspace and not yet freed (held
/// half a second there, `eviction-taken-slowly`), some served by another
/// thread, find nothing left to evict and those bytes counted, and are let
/// through.
#[test]
fn allkeys_lfu_lets_writes_through_while_its_last_key_is_taken_out() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &["--maxmemory-policy", "allkeys-lfu", "--threads", "2"],
        &[("KIVIDB_TEST_FAILPOINTS", "eviction-taken-slowly")],
    );
    let mut c = server.conn();
    c.big_packed_list("big");
    for _ in 0..200 {
        assert_eq!(c.cmd(&["LLEN", "big"]).i(), 100_000);
    }
    let conns = ready_conns(&server, 6);
    // 2 MB under what is used: the list's 10.4 MB make the room.
    let limit = c.used_memory() - 2 * MB;
    let mut setter = server.conn();
    let limit_arg = limit.to_string();
    let lowered =
        std::thread::spawn(move || setter.cmd(&["CONFIG", "SET", "maxmemory", &limit_arg]));
    // The list is evicted at once and held out of its shard for half a
    // second: the writes come in that half second.
    std::thread::sleep(Duration::from_millis(100));
    let value = big_value('v');
    let writes: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut conn)| {
            let value = value.clone();
            std::thread::spawn(move || conn.cmd(&["SET", &format!("w{i}"), &value]))
        })
        .collect();
    for write in writes {
        let reply = write.join().unwrap();
        assert!(reply.ok(), "a write meanwhile: {reply:?}");
    }
    assert!(lowered.join().unwrap().ok());
    assert_eq!(c.cmd(&["EXISTS", "big"]).i(), 0);
    let counted = c.counted();
    assert!(
        counted <= limit,
        "{counted} counted once freed, limit {limit}"
    );
}

/// A replica's full sync lays the dataset out from a capture whose copies
/// are not counted against `maxmemory` (#284). Under `allkeys-lfu` the
/// largest collections are often the keys used most, and a copy of one can
/// be hundreds of megabytes. Once written out, a copy is freed before its
/// bytes are counted again: while the allocator gives it back (held half a
/// second here, `snapshot-frees-slowly`), writes from other clients find
/// memory use as it is, and are let through without evicting.
#[test]
fn a_full_sync_frees_a_large_copy_before_counting_it_again() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &["--maxmemory-policy", "allkeys-lfu", "--threads", "2"],
        &[(
            "KIVIDB_TEST_FAILPOINTS",
            "snapshot-writing,snapshot-frees-slowly",
        )],
    );
    let mut c = server.conn();
    c.big_packed_list("big");
    let value = big_value('k');
    for i in 0..100 {
        assert!(c.cmd(&["SET", &format!("k{i}"), &value]).ok());
    }
    let conns = ready_conns(&server, 4);
    // A replica asks for the dataset: the capture copies the list, and
    // stops before it is written out.
    let mut replica = Conn::connect(server.port);
    assert!(replica.cmd(&["REPLCONF", "listening-port", "1"]).ok());
    replica
        .writer
        .write_all(b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n")
        .unwrap();
    let held = server.snapshot_held(1);
    // The list leaves the keyspace; its copy stays, not counted. 1 MB of
    // room over what is counted: less than the copy, more than the writes.
    assert_eq!(c.cmd(&["DEL", "big"]).i(), 1);
    let limit = c.counted() + MB;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    std::fs::remove_file(held).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let writes: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut conn)| {
            std::thread::spawn(move || {
                (0..10)
                    .map(|n| {
                        let reply = conn.cmd(&["SET", &format!("w{i}:{n}"), "v"]);
                        std::thread::sleep(Duration::from_millis(25));
                        reply
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    for write in writes {
        for reply in write.join().unwrap() {
            assert!(reply.ok(), "a write while the copy is freed: {reply:?}");
        }
    }
    assert_eq!(c.surviving("k", 100), 100, "keys evicted for the copy");
    drop(replica);
}

/// `BACKUP START` writes its base snapshot from an image that is not
/// counted against `maxmemory` while it is written. Once written, the image
/// is freed before its bytes are counted again: while the allocator gives
/// it back (held half a second here, `snapshot-frees-slowly`, as is each
/// large piece of the capture it is laid out from), writes from other
/// clients find memory use as it is, and are let through without evicting.
#[test]
fn a_backup_frees_its_base_image_before_counting_it_again() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &["--maxmemory-policy", "allkeys-lfu", "--threads", "2"],
        &[(
            "KIVIDB_TEST_FAILPOINTS",
            "snapshot-writing,snapshot-frees-slowly",
        )],
    );
    let mut c = server.conn();
    c.big_packed_list("big");
    let value = big_value('k');
    for i in 0..100 {
        assert!(c.cmd(&["SET", &format!("k{i}"), &value]).ok());
    }
    let conns = ready_conns(&server, 4);
    // The capture copies the list, and stops before the image is laid out.
    assert!(c.cmd(&["BACKUP", "START"]).ok());
    let held = server.snapshot_held(1);
    // The list leaves the keyspace; its copy stays, not counted. 1 MB of
    // room over what is counted: less than the image, more than the writes.
    assert_eq!(c.cmd(&["DEL", "big"]).i(), 1);
    let limit = c.counted() + MB;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    std::fs::remove_file(held).unwrap();
    // The writes run for a second and a half: through the list's piece
    // being given back, the image being written, and the image being
    // given back.
    let writes: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut conn)| {
            std::thread::spawn(move || {
                (0..60)
                    .map(|n| {
                        let reply = conn.cmd(&["SET", &format!("w{i}:{n}"), "v"]);
                        std::thread::sleep(Duration::from_millis(25));
                        reply
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    for write in writes {
        for reply in write.join().unwrap() {
            assert!(reply.ok(), "a write while the image is freed: {reply:?}");
        }
    }
    assert_eq!(c.surviving("k", 100), 100, "keys evicted for the image");
    let _ = c.cmd(&["BACKUP", "ABORT"]);
}

/// What is being freed is not enough to bring memory under the limit: the
/// writes meanwhile are refused.
#[test]
fn a_write_while_too_little_is_being_freed_is_refused() {
    let server = Server::start_freeing_slowly("allkeys-lru");
    let mut c = server.conn();
    let mut conn = ready_conns(&server, 1).pop().unwrap();
    let before = c.used_memory();
    c.big_list("big");
    // Half of what was used before the list under that: more than the list
    // takes, and so more than it is reckoned at.
    let limit = before / 2;
    let lowered = lower_limit(&server, &mut c, limit);
    let reply = conn.cmd(&["SET", "w", &big_value('v')]);
    assert!(
        reply.is_err() && reply.s().starts_with("OOM"),
        "a write meanwhile: {reply:?}"
    );
    assert!(lowered.join().unwrap().ok());
}

/// Under `volatile-lru`, nothing left to evict means no key with a time to
/// live: a key written without one could never be evicted. While the last
/// one evicted, a list, is still being freed, writes from many clients at
/// once, of keys with a time to live and of keys without, are all refused
/// with OOM, and memory use goes no higher than it was.
#[test]
fn volatile_writes_while_the_last_volatile_key_is_being_freed_are_refused() {
    let server = Server::start_freeing_slowly("volatile-lru");
    let mut c = server.conn();
    c.big_list("big");
    assert_eq!(c.cmd(&["EXPIRE", "big", "100000"]).i(), 1);
    // Keys without a time to live, that `volatile-lru` leaves alone.
    let value = big_value('p');
    for i in 0..200 {
        assert!(c.cmd(&["SET", &format!("user:{i}"), &value]).ok());
    }
    const WRITERS: usize = 10;
    let conns = ready_conns(&server, WRITERS);
    let before = c.counted_less_clients();
    let limit = c.used_memory() - 2 * MB;
    let lowered = lower_limit(&server, &mut c, limit);
    let writes: Vec<_> = conns
        .into_iter()
        .enumerate()
        .map(|(i, mut conn)| {
            let value = value.clone();
            std::thread::spawn(move || {
                let mut refused = 0;
                for n in 0..50 {
                    let key = format!("{}:{i}:{n}", if i % 2 == 0 { "user" } else { "sess" });
                    let mut args = vec!["SET", key.as_str(), value.as_str()];
                    if i % 2 == 1 {
                        args.extend(["EX", "100000"]);
                    }
                    let reply = conn.cmd(&args);
                    if reply.is_err() {
                        assert!(reply.s().starts_with("OOM"), "{reply:?}");
                        refused += 1;
                    }
                }
                refused
            })
        })
        .collect();
    let mut peak = 0;
    while writes.iter().any(|w| !w.is_finished()) {
        // Two readings, the smaller kept: `INFO` reads `used_memory` before
        // it totals the clients' buffers, and a buffer that shrinks, or a
        // request that starts running, in between reads high once. A key
        // let in stays, and shows in both.
        let reading = c.counted_less_clients().min(c.counted_less_clients());
        peak = peak.max(reading);
        std::thread::sleep(Duration::from_millis(5));
    }
    let refused: i32 = writes.into_iter().map(|w| w.join().unwrap()).sum();
    assert!(lowered.join().unwrap().ok());
    // Those that came while the list was still being freed, at least: what
    // came after it was freed found room.
    assert!(refused > 0, "no write was refused");
    // Not a key without a time to live let in over the limit: memory use
    // no higher than before the writes, the writes on their way in and a
    // write's worth. On their way in: each writer's request while it runs,
    // which the clients' buffers do not count then (a connection counts
    // what is left in its buffer after the command it is running), and
    // which all ten have at once while the list is being freed. A write's
    // worth: a request's bytes, as a key let in would hold them.
    let request = resp_len(&[
        "SET",
        &format!("sess:{}:49", WRITERS - 1),
        &value,
        "EX",
        "100000",
    ]) as i64;
    let allowed = (WRITERS as i64 + 1) * request;
    assert!(
        peak <= before + allowed,
        "{peak} counted at most, {before} before the writes: {} over, {allowed} allowed",
        peak - before
    );
}

/// `UNLINK` hands a big collection to the background to free. A client
/// that builds one big list after another and unlinks each, while the
/// background frees fall behind (`lazyfree-held`: none is freed), does not let writes
/// past the limit: once nothing is left to evict, they are refused with
/// OOM, the list being built too, and memory use stays within a few
/// megabytes of the limit however many lists wait to be freed.
///
/// Under `volatile-lru`, with a time to live on every other key: a list is
/// never evicted while it is built (evicted, it is freed in place, and
/// under `allkeys-lru` enough of them were, on a fast machine, that the
/// unlinked ones never added up and nothing was refused), so every list is
/// unlinked and waits to be freed.
#[test]
fn writes_are_refused_while_unlinked_lists_wait_to_be_freed() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &["--maxmemory-policy", "volatile-lru"],
        &[("KIVIDB_TEST_FAILPOINTS", "lazyfree-held")],
    );
    let mut c = server.conn();
    let value = big_value('k');
    for i in 0..500 {
        assert!(
            c.cmd(&["SET", &format!("k{i}"), &value, "EX", "100000"])
                .ok()
        );
    }
    let limit = c.limit_to(4 * MB);
    let mut builder = server.conn();
    // Lists are built until something has been refused: the background
    // frees are held (`lazyfree-held`), so every unlinked list waits to be
    // freed and stays counted. A fixed number of lists against frees that
    // were only slow depended on the builder outrunning them.
    let refusal_seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = std::sync::Arc::clone(&refusal_seen);
    let built = std::thread::spawn(move || {
        let element = "e".repeat(100);
        let mut refused = 0;
        for i in 0..300 {
            if seen.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let key = format!("tmp{i}");
            let mut push = vec!["RPUSH", key.as_str()];
            push.extend(std::iter::repeat_n(element.as_str(), 2000));
            for _ in 0..15 {
                if builder.cmd(&push).is_err() {
                    refused += 1;
                    seen.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            builder.cmd(&["UNLINK", &key]);
        }
        refused
    });
    let mut writer = server.conn();
    let mut peak = 0;
    let mut refused = 0;
    let mut n = 0;
    while !built.is_finished() {
        if writer
            .cmd(&["SET", &format!("w{n}"), &value, "EX", "100000"])
            .is_err()
        {
            refused += 1;
            refusal_seen.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        n += 1;
        peak = peak.max(c.counted());
    }
    let refused_builds = built.join().unwrap();
    assert!(
        refused + refused_builds > 0,
        "nothing was refused: {n} writes"
    );
    // Lists of 3 MB were built and unlinked: over the limit by no more
    // than a list being built and what was queued to be freed before the
    // limit was reached.
    assert!(
        peak <= limit + 16 * MB,
        "{peak} counted at most, limit {limit}"
    );
}

/// A full sync lays the whole dataset out in memory for the replica, and
/// queues for it every write made meanwhile: neither is given back by
/// evicting keys, and neither is counted (Redis does not count what it
/// queues for a replica either). Once sent, the payload is not kept: a copy
/// of it stayed in the writer's buffer for as long as the replica was
/// connected, over the limit for good.
#[test]
fn writes_during_a_full_sync_evict_nothing_that_fits() {
    // A backlog that fits under the limit (see `evictions_reach_replicas`).
    let master = Server::start_holding_snapshots(&[
        "--maxmemory-policy",
        "allkeys-lru",
        "--repl-backlog-size",
        "1048576",
    ]);
    let replica = Server::start(&[]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    let limit = m.fill_to_the_limit();
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    let held = master.snapshot_held(1);
    m.write_over_everything();
    std::fs::remove_file(held).unwrap();
    r.wait_for("replication", "master_link_status", "up");
    assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1);
    m.snapshot_let_go(limit);
    assert_eq!(r.cmd(&["DBSIZE"]).i(), SNAPSHOT_KEYS as i64);
    assert_eq!(r.cmd(&["GET", "s0"]).s(), big_value('b'));
}

/// Everything written while a replica is behind is queued for it, and none
/// of it is counted: not the stream's bytes, and not what each write takes
/// in the queue besides (its allocation, its slot). Only the bytes were
/// taken off. A replica gigabytes behind under heavy writes left hundreds of
/// megabytes counted, and its master evicted nearly every key for them and
/// then refused writes (#542). Here the replica is held in its full sync,
/// reading nothing of the stream, while small writes are queued for it: what
/// they take besides their bytes is several times the room the master has.
#[test]
fn writes_queued_for_a_replica_that_is_behind_evict_nothing() {
    let master = Server::start_holding_snapshots(&[
        "--maxmemory-policy",
        "allkeys-lru",
        "--repl-backlog-size",
        "1048576",
    ]);
    let replica = Server::start(&[]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    let limit = m.fill_to_the_limit();
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    let held = master.snapshot_held(1);

    // Payloads of about 30 bytes, each taking about 40 more in the queue:
    // some 16 MB besides the bytes, against 4 MB of room.
    const WRITES: usize = 400_000;
    const BATCH: usize = 2_000;
    let incr = b"*2\r\n$4\r\nINCR\r\n$7\r\ncounter\r\n";
    for batch in 0..WRITES / BATCH {
        m.writer.write_all(&incr.repeat(BATCH)).unwrap();
        for i in 0..BATCH {
            let reply = m.read();
            let n = (batch * BATCH + i + 1) as i64;
            assert_eq!(reply, V::Int(n), "write {n} was refused");
        }
    }
    assert_eq!(
        m.evicted(),
        0,
        "keys were evicted for what is queued for the replica"
    );

    // Once the replica has it all, nothing is left uncounted, and it has
    // what the master has.
    std::fs::remove_file(held).unwrap();
    r.wait_for("replication", "master_link_status", "up");
    assert_eq!(m.cmd(&["WAIT", "1", "30000"]).i(), 1);
    let deadline = Instant::now() + Duration::from_secs(20);
    while m.not_counted_besides_the_backlog() != 0 {
        assert!(Instant::now() < deadline, "memory is still not counted");
        std::thread::sleep(Duration::from_millis(20));
    }
    let used = m.used_memory();
    assert!(
        used <= limit,
        "{used} bytes used, over the limit of {limit}"
    );
    assert_eq!(m.evicted(), 0);
    assert_eq!(m.cmd(&["DBSIZE"]).i(), SNAPSHOT_KEYS as i64 + 1);
    assert_eq!(r.cmd(&["DBSIZE"]).i(), SNAPSHOT_KEYS as i64 + 1);
    assert_eq!(r.cmd(&["GET", "counter"]).s(), WRITES.to_string());
    assert_eq!(r.cmd(&["GET", "s0"]).s(), big_value('a'));
}

/// A replica that stops reading while its full sync's payload is written (a
/// stopped process, whose kernel still answers) is let go of once its queue
/// passes the sync's limit: the payload's write is given up then, and
/// nothing is left counted out of `maxmemory`. The write used to be waited on
/// for good, with the replica's queue and the payload held (#542). On both
/// I/O models where there are two.
#[test]
fn a_replica_that_stops_reading_during_its_full_sync_is_let_go_of() {
    let models: &[&str] = if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    };
    for &model in models {
        let master = Server::start(&["--io-model", model, "--repl-backlog-size", "1048576"]);
        let mut m = master.conn();
        if model == "uring" {
            assert_eq!(m.info("server", "multiplexing_api"), "io_uring");
        }
        // 48 MB of values: a payload no pair of socket buffers holds.
        let value = big_value('a');
        for i in 0..6000 {
            assert!(m.cmd(&["SET", &format!("s{i}"), &value]).ok());
        }
        for (name, bytes) in [
            ("repl-replica-max-backlog-bytes", "1048576"),
            ("repl-replica-sync-max-backlog-bytes", "4194304"),
        ] {
            assert!(m.cmd(&["CONFIG", "SET", name, bytes]).ok());
        }

        // A replica that asks for a full sync, and reads nothing.
        let mut replica = TcpStream::connect(("127.0.0.1", master.port)).unwrap();
        replica
            .write_all(b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n")
            .unwrap();
        m.wait_for("replication", "connected_slaves", "1");

        // 8 MB written meanwhile, queued for it: past the sync's limit.
        for i in 0..1000 {
            assert!(m.cmd(&["SET", &format!("w{i}"), &value]).ok());
        }

        // Let go of: its connection is closed, and nothing it held is left
        // counted out.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let held = m.not_counted_besides_the_backlog();
            let replicas = m.info("replication", "connected_slaves");
            if held == 0 && replicas == "0" {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{model}: {held} bytes still not counted, {replicas} replica(s) connected"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(m.cmd(&["DBSIZE"]).i(), 7000);
        drop(replica);
    }
}

/// A replica made by hand that asks `port` for a full sync. Returns the
/// connection and the offset its `+FULLRESYNC` announced; the rest of what
/// the master sends is left unread.
fn ask_for_a_full_sync(port: u16) -> (BufReader<TcpStream>, String) {
    let mut replica = TcpStream::connect(("127.0.0.1", port)).unwrap();
    replica
        .write_all(b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n")
        .unwrap();
    let mut reader = BufReader::with_capacity(1024, replica);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let offset = line
        .trim_end()
        .strip_prefix("+FULLRESYNC ")
        .and_then(|rest| rest.split(' ').nth(1))
        .unwrap_or_else(|| panic!("not a FULLRESYNC: {line:?}"))
        .to_string();
    (reader, offset)
}

/// Fill `s0 ..` with `n` keys of 8 KB values.
fn fill_with_big_values(m: &mut Conn, n: usize) {
    let value = big_value('a');
    for i in 0..n {
        assert!(m.cmd(&["SET", &format!("s{i}"), &value]).ok());
    }
}

/// A replica that takes no part of its full sync's payload (its network
/// gone, or a process that reads nothing) is let go of after
/// `repl-timeout`, and says so in the log: the payload and its queue are
/// freed then, and a replica synced beside it stays in step. On both I/O
/// models where there are two.
#[test]
fn a_replica_that_takes_no_part_of_its_full_sync_is_let_go_of_after_repl_timeout() {
    for &model in io_models() {
        let master = Server::start(&["--io-model", model, "--repl-backlog-size", "1048576"]);
        let mut m = master.conn();
        // 48 MB of values: a payload no pair of socket buffers holds.
        fill_with_big_values(&mut m, 6000);
        let replica = Server::start(&["--io-model", model]);
        let mut r = replica.conn();
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        r.wait_for("replication", "master_link_status", "up");
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{model}");
        let before = m.not_counted_besides_the_backlog();
        assert!(m.cmd(&["CONFIG", "SET", "repl-timeout", "2"]).ok());

        // A replica that asks for a full sync and then reads nothing.
        let (mut stuck, _) = ask_for_a_full_sync(master.port);
        let asked = Instant::now();
        m.wait_for("replication", "connected_slaves", "2");
        let deadline = Instant::now() + Duration::from_secs(10);
        while m.not_counted_besides_the_backlog() <= before + 16 * MB {
            assert!(
                Instant::now() < deadline,
                "{model}: the payload is not held"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        // Writes meanwhile, queued for it and streamed to the other.
        for i in 0..100 {
            assert!(m.cmd(&["SET", &format!("w{i}"), "v"]).ok());
        }

        // Let go of within about `repl-timeout`, and what it held freed.
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let held = m.not_counted_besides_the_backlog();
            let replicas = m.info("replication", "connected_slaves");
            if held <= before && replicas == "1" {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{model}: {held} bytes still not counted (before: {before}), {replicas} replica(s) connected"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let took = asked.elapsed();
        assert!(
            took >= Duration::from_millis(1500) && took < Duration::from_secs(10),
            "{model}: let go of after {took:?}, with repl-timeout 2 s"
        );
        let log = std::fs::read_to_string(master.dir.join("server.log")).unwrap();
        assert!(
            log.contains("it took no part of its full sync for 2 s (repl-timeout)"),
            "{model}: not in the log:\n{log}"
        );
        // Its connection is closed.
        stuck
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = vec![0u8; 1 << 20];
        let closed = loop {
            match stuck.read(&mut buf) {
                Ok(0) => break true,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break true,
                Err(_) => break false,
            }
        };
        assert!(closed, "{model}: its connection is still open");

        // The other replica is online and has every write.
        assert!(m.cmd(&["SET", "last", "v"]).ok());
        assert_eq!(m.cmd(&["WAIT", "1", "10000"]).i(), 1, "{model}");
        assert!(
            m.info("replication", "slave0").contains("state=online"),
            "{model}"
        );
        assert_eq!(r.cmd(&["DBSIZE"]).i(), 6101, "{model}");
        assert_eq!(r.cmd(&["GET", "w99"]).s(), "v", "{model}");
    }
}

/// A replica that takes its full sync's payload slowly, a little at a time,
/// for longer than `repl-timeout` all told, is not let go of: it is timed
/// out on taking none of it, not on taking all of it. On both I/O models
/// where there are two.
#[test]
fn a_replica_that_takes_its_full_sync_slowly_is_not_let_go_of() {
    for &model in io_models() {
        let master = Server::start(&["--io-model", model, "--repl-backlog-size", "1048576"]);
        let mut m = master.conn();
        // 16 MB of values.
        fill_with_big_values(&mut m, 2000);
        assert!(m.cmd(&["CONFIG", "SET", "repl-timeout", "2"]).ok());

        let (mut slow, offset) = ask_for_a_full_sync(master.port);
        let asked = Instant::now();
        // The payload, after any newlines the master sends while it
        // prepares it.
        let mut line = String::new();
        let len = loop {
            line.clear();
            slow.read_line(&mut line).unwrap();
            if let Some(len) = line.trim_end().strip_prefix('$') {
                break len.parse::<usize>().unwrap();
            }
        };
        assert!(len > 12 * MB as usize, "{model}: a payload of {len} bytes");
        // About 2.5 MB a second: some 6 s for all of it.
        let mut taken = 0;
        let mut buf = vec![0u8; 256 * 1024];
        while taken < len {
            let want = buf.len().min(len - taken);
            let n = slow.read(&mut buf[..want]).unwrap();
            assert!(n > 0, "{model}: closed after {taken} of {len} bytes");
            taken += n;
            std::thread::sleep(Duration::from_millis(100));
        }
        let took = asked.elapsed();
        assert!(
            took > Duration::from_secs(4),
            "{model}: the payload took only {took:?}"
        );
        // Loaded: it says so, and is online.
        let ack = format!(
            "*3\r\n$8\r\nREPLCONF\r\n$3\r\nACK\r\n${}\r\n{offset}\r\n",
            offset.len()
        );
        slow.get_mut().write_all(ack.as_bytes()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !m.info("replication", "slave0").contains("state=online") {
            assert!(
                Instant::now() < deadline,
                "{model}: it never came online: {}",
                m.info("replication", "slave0")
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(m.info("replication", "connected_slaves"), "1", "{model}");
        let log = std::fs::read_to_string(master.dir.join("server.log")).unwrap();
        assert!(
            !log.contains("no part of its full sync"),
            "{model}: let go of:\n{log}"
        );
    }
}

/// A replica that stops reading once it streams (a stopped process, whose
/// kernel still answers) is let go of once its queue passes its limit, the
/// batch its connection is writing counted in that queue: what is left out
/// of `maxmemory` for it stays bounded meanwhile, and nothing is left out
/// for it once it is gone. On both I/O models where there are two.
#[test]
fn a_replica_that_stops_reading_while_it_streams_is_let_go_of_at_its_limit() {
    let models: &[&str] = if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    };
    for &model in models {
        let master = Server::start(&["--io-model", model, "--repl-backlog-size", "1048576"]);
        let mut m = master.conn();
        for name in [
            "repl-replica-max-backlog-bytes",
            "repl-replica-sync-max-backlog-bytes",
        ] {
            assert!(m.cmd(&["CONFIG", "SET", name, "1048576"]).ok());
        }
        // A replica that takes its full sync of an empty dataset, says it
        // has loaded it, and then reads nothing more.
        let mut replica = TcpStream::connect(("127.0.0.1", master.port)).unwrap();
        replica
            .write_all(b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n")
            .unwrap();
        m.wait_for("replication", "connected_slaves", "1");
        replica
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let mut sync = [0u8; 1 << 16];
        while matches!(std::io::Read::read(&mut replica, &mut sync), Ok(n) if n > 0) {}
        replica
            .write_all(b"*3\r\n$8\r\nREPLCONF\r\n$3\r\nACK\r\n$1\r\n0\r\n")
            .unwrap();
        // Streaming from the first write that finds its queue short.
        assert!(m.cmd(&["SET", "first", "x"]).ok());
        let deadline = Instant::now() + Duration::from_secs(10);
        while !m.info("replication", "slave0").contains("state=online") {
            assert!(
                Instant::now() < deadline,
                "{model}: the replica never came online"
            );
            std::thread::sleep(Duration::from_millis(20));
        }

        // 64 MB written: far more than the socket's buffers and the
        // replica's limit.
        let value = big_value('a');
        let mut most = 0;
        for i in 0..8000 {
            assert!(m.cmd(&["SET", &format!("w{i}"), &value]).ok());
            if i % 100 == 0 {
                most = most.max(m.not_counted_besides_the_backlog());
            }
        }
        // Its queue, the batch being written to it and the room the hub
        // keeps for writes, at most: never the stream written.
        assert!(
            most <= 16 * MB,
            "{model}: {most} bytes left out of maxmemory for a replica held to 1 MB"
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let held = m.not_counted_besides_the_backlog();
            let replicas = m.info("replication", "connected_slaves");
            if held == 0 && replicas == "0" {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{model}: {held} bytes still not counted, {replicas} replica(s) connected"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(m.cmd(&["DBSIZE"]).i(), 8001);
        drop(replica);
    }
}

#[test]
fn debug_object_shows_the_idle_time_and_is_not_a_use() {
    let server = Server::start(&[
        "--maxmemory-policy",
        "allkeys-lru",
        "--enable-debug-command",
        "yes",
    ]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "foo", "bar"]).ok());
    let payload = c.dump("foo");
    assert!(
        c.restore("foo", &payload, &["REPLACE", "IDLETIME", "1000"])
            .ok()
    );
    let line = c.cmd(&["DEBUG", "OBJECT", "foo"]).s().to_string();
    let idle: i64 = line
        .split(' ')
        .find_map(|part| part.strip_prefix("lru_seconds_idle:"))
        .unwrap_or_else(|| panic!("no lru_seconds_idle in {line}"))
        .parse()
        .unwrap();
    assert!((1000..=1010).contains(&idle), "{line}");
    assert!(c.cmd(&["OBJECT", "IDLETIME", "foo"]).i() >= 1000);
}

// ── Sets and hashes against the limit ─────────────────────────────────────────

/// `count` members (or fields) from `from`, for one `SADD` or `HSET`.
fn members(from: usize, count: usize) -> Vec<String> {
    (from..from + count)
        .map(|i| format!("member:{i:08}"))
        .collect()
}

/// `cmd key args...`, the arguments owned.
fn cmd_with(c: &mut Conn, head: &[&str], args: &[String]) -> V {
    let mut all: Vec<&str> = head.to_vec();
    all.extend(args.iter().map(String::as_str));
    c.cmd(&all)
}

/// Grows the collection at `key` with `add(c, from)` (100 members a time)
/// until a write is refused, and checks that what it reports in `MEMORY
/// USAGE` is what it took of the limit's room: the limit is on what the
/// process allocates, so the key that filled the room should say it did.
/// Then deleting it makes room again. Hands back how many members got in.
fn grow_until_refused(
    c: &mut Conn,
    key: &str,
    mut add: impl FnMut(&mut Conn, usize) -> V,
) -> usize {
    let before = c.used_memory();
    let room = 2 * MB;
    let limit = c.limit_to(room);
    let mut added = 0;
    let refused = loop {
        let reply = add(c, added);
        if reply.is_err() {
            break reply;
        }
        added += 100;
        assert!(added < 1_000_000, "{added} members under a 2 MB limit");
    };
    assert!(
        refused.s().starts_with("OOM command not allowed"),
        "{refused:?}"
    );
    assert_eq!(c.evicted(), 0);

    // What the key took, measured, and what it reports. Read at once: near
    // the limit a set's table (#764) finishes a growth on the write that
    // began it and frees the old array there, so no array kept only for a
    // resize is counted, as with a table that grows all at once.
    let took = c.used_memory() - before;
    let usage = c.cmd(&["MEMORY", "USAGE", key, "SAMPLES", "0"]).i();
    assert!(
        (took * 9 / 10..=took * 11 / 10).contains(&usage),
        "{key}: MEMORY USAGE {usage}, but it took {took} of a {room}-byte room ({added} members)"
    );
    // The last write was refused at the limit, not long before it.
    assert!(
        took > room * 3 / 4 && took <= room + room / 4,
        "took {took} of {room}"
    );

    // Reads are unaffected; deleting the key makes room.
    assert!(c.cmd(&["EXISTS", key]).i() == 1);
    assert_eq!(c.cmd(&["DEL", key]).i(), 1);
    assert!(c.used_memory() < limit);
    assert!(add(c, 0).i() > 0, "a write after the delete was refused");
    c.lift_the_limit();
    added
}

/// Under `noeviction`, a set that grows is refused once the process reaches
/// its limit, across the table's growth (each doubling is one allocation of
/// twice the buckets), and `MEMORY USAGE` says the set is what filled it.
#[test]
fn noeviction_refuses_a_growing_set_at_the_limit_and_memory_usage_says_why() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let added = grow_until_refused(&mut c, "set", |c, from| {
        cmd_with(c, &["SADD", "set"], &members(from, 100))
    });
    assert!(added > 10_000, "only {added} members in 2 MB");
}

/// Under an evicting policy, one large set growing through its table's
/// doublings beside many small keys evicts no more of them than the set's
/// settled size needs: the arrays a resize holds only until it ends (#764)
/// are given back before the limit is judged, so memory ends at the limit,
/// not an old array's size below it. (`volatile-lru`, the small keys with a
/// TTL: the set itself is never the one evicted and made again.)
#[test]
fn a_growing_set_evicts_no_more_than_its_settled_size_needs() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "volatile-lru"])
            .ok()
    );
    let value = "v".repeat(1000);
    for i in 0..3000 {
        c.cmd(&["SET", &format!("small:{i}"), &value, "EX", "100000"]);
    }
    let limit = c.limit_to(2 * MB);
    // 105,000 members: past the doublings at 25,088, 50,176 and 100,352,
    // whose old arrays are 256 KiB, 512 KiB and 1 MiB, and stopped just
    // after the last, while its growth is still in progress: the writes'
    // own steps move about 8,000 members a command, and the background
    // finishes it once they stop. Memory is over the limit from about
    // 60,000 members on.
    let mut added = 0;
    while added < 105_000 {
        cmd_with(&mut c, &["SADD", "big"], &members(added, 1000));
        added += 1000;
    }
    assert_eq!(
        c.cmd(&["EXISTS", "big"]).i(),
        1,
        "the growing set was evicted"
    );
    assert!(
        c.evicted() > 0,
        "nothing was evicted: the limit was never reached"
    );
    // Whatever a resize still holds is given back within a second.
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let used = c.used_memory();
    // Evictions are made before a write, so the last write may leave memory
    // a little over.
    assert!(
        used <= limit + 64 * KB,
        "used {used} over the limit {limit}"
    );
    // Eviction stops as soon as memory is under the limit: what is left
    // below it is a few small keys, never an old array's 512 KiB or 1 MiB.
    assert!(
        limit - used < 256 * KB,
        "{} bytes under the limit after {} evictions: more was evicted than the set's size needs",
        limit - used,
        c.evicted()
    );
    c.lift_the_limit();
}

/// The same for a hash (#764 step 3): a large hash's table grows through
/// the same doublings, and the arrays its resize holds are given back
/// before the limit is judged.
#[test]
fn a_growing_hash_evicts_no_more_than_its_settled_size_needs() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "volatile-lru"])
            .ok()
    );
    let value = "v".repeat(1000);
    for i in 0..4000 {
        c.cmd(&["SET", &format!("small:{i}"), &value, "EX", "100000"]);
    }
    let limit = c.limit_to(2 * MB);
    // 105,000 fields: past the doublings at 25,088, 50,176 and 100,352,
    // stopped just after the last, while its growth is still in progress.
    let mut added = 0;
    while added < 105_000 {
        let pairs: Vec<String> = members(added, 1000)
            .into_iter()
            .flat_map(|f| [f, "v".to_string()])
            .collect();
        cmd_with(&mut c, &["HSET", "big"], &pairs);
        added += 1000;
    }
    assert_eq!(
        c.cmd(&["EXISTS", "big"]).i(),
        1,
        "the growing hash was evicted"
    );
    assert!(
        c.evicted() > 0,
        "nothing was evicted: the limit was never reached"
    );
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let used = c.used_memory();
    assert!(
        used <= limit + 64 * KB,
        "used {used} over the limit {limit}"
    );
    assert!(
        limit - used < 256 * KB,
        "{} bytes under the limit after {} evictions: more was evicted than the hash's size needs",
        limit - used,
        c.evicted()
    );
    c.lift_the_limit();
}

/// The same for a sorted set (#875): a large sorted set's table grows
/// through the same doublings, and the arrays its resize holds are given
/// back before the limit is judged. (Its index of members in order is
/// allocated as members come, and stays.)
#[test]
fn a_growing_sorted_set_evicts_no_more_than_its_settled_size_needs() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory-policy", "volatile-lru"])
            .ok()
    );
    let value = "v".repeat(1000);
    for i in 0..8000 {
        c.cmd(&["SET", &format!("small:{i}"), &value, "EX", "100000"]);
    }
    let limit = c.limit_to(4 * MB);
    // 105,000 members: past the doublings at 25,088, 50,176 and 100,352,
    // stopped just after the last, while its growth is still in progress.
    let mut added = 0;
    while added < 105_000 {
        let pairs: Vec<String> = members(added, 1000)
            .into_iter()
            .enumerate()
            .flat_map(|(i, m)| [(added + i).to_string(), m])
            .collect();
        cmd_with(&mut c, &["ZADD", "big"], &pairs);
        added += 1000;
    }
    assert_eq!(
        c.cmd(&["EXISTS", "big"]).i(),
        1,
        "the growing sorted set was evicted"
    );
    assert!(
        c.evicted() > 0,
        "nothing was evicted: the limit was never reached"
    );
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let used = c.used_memory();
    assert!(
        used <= limit + 64 * KB,
        "used {used} over the limit {limit}"
    );
    assert!(
        limit - used < 256 * KB,
        "{} bytes under the limit after {} evictions: more was evicted than the sorted set's size needs",
        limit - used,
        c.evicted()
    );
    c.lift_the_limit();
}

/// The same for a hash of many short fields.
#[test]
fn noeviction_refuses_a_growing_hash_at_the_limit_and_memory_usage_says_why() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    grow_until_refused(&mut c, "hash", |c, from| {
        let pairs: Vec<String> = members(from, 100)
            .into_iter()
            .flat_map(|f| [f, "v".to_string()])
            .collect();
        cmd_with(c, &["HSET", "hash"], &pairs)
    });
}

/// And for a hash whose fields have times to live, which hold a second copy
/// of each field's name.
#[test]
fn noeviction_refuses_a_hash_with_field_ttls_at_the_limit_and_memory_usage_says_why() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    grow_until_refused(&mut c, "hash", |c, from| {
        let fields = members(from, 100);
        let pairs: Vec<String> = fields
            .iter()
            .flat_map(|f| [f.clone(), "v".to_string()])
            .collect();
        let added = cmd_with(c, &["HSET", "hash"], &pairs);
        if added.is_err() {
            return added;
        }
        let ttl = cmd_with(
            c,
            &["HPEXPIRE", "hash", "3600000", "FIELDS", "100"],
            &fields,
        );
        if ttl.is_err() { ttl } else { added }
    });
}

/// Writing values over with values as long, near the limit, adds nothing:
/// none of it is refused.
#[test]
fn noeviction_allows_writing_over_hash_values_near_the_limit() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let limit = c.limit_to(MB);
    let mut keys = 0;
    loop {
        let pairs: Vec<String> = members(0, 65)
            .into_iter()
            .flat_map(|f| [f, "a".repeat(16)])
            .collect();
        if cmd_with(&mut c, &["HSET", &format!("h{keys}")], &pairs).is_err() {
            break;
        }
        keys += 1;
        assert!(keys < 10_000);
    }
    // Some room again: a few hashes deleted, until 64 KB is free (#681).
    //
    // One hash deleted left whatever room the limit happened to fall at,
    // anywhere from nothing to one hash (about 9 KB). What the server uses
    // besides the keys is in what is counted against the limit too: the
    // command being run, read before it is checked (about 3 KB here, more
    // when it comes in pieces), and allocations the server makes once under
    // load (about 21 KB measured, with a thread's worth of resident memory).
    // A room of a few KB was eaten, and the first write over was refused.
    const ROOM: i64 = 64 << 10;
    let mut deleted = 0;
    while c.used_memory() > limit - ROOM {
        assert_eq!(c.cmd(&["DEL", &format!("h{deleted}")]).i(), 1);
        deleted += 1;
        assert!(deleted < keys / 2, "{deleted} of {keys} hashes deleted");
    }
    for round in 0..20 {
        for k in deleted..keys.min(deleted + 49) {
            let fill = if round % 2 == 0 { "b" } else { "c" };
            let pairs: Vec<String> = members(0, 65)
                .into_iter()
                .flat_map(|f| [f, fill.repeat(16)])
                .collect();
            let reply = cmd_with(&mut c, &["HSET", &format!("h{k}")], &pairs);
            assert_eq!(reply, V::Int(0), "round {round}, h{k}: {reply:?}");
        }
    }
    assert!(c.used_memory() <= limit);
    assert_eq!(c.evicted(), 0);
}

/// Under `allkeys-lru`, sets of 65 members (just past a table doubling, so
/// most of each is table) are evicted to keep the process under its limit,
/// and what is left reports, in all, about what is in use.
#[test]
fn allkeys_lru_keeps_sets_under_the_limit_and_their_usage_adds_up() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    let before = c.used_memory();
    let limit = c.limit_to(4 * MB);
    let set = members(0, 65);
    let written = 3000;
    for i in 0..written {
        let reply = cmd_with(&mut c, &["SADD", &format!("s{i}")], &set);
        assert_eq!(reply, V::Int(65), "write {i}: {reply:?}");
    }
    let used = c.used_memory();
    assert!(
        used <= limit + MB / 4,
        "{used} in use, the limit is {limit}"
    );
    // Lift the limit before reading the counters. Room is made before any
    // command runs, so with the limit still in place an eviction may land
    // between the read of `evicted_keys` and the lift, and the sum then
    // falls one key short of what was written.
    c.lift_the_limit();
    let evicted = c.evicted();
    assert!(evicted > 0, "nothing was evicted");
    let left = c.cmd(&["DBSIZE"]).i();
    assert_eq!(left + evicted, written as i64);

    let reported: i64 = (0..written)
        .filter_map(|i| match c.cmd(&["MEMORY", "USAGE", &format!("s{i}")]) {
            V::Int(n) => Some(n),
            _ => None,
        })
        .sum();
    let in_use = c.used_memory() - before;
    assert!(
        (in_use * 9 / 10..=in_use * 11 / 10).contains(&reported),
        "{left} sets report {reported} bytes, {in_use} are in use"
    );
}

/// Under `volatile-lru`, only hashes with a time to live go: hashes without
/// one are written until every hash with one has been evicted, and then a
/// write that adds is refused.
#[test]
fn volatile_lru_evicts_only_hashes_with_a_ttl() {
    let server = Server::start(&["--maxmemory-policy", "volatile-lru"]);
    let mut c = server.conn();
    let pairs: Vec<String> = members(0, 65)
        .into_iter()
        .flat_map(|f| [f, "v".to_string()])
        .collect();
    let limit = c.limit_to(2 * MB);
    for i in 0..50 {
        cmd_with(&mut c, &["HSET", &format!("kept{i}")], &pairs);
    }
    for i in 0..50 {
        let key = format!("ttl{i}");
        cmd_with(&mut c, &["HSET", &key], &pairs);
        assert_eq!(c.cmd(&["EXPIRE", &key, "100000"]).i(), 1);
    }
    assert_eq!(c.evicted(), 0);
    let mut more = 0;
    let refused = loop {
        let reply = cmd_with(&mut c, &["HSET", &format!("more{more}")], &pairs);
        if reply.is_err() {
            break reply;
        }
        more += 1;
        assert!(more < 50_000, "never refused");
    };
    assert!(
        refused.s().starts_with("OOM command not allowed"),
        "{refused:?}"
    );
    assert_eq!(c.surviving("ttl", 50), 0, "a hash with a TTL was left");
    assert_eq!(c.evicted(), 50);
    assert_eq!(c.surviving("kept", 50), 50);
    assert_eq!(c.surviving("more", more), more);
    assert!(c.used_memory() <= limit + MB / 4);
}

/// And for a sorted set, whose members are in two indexes.
#[test]
fn noeviction_refuses_a_growing_sorted_set_at_the_limit_and_memory_usage_says_why() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    grow_until_refused(&mut c, "zset", |c, from| {
        let pairs: Vec<String> = members(from, 100)
            .into_iter()
            .enumerate()
            .flat_map(|(i, m)| [(from + i).to_string(), m])
            .collect();
        cmd_with(c, &["ZADD", "zset"], &pairs)
    });
}

/// A document that is evicted leaves its indexes with its key: the store
/// says so for every key it takes out, and eviction no longer does. What
/// the index of vectors finds, and what the postings list, are the
/// documents that are left.
#[test]
fn an_evicted_document_leaves_its_indexes() {
    const DOCS: usize = 3000;
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    let create = "FT.CREATE docs ON HASH PREFIX 1 doc: SCHEMA kind TAG vec VECTOR FLAT 6 TYPE \
                  FLOAT32 DIM 2 DISTANCE_METRIC L2";
    let create: Vec<&str> = create.split_whitespace().collect();
    assert!(c.cmd(&create).ok());
    // An index of vectors alone, which counts its documents by their keys.
    let create = "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 \
                  DIM 2 DISTANCE_METRIC L2";
    let create: Vec<&str> = create.split_whitespace().collect();
    assert!(c.cmd(&create).ok());
    // Two little-endian floats, both 2.0: bytes that are text as well.
    let vector = "\0\0\0@\0\0\0@";
    let value = value();

    // Room for about half of the documents.
    c.limit_to(3 * MB / 2);
    for i in 0..DOCS {
        let wrote = c.cmd(&[
            "HSET",
            &format!("doc:{i}"),
            "kind",
            "book",
            "vec",
            vector,
            "pad",
            &value,
        ]);
        assert_eq!(wrote, V::Int(3), "write {i}");
    }
    c.lift_the_limit();
    let evicted = c.evicted();
    assert!(evicted > 500, "only {evicted} documents were evicted");
    let left = c.surviving("doc:", DOCS);
    assert!(left > 0 && left < DOCS, "{left} documents are left");

    let count = DOCS.to_string();
    let nearest = c.cmd(&[
        "FT.SEARCH",
        "docs",
        &format!("*=>[KNN {count} @vec $q]"),
        "PARAMS",
        "2",
        "q",
        vector,
        "NOCONTENT",
        "LIMIT",
        "0",
        &count,
        "DIALECT",
        "2",
    ]);
    let V::Arr(nearest) = nearest else {
        panic!("{nearest:?}");
    };
    assert_eq!(nearest.len() - 1, left, "the index of vectors");
    for key in &nearest[1..] {
        assert_eq!(c.cmd(&["EXISTS", key.s()]), V::Int(1), "{key:?} is gone");
    }

    let V::Arr(info) = c.cmd(&["FT.INFO", "docs"]) else {
        panic!("no FT.INFO");
    };
    let listed = info
        .iter()
        .position(|field| *field == V::Str("doc_ids".into()))
        .map(|at| info[at + 1].i());
    assert_eq!(listed, Some(left as i64), "the postings");
    for index in ["docs", "vectors"] {
        let V::Arr(info) = c.cmd(&["FT.INFO", index]) else {
            panic!("no FT.INFO");
        };
        let counted = info
            .iter()
            .position(|field| *field == V::Str("num_docs".into()))
            .map(|at| info[at + 1].i());
        assert_eq!(counted, Some(left as i64), "num_docs of {index}");
    }
}

// ── Small keys, with the AOF and replicas ────────────────────────────────────
//
// What is on its way to the AOF and to the replicas is not counted against
// `maxmemory`, as in Redis, which leaves out its AOF buffer and its
// replicas' output buffers: a key evicted gives back what it took, and its
// `DEL` on the way to the AOF and the replicas is not counted. `INFO`
// reports the AOF's as `mem_aof_buffer`. Keys of 40 bytes with values of a
// byte, the smallest an eviction gives back.

/// Old keys written before the limit is set, and new keys written after.
const SMALL_KEYS: usize = 100_000;
const SMALL_WRITES: usize = 20_000;

fn small_key(prefix: &str, i: usize) -> String {
    format!("{prefix}:{i:036}")
}

/// The I/O models to run a test on: both, where there are two.
fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    }
}

impl Conn {
    /// What is counted against `maxmemory` and what is not, read once the
    /// TAG and NUMERIC postings of `index` and the counted figure have not
    /// changed for a second: the merging those postings do after writes
    /// (each `QUIET` pause starts one) is over.
    fn quiet_index_memory(&mut self, index: &str) -> (i64, i64) {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut last: Option<(Vec<i64>, i64)> = None;
        let mut since = Instant::now();
        loop {
            let V::Arr(info) = self.cmd(&["FT.INFO", index]) else {
                panic!("no FT.INFO {index}");
            };
            let postings: Vec<i64> = info
                .chunks(2)
                .filter_map(|pair| match pair {
                    [V::Str(name), V::Int(bytes)] if name.starts_with("postings_") => Some(*bytes),
                    _ => None,
                })
                .collect();
            assert!(!postings.is_empty(), "no postings in FT.INFO {index}");
            let fields = self.memory_fields(&["used_memory", "mem_not_counted_for_evict"]);
            let (counted, not_counted) = (fields[0] - fields[1], fields[1]);
            let same = last
                .as_ref()
                .is_some_and(|(p, c)| *p == postings && (counted - c).abs() < 64 * KB);
            if !same {
                last = Some((postings, counted));
                since = Instant::now();
            } else if since.elapsed() >= Duration::from_secs(1) {
                return (counted, not_counted);
            }
            assert!(
                Instant::now() < deadline,
                "the postings of {index} did not settle"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Fields of one `INFO memory` reply.
    fn memory_fields(&mut self, names: &[&str]) -> Vec<i64> {
        let reply = self.cmd(&["INFO", "memory"]);
        names
            .iter()
            .map(|name| {
                reply
                    .s()
                    .lines()
                    .find_map(|line| line.strip_prefix(&format!("{name}:")))
                    .unwrap_or_else(|| panic!("no {name} in INFO memory"))
                    .trim()
                    .parse()
                    .unwrap()
            })
            .collect()
    }

    /// [`Conn::counted`], from one `INFO memory` reply.
    fn counted_now(&mut self) -> i64 {
        let fields = self.memory_fields(&["used_memory", "mem_not_counted_for_evict"]);
        fields[0] - fields[1]
    }

    /// Wait until nothing is on its way to the AOF.
    #[cfg(feature = "lua")]
    fn aof_caught_up(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let queued = self.memory_fields(&["mem_aof_buffer"])[0];
            if queued == 0 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{queued} bytes still queued for the AOF"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

struct SmallKeysRun {
    master: Server,
    replica: Option<Server>,
    limit: i64,
    evicted: i64,
    refused: Vec<(usize, V)>,
    /// The most memory use (`used_memory` less `mem_not_counted_for_evict`)
    /// went over the limit by, read after each batch of writes.
    most_over: i64,
}

impl SmallKeysRun {
    /// `SMALL_KEYS` keys of 40 bytes with values of a byte; the limit set
    /// 256 KB over what that uses; then `SMALL_WRITES` new keys, pipelined
    /// a thousand at a time. On the I/O model `model`.
    fn run(aof: bool, replica: bool, model: &str) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let master = Server::start_in(
            dir,
            &[
                "--io-model",
                model,
                "--maxmemory-policy",
                "allkeys-lru",
                "--appendonly",
                if aof { "yes" } else { "no" },
                "--appendfsync",
                "everysec",
                "--repl-backlog-size",
                "1048576",
            ],
        );
        let mut m = master.conn();
        if model == "uring" {
            assert_eq!(m.info("server", "multiplexing_api"), "io_uring");
        }
        let replica = replica.then(|| {
            let replica = Server::start(&[]);
            let mut r = replica.conn();
            assert!(
                r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                    .ok()
            );
            r.wait_for("replication", "master_link_status", "up");
            replica
        });
        for batch in 0..SMALL_KEYS / 1000 {
            let keys: Vec<String> = (0..1000)
                .map(|i| small_key("old", batch * 1000 + i))
                .collect();
            let mut args = vec!["MSET"];
            for k in &keys {
                args.extend([k.as_str(), "v"]);
            }
            assert!(m.cmd(&args).ok());
        }
        let limit = m.limit_to(256 * KB);
        let mut refused = Vec::new();
        let mut most_over = i64::MIN;
        for batch in 0..SMALL_WRITES / 1000 {
            let mut buf = Vec::new();
            for i in 0..1000 {
                let k = small_key("new", batch * 1000 + i);
                buf.extend_from_slice(
                    format!("*3\r\n$3\r\nSET\r\n${}\r\n{k}\r\n$1\r\nv\r\n", k.len()).as_bytes(),
                );
            }
            m.writer.write_all(&buf).unwrap();
            for i in 0..1000 {
                let reply = m.read();
                if !reply.ok() {
                    refused.push((batch * 1000 + i, reply));
                }
            }
            most_over = most_over.max(m.counted_now() - limit);
        }
        m.lift_the_limit();
        let evicted = m.evicted();
        SmallKeysRun {
            master,
            replica,
            limit,
            evicted,
            refused,
            most_over,
        }
    }

    /// Every write went through; about as many keys were evicted as the
    /// new ones needed room for, not the keyspace; and memory use stayed
    /// within a batch's worth of the limit.
    fn took_only_the_room_needed(&self, model: &str) {
        assert!(
            self.refused.is_empty(),
            "{model}: {} writes refused, the first {:?}, with {} keys evicted",
            self.refused.len(),
            self.refused.first(),
            self.evicted
        );
        // The new keys are the old ones' size: room for each is made by
        // evicting about one, less the 256 KB there was room for.
        let needed = SMALL_WRITES as i64;
        assert!(
            self.evicted > 0 && self.evicted <= 2 * needed,
            "{model}: {} keys evicted to make room for {needed}",
            self.evicted
        );
        assert!(
            self.most_over <= 256 * KB,
            "{model}: memory use went {} bytes over the limit of {}",
            self.most_over,
            self.limit
        );
    }
}

#[test]
fn small_keys_evicted_with_the_aof_and_a_replica_on_take_only_the_room_needed() {
    for &model in io_models() {
        SmallKeysRun::run(true, true, model).took_only_the_room_needed(model);
    }
}

#[test]
fn small_keys_evicted_with_a_replica_take_only_the_room_needed() {
    SmallKeysRun::run(false, true, "tokio").took_only_the_room_needed("tokio");
}

#[test]
fn small_keys_evicted_with_the_aof_on_take_only_the_room_needed() {
    for &model in io_models() {
        SmallKeysRun::run(true, false, model).took_only_the_room_needed(model);
    }
}

/// Every key, by `SCAN`, sorted.
fn all_keys(c: &mut Conn) -> Vec<String> {
    let mut keys = Vec::new();
    let mut cursor = "0".to_string();
    loop {
        let V::Arr(reply) = c.cmd(&["SCAN", &cursor, "COUNT", "10000"]) else {
            panic!("SCAN");
        };
        cursor = reply[0].s().to_string();
        let V::Arr(batch) = &reply[1] else {
            panic!("SCAN keys");
        };
        keys.extend(batch.iter().map(|k| k.s().to_string()));
        if cursor == "0" {
            break;
        }
    }
    keys.sort();
    keys.dedup();
    keys
}

/// Evictions reach the replica and the AOF as `DEL`s, in order with the
/// writes: once the replica has the whole stream, it has exactly the
/// master's keys, and so does the AOF, loaded again.
#[test]
fn the_replica_and_the_aof_end_with_the_masters_keys_after_small_keys_are_evicted() {
    let run = SmallKeysRun::run(true, true, "tokio");
    run.took_only_the_room_needed("tokio");
    let mut m = run.master.conn();
    let mut r = run.replica.as_ref().unwrap().conn();
    let keys = all_keys(&mut m);
    assert_eq!(
        keys.len() as i64,
        (SMALL_KEYS + SMALL_WRITES) as i64 - run.evicted
    );
    assert_eq!(m.cmd(&["WAIT", "1", "20000"]).i(), 1);
    // The replica has applied the whole stream: its offset is the master's
    // (or past it, by a PING since).
    let offset: i64 = m.info("replication", "master_repl_offset").parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let at: i64 = r.info("replication", "slave_repl_offset").parse().unwrap();
        if at >= offset {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the replica is at {at}, not {offset}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.evicted(), 0, "replica evicted_keys");
    assert!(all_keys(&mut r) == keys, "replica keyspace check");
    let synced = m.cmd(&["WAITAOF", "1", "0", "50000"]);
    assert!(
        matches!(&synced, V::Arr(counts) if counts[0].i() >= 1),
        "WAITAOF: {synced:?}"
    );
    // Once the AOF and the replica have it all, nothing is left out of what
    // is counted: what was on its way is left out only while it is.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (held, aof) = (
            m.not_counted_besides_the_backlog(),
            m.info("memory", "mem_aof_buffer"),
        );
        if held == 0 && aof == "0" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{held} bytes still not counted, {aof} of them for the AOF"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(m);
    let dir = run.master.kill_keeping_its_files();
    let reloaded = Server::start_in(dir, &["--appendonly", "yes"]);
    let mut l = reloaded.conn();
    assert!(
        all_keys(&mut l) == keys,
        "the keys loaded from the AOF are not the master's"
    );
}

/// What scripts write reaches the AOF through the same queue, and is
/// counted the same way: once the AOF has it all, memory use is where it
/// was, whatever went through the queue meanwhile. With a limit 2 MB over
/// what is used, under `noeviction`, 7 MB through the queue refuses no
/// write.
#[cfg(feature = "lua")]
#[test]
fn what_scripts_queue_for_the_aof_is_not_counted_once_written() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in(dir, &["--appendonly", "yes", "--appendfsync", "everysec"]);
    let mut c = server.conn();
    let value = "x".repeat(100);
    let script = "return redis.call('SET', KEYS[1], ARGV[1])";
    let evals = |c: &mut Conn, n: usize| {
        for _ in 0..n / 1000 {
            let mut buf = Vec::new();
            for _ in 0..1000 {
                buf.extend_from_slice(
                    format!(
                        "*5\r\n$4\r\nEVAL\r\n${}\r\n{script}\r\n$1\r\n1\r\n$1\r\nk\r\n${}\r\n{value}\r\n",
                        script.len(),
                        value.len()
                    )
                    .as_bytes(),
                );
            }
            c.writer.write_all(&buf).unwrap();
            for _ in 0..1000 {
                let reply = c.read();
                assert!(reply.ok(), "a script was refused: {reply:?}");
            }
        }
        c.aof_caught_up();
    };
    // Warmed up: the script compiled and cached, the queues' blocks made.
    evals(&mut c, 2_000);
    let before = c.counted_now();
    let limit = (before + 2 * MB).to_string();
    assert!(c.cmd(&["CONFIG", "SET", "maxmemory", &limit]).ok());
    // Each a record of about 140 bytes: 7 MB through the queue.
    evals(&mut c, 50_000);
    let after = c.counted_now();
    assert!(
        after - before < MB,
        "memory use went from {before} to {after} over 50,000 scripts writing one key"
    );
}

/// Past its cap, what is on its way to the AOF is counted again: with the
/// writer held (`aof-write`) and replies not waiting for it, records pile
/// up, and once more than the cap is queued, writes that find memory over
/// the limit are refused rather than evicting for it, and memory does not
/// grow without bound. Below the cap every write goes through, and once the
/// AOF has caught up, writes go through again.
#[test]
fn writes_are_refused_while_more_than_the_cap_is_queued_for_the_aof() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &[
            "--maxmemory-policy",
            "allkeys-lru",
            "--appendonly",
            "yes",
            "--appendfsync",
            "everysec",
        ],
        &[("KIVIDB_TEST_FAILPOINTS", "aof-write")],
    );
    let mut c = server.conn();
    assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
    let mb = "m".repeat(1 << 20);
    // The first write holds the writer, and everything after it queues.
    assert!(c.cmd(&["SET", "first", "x"]).ok());
    let held = server.dir.join("failpoint.aof-write.1");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !held.exists() {
        assert!(
            Instant::now() < deadline,
            "the AOF writer never got to {held:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    for i in 0..16 {
        assert!(c.cmd(&["SET", &format!("old{i}"), &mb]).ok());
    }
    let limit = c.counted_now() + 8 * MB;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    // An eighth of the limit, 64 MB at least; half of it under 128 MB.
    let cap = if limit < 128 * MB {
        limit / 2
    } else {
        (limit / 8).max(64 * MB)
    };
    let mut refused_at = None;
    for i in 0..200 {
        let queued = c.memory_fields(&["mem_aof_buffer"])[0];
        let reply = c.cmd(&["SET", &format!("new{i}"), &mb]);
        if reply.ok() {
            continue;
        }
        assert!(
            queued >= cap,
            "write {i} refused with {queued} bytes queued, under the cap {cap}: {reply:?}"
        );
        refused_at = Some(queued);
        break;
    }
    let queued = refused_at.expect("no write was refused with the writer held");
    // Within a few reckonings of the cap.
    assert!(
        queued <= cap + 32 * MB,
        "the first write refused found {queued} bytes queued"
    );
    // The writer goes on; once the AOF has caught up, writes go through.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        for entry in std::fs::read_dir(&server.dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("failpoint.aof-write.") {
                let _ = std::fs::remove_file(&path);
            }
        }
        if c.memory_fields(&["mem_aof_buffer"])[0] == 0 {
            break;
        }
        assert!(Instant::now() < deadline, "the AOF never caught up");
        std::thread::sleep(Duration::from_millis(10));
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let reply = c.cmd(&["SET", "after", &mb]);
        if reply.ok() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "writes are still refused: {reply:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// With no limit, a disk that does not keep up with the AOF (here the
/// writer held, `aof-write`) leaves records queued past what any cap would
/// leave out. When a limit is then set, the part past the cap is counted,
/// and a write from another client that finds memory over the limit for it
/// is refused with OOM although keys are left to evict: the refusal is
/// logged as the queues being behind, with the figures, and counted in
/// `oom_refused_queues_behind` as well as `errorstat_OOM`. Once the writer
/// has drained the queue, writes go through.
impl Server {
    /// A server whose AOF writer is held (`aof-write`, replies not waiting
    /// for it) with 100 MB of keys written and 100 MB queued for the AOF,
    /// and a limit then set 8 MB over the keys: what is queued past the cap
    /// is counted, and memory is over the limit for it alone. Its counters
    /// are reset after the limit is set.
    fn with_the_aof_behind(policy: &str) -> (Self, Conn) {
        let dir = tempfile::tempdir().unwrap().keep();
        let server = Server::start_in_env(
            dir,
            &[
                "--maxmemory-policy",
                policy,
                "--appendonly",
                "yes",
                "--appendfsync",
                "everysec",
            ],
            &[("KIVIDB_TEST_FAILPOINTS", "aof-write")],
        );
        let mut c = server.conn();
        assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
        let mb = "m".repeat(1 << 20);
        // The first write holds the writer, and everything after it queues.
        assert!(c.cmd(&["SET", "first", "x"]).ok());
        let held = server.dir.join("failpoint.aof-write.1");
        let deadline = Instant::now() + Duration::from_secs(30);
        while !held.exists() {
            assert!(
                Instant::now() < deadline,
                "the AOF writer never got to {held:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        for i in 0..100 {
            assert!(c.cmd(&["SET", &format!("old{i}"), &mb]).ok());
        }
        let queued = c.memory_fields(&["mem_aof_buffer"])[0];
        assert!(queued >= 100 * MB, "{queued} bytes queued for the AOF");
        let limit = c.counted_now() - queued + 8 * MB;
        assert!(
            c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
                .ok()
        );
        assert!(c.cmd(&["CONFIG", "RESETSTAT"]).ok());
        (server, c)
    }

    /// What `log` holds of the line a refusal while the queues are behind
    /// writes.
    fn logged_queues_behind(&self) -> bool {
        std::fs::read_to_string(self.dir.join("server.log"))
            .unwrap()
            .contains("on their way to the AOF and the replicas past the")
    }
}

/// What is left out of `maxmemory` for an AOF behind, with no replica, is
/// held to the cap (half the limit, under 128 MB): the room the replication
/// hub keeps for its buffers is the hub's, not the AOF's.
#[test]
fn what_is_left_out_for_an_aof_behind_is_held_to_the_cap() {
    let (_server, mut c) = Server::with_the_aof_behind("allkeys-lfu");
    let limit = c.memory_fields(&["maxmemory"])[0];
    assert!(limit < 128 * MB, "{limit}");
    let queued = c.memory_fields(&["mem_aof_buffer"])[0];
    assert!(queued > limit / 2 + 8 * MB, "{queued} bytes queued");
    let left_out = c.not_counted_besides_the_backlog();
    assert!(
        (limit / 2 - MB..=limit / 2).contains(&left_out),
        "{left_out} bytes left out for the AOF, with a cap of {} bytes",
        limit / 2
    );
}

/// An `EXEC` with memory over the limit for what is queued for the AOF is
/// counted as refused only when it is: one of reads runs and counts
/// nothing; one with a write is discarded (`EXECABORT`), counted once in
/// `oom_refused_queues_behind`.
#[test]
fn an_exec_is_counted_only_when_refused_while_the_aof_is_behind() {
    let (server, mut c) = Server::with_the_aof_behind("allkeys-lfu");
    let mut other = server.conn();
    assert!(other.cmd(&["MULTI"]).ok());
    assert_eq!(other.cmd(&["GET", "first"]).s(), "QUEUED");
    let reply = other.cmd(&["EXEC"]);
    assert!(
        matches!(&reply, V::Arr(items) if items.len() == 1),
        "an EXEC of reads: {reply:?}"
    );
    assert_eq!(c.info("stats", "oom_refused_queues_behind"), "0");
    assert!(other.cmd(&["MULTI"]).ok());
    assert_eq!(other.cmd(&["SET", "in-exec", "v"]).s(), "QUEUED");
    let reply = other.cmd(&["EXEC"]);
    assert!(
        reply.is_err() && reply.s().starts_with("EXECABORT"),
        "an EXEC with a write: {reply:?}"
    );
    assert_eq!(c.info("stats", "oom_refused_queues_behind"), "1");
    assert!(server.logged_queues_behind(), "no line names the queues");
}

/// A write in a script that starts with memory over the limit for what is
/// queued for the AOF is refused, counted once in
/// `oom_refused_queues_behind` and logged as the queues being behind.
#[cfg(feature = "lua")]
#[test]
fn a_script_write_refused_while_the_aof_is_behind_is_counted_once() {
    let (server, mut c) = Server::with_the_aof_behind("allkeys-lfu");
    let mut other = server.conn();
    let reply = other.cmd(&["EVAL", "return redis.call('SET', 'in-script', 'v')", "0"]);
    assert!(
        reply.is_err() && reply.s().contains("OOM"),
        "a script's write: {reply:?}"
    );
    assert_eq!(c.info("stats", "oom_refused_queues_behind"), "1");
    assert!(server.logged_queues_behind(), "no line names the queues");
    let log = std::fs::read_to_string(server.dir.join("server.log")).unwrap();
    assert!(
        !log.contains("nothing more can be evicted"),
        "the refusal was logged as nothing left to evict:\n{log}"
    );
}

#[test]
fn a_write_refused_while_the_aof_is_behind_is_logged_and_counted_as_such() {
    let dir = tempfile::tempdir().unwrap().keep();
    let server = Server::start_in_env(
        dir,
        &[
            "--maxmemory-policy",
            "allkeys-lfu",
            "--appendonly",
            "yes",
            "--appendfsync",
            "everysec",
        ],
        &[("KIVIDB_TEST_FAILPOINTS", "aof-write")],
    );
    let mut c = server.conn();
    assert!(c.cmd(&["CONFIG", "SET", "aof-ack-after-write", "no"]).ok());
    let mb = "m".repeat(1 << 20);
    // The first write holds the writer, and everything after it queues.
    assert!(c.cmd(&["SET", "first", "x"]).ok());
    let held = server.dir.join("failpoint.aof-write.1");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !held.exists() {
        assert!(
            Instant::now() < deadline,
            "the AOF writer never got to {held:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // 100 MB of keys, and 100 MB queued for the AOF, with no limit.
    for i in 0..100 {
        assert!(c.cmd(&["SET", &format!("old{i}"), &mb]).ok());
    }
    let queued = c.memory_fields(&["mem_aof_buffer"])[0];
    assert!(queued >= 100 * MB, "{queued} bytes queued for the AOF");
    // Room for the keys and 8 MB more, not for what is queued past the cap.
    let limit = c.counted_now() - queued + 8 * MB;
    assert!(
        c.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    assert!(c.cmd(&["CONFIG", "RESETSTAT"]).ok());
    let mut other = server.conn();
    let reply = other.cmd(&["SET", "new", "v"]);
    assert!(
        reply.is_err() && reply.s().starts_with("OOM"),
        "a write with {queued} bytes queued for the AOF: {reply:?}"
    );
    assert_eq!(c.info("stats", "oom_refused_queues_behind"), "1");
    assert!(
        c.cmd(&["INFO", "errorstats"])
            .s()
            .contains("errorstat_OOM:count=1"),
        "the refusal is an OOM error reply too"
    );
    assert!(
        c.cmd(&["EXISTS", "old99"]).i() == 1,
        "keys were left to evict"
    );
    let log = std::fs::read_to_string(server.dir.join("server.log")).unwrap();
    assert!(
        log.contains("on their way to the AOF and the replicas past the"),
        "no line names the queues being behind:\n{log}"
    );
    assert!(
        !log.contains("nothing more can be evicted"),
        "the refusal was logged as nothing left to evict:\n{log}"
    );
    // The writer goes on; once the AOF has caught up, writes go through.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        for entry in std::fs::read_dir(&server.dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("failpoint.aof-write.") {
                let _ = std::fs::remove_file(&path);
            }
        }
        if c.memory_fields(&["mem_aof_buffer"])[0] == 0 {
            break;
        }
        assert!(Instant::now() < deadline, "the AOF never caught up");
        std::thread::sleep(Duration::from_millis(10));
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let reply = other.cmd(&["SET", "after", "v"]);
        if reply.ok() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "writes are still refused: {reply:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A command that allocates as much as its arguments say (`BF.RESERVE`)
/// makes room for that before it runs when a client sends it, evicting
/// keys. Inside a transaction or a script it makes none, as Redis evicts
/// only before those start: nothing is evicted while they run, and the
/// command, which does not fit, is refused with `OOM` there. (The `EXEC`
/// here starts under the limit, set after the command was queued.)
#[cfg(feature = "lua")]
#[test]
fn a_sized_command_makes_room_before_it_and_none_inside_exec_or_a_script() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    let value = "o".repeat(1000);
    let fill = |c: &mut Conn| {
        for i in 0..2000 {
            assert!(c.cmd(&["SET", &format!("k{i}"), &value]).ok());
        }
    };
    fill(&mut c);
    c.limit_to(64 * KB);
    let reply = c.cmd(&["BF.RESERVE", "bf", "0.001", "500000"]);
    assert!(reply.ok(), "{reply:?}");
    assert!(c.evicted() > 0, "nothing was evicted for BF.RESERVE");

    c.lift_the_limit();
    assert!(c.cmd(&["FLUSHALL"]).ok());
    fill(&mut c);
    let before = c.evicted();
    // Queued with no limit (a command queued over the limit makes room as
    // it arrives, as in Redis); the limit is set from another connection
    // before the `EXEC`, which starts under it.
    assert!(c.cmd(&["MULTI"]).ok());
    assert_eq!(
        c.cmd(&["BF.RESERVE", "bf", "0.001", "500000"]).s(),
        "QUEUED"
    );
    server.conn().limit_to(64 * KB);
    let V::Arr(replies) = c.cmd(&["EXEC"]) else {
        panic!("EXEC did not run");
    };
    assert!(
        matches!(&replies[0], V::Err(e) if e.contains("OOM") || e.contains("maxmemory")),
        "BF.RESERVE inside EXEC: {:?}",
        replies[0]
    );
    assert_eq!(c.evicted(), before, "keys were evicted inside EXEC");

    let reply = c.cmd(&[
        "EVAL",
        "return redis.call('BF.RESERVE', KEYS[1], '0.001', '500000')",
        "1",
        "bf",
    ]);
    assert!(
        matches!(&reply, V::Err(e) if e.contains("OOM") || e.contains("maxmemory")),
        "BF.RESERVE inside a script: {reply:?}"
    );
    assert_eq!(c.evicted(), before, "keys were evicted inside a script");
}

/// Eviction takes the key's hash tag lock as any write to the key does. A
/// script running beside others under its hash tag writes a key of the tag
/// it was not given in `KEYS`, with that key the only one to evict
/// (`volatile-ttl`), while clients write over `maxmemory`: eviction waits
/// for the tag; replica and AOF match the master.
#[cfg(feature = "lua")]
#[test]
fn eviction_takes_the_victims_hash_tag_lock() {
    let dir = tempfile::tempdir().unwrap().keep();
    let master = Server::start_in(
        dir,
        &[
            "--maxmemory-policy",
            "volatile-ttl",
            "--appendonly",
            "yes",
            "--appendfsync",
            "everysec",
        ],
    );
    let replica = Server::start(&[]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    r.wait_for("replication", "master_link_status", "up");
    // Nothing else can be evicted: no other key has a time to live.
    let filler = "f".repeat(1024);
    for i in 0..1000 {
        assert!(m.cmd(&["SET", &format!("fill{i}"), &filler]).ok());
    }
    // Writes a key of its tag, then counts for a while: under the tag's
    // lock, beside other clients, once it has been seen to be quick. Not
    // refused for memory once it runs (`allow-oom`): what the writes below
    // read into their buffers would otherwise refuse its write.
    // It spins for two seconds (of CPU, `os.clock`), well within the
    // script time limit, rather than for a count of loops.
    let script = "#!lua flags=allow-oom\n\
                  if ARGV[1] == 'warm' then return 0 end \
                  redis.call('SET', ARGV[2], 'v', 'PX', 100000) \
                  local s = os.clock() while os.clock() - s < tonumber(ARGV[1]) do end return 1";
    let sha = warmed(&mut m, script, "{t}given");
    m.limit_to(256 * KB);
    let mut long = master.conn();
    assert!(long.cmd(&["CLIENT", "SETNAME", "long"]).ok());
    let watchers = ready_conns(&master, 8);
    let writers = ready_conns(&master, 8);
    let running =
        std::thread::spawn(move || long.cmd(&["EVALSHA", &sha, "1", "{t}given", "2", "{t}victim"]));
    self::running(watchers, "long");
    // Writes over the limit while it runs: the script's key, once written,
    // is the only one there is to evict (each write is refused until then,
    // and once it is gone).
    // From connections on every worker thread at once: one on the script's
    // own thread waits for the script to end.
    let big = "b".repeat(512 * 1024);
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        for mut writer in writers {
            let (big, done) = (&big, &done);
            scope.spawn(move || {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = writer.cmd(&["SET", "big", big]);
                }
            });
        }
        while m.evicted() == 0 && !running.is_finished() {
            std::thread::sleep(Duration::from_millis(1));
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    assert!(matches!(running.join().unwrap(), V::Int(_)));
    if m.evicted() == 0 {
        let _ = m.cmd(&["SET", "big", &big]);
    }
    assert_eq!(m.evicted(), 1, "evicted_keys");
    m.lift_the_limit();
    let keys = all_keys(&mut m);
    assert_eq!(m.cmd(&["WAIT", "1", "20000"]).i(), 1);
    let offset: i64 = m.info("replication", "master_repl_offset").parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let at: i64 = r.info("replication", "slave_repl_offset").parse().unwrap();
        if at >= offset {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the replica is at {at}, not {offset}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(all_keys(&mut r), keys, "replica keyspace check");
    let synced = m.cmd(&["WAITAOF", "1", "0", "50000"]);
    assert!(
        matches!(&synced, V::Arr(counts) if counts[0].i() >= 1),
        "WAITAOF: {synced:?}"
    );
    drop(m);
    let dir = master.kill_keeping_its_files();
    let reloaded = Server::start_in(dir, &["--appendonly", "yes"]);
    let mut l = reloaded.conn();
    assert_eq!(all_keys(&mut l), keys, "AOF reload keyspace check");
}

// ── Memory at the start of a script or a transaction ─────────────────────────
//
// As in Redis, memory is looked at once for a script or an `EXEC`: room is
// made before it starts, and what memory was then holds for the whole of
// it. Nothing is evicted while it runs, and a write in it is refused only
// if memory was over the limit when it started and nothing has been
// written yet.

/// `EVAL`, its body and arguments, as one command's bytes.
fn eval_bytes(body: &str, keys: &[&str], args: &[&str]) -> Vec<u8> {
    let numkeys = keys.len().to_string();
    let mut parts: Vec<&str> = vec!["EVAL", body, &numkeys];
    parts.extend_from_slice(keys);
    parts.extend_from_slice(args);
    command_bytes(&parts)
}

fn command_bytes(parts: &[&str]) -> Vec<u8> {
    let mut buf = format!("*{}\r\n", parts.len()).into_bytes();
    for part in parts {
        buf.extend_from_slice(format!("${}\r\n", part.len()).as_bytes());
        buf.extend_from_slice(part.as_bytes());
        buf.extend_from_slice(b"\r\n");
    }
    buf
}

/// A script that starts under the limit writes past it: none of its
/// writes is refused, and nothing is evicted while it runs. The command
/// after it makes room.
#[cfg(feature = "lua")]
#[test]
fn a_script_started_under_the_limit_writes_past_it_and_evicts_nothing_while_it_runs() {
    let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
    let mut c = server.conn();
    let value = "o".repeat(1000);
    for i in 0..1000 {
        assert!(c.cmd(&["SET", &format!("old{i}"), &value]).ok());
    }
    c.limit_to(64 * KB);
    // 2,000 keys of a kilobyte, 2 MB past the limit; the keys there are, as
    // the script sees them, before and after. (Room may have been made
    // before it started; none is made while it runs.)
    let body = "local before = redis.call('DBSIZE') \
                for i = 1, 2000 do redis.call('SET', 'new' .. i, string.rep('x', 1000)) end \
                return {before, redis.call('DBSIZE')}";
    let reply = c.cmd(&["EVAL", body, "0"]);
    let V::Arr(counts) = &reply else {
        panic!("{reply:?}");
    };
    assert_eq!(counts[1].i(), counts[0].i() + 2000, "{reply:?}");
    // The next command makes room.
    assert!(c.cmd(&["SET", "after", "x"]).ok());
    assert!(c.evicted() > 0, "nothing was evicted after the script");
}

/// A script that starts with memory over the limit, and nothing to evict
/// (`noeviction`), has its writes refused until it has written once (a
/// `DEL` is a write that adds nothing); one with a first line has to say
/// `allow-oom` or `no-writes` to run; reads are not refused.
#[cfg(feature = "lua")]
#[test]
fn a_script_started_over_the_limit_has_its_writes_refused_until_its_first() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["SET", "pad", &"p".repeat(100_000)]).ok());
    assert!(c.cmd(&["CONFIG", "SET", "maxmemory", "1"]).ok());
    assert_eq!(c.cmd(&["EVAL", "return 1", "0"]), V::Int(1));
    let refused = c.cmd(&["EVAL", "return redis.call('SET', 'a', 'b')", "0"]);
    assert!(
        matches!(&refused, V::Err(e) if e.starts_with("OOM")),
        "{refused:?}"
    );
    let after_a_write = c.cmd(&[
        "EVAL",
        "redis.call('DEL', 'nothing') return redis.call('SET', 'a', 'b')",
        "0",
    ]);
    assert!(after_a_write.ok(), "{after_a_write:?}");
    let first_line = c.cmd(&["EVAL", "#!lua\nreturn 1", "0"]);
    assert!(
        matches!(&first_line, V::Err(e) if e.starts_with("OOM")),
        "{first_line:?}"
    );
    let allowed = c.cmd(&[
        "EVAL",
        "#!lua flags=allow-oom\nreturn redis.call('SET', 'b', 'c')",
        "0",
    ]);
    assert!(allowed.ok(), "{allowed:?}");
    let reads = c.cmd(&[
        "EVAL",
        "#!lua flags=no-writes\nreturn redis.call('GET', 'a')",
        "0",
    ]);
    assert_eq!(reads.s(), "b");
}

/// Groups of writes at the limit, with the AOF on and a replica: a
/// thousand `SET`s of small keys at a time in one `EXEC` (or one script,
/// `script`). Room is made before each group, and none inside it: about as
/// many keys are evicted as the groups need, no write is refused, and the
/// replica ends with the master's keys. On I/O model `model`.
fn small_keys_in_groups(script: bool, model: &str) {
    let dir = tempfile::tempdir().unwrap().keep();
    let master = Server::start_in(
        dir,
        &[
            "--io-model",
            model,
            "--maxmemory-policy",
            "allkeys-lru",
            "--appendonly",
            "yes",
            "--appendfsync",
            "everysec",
            "--repl-backlog-size",
            "1048576",
        ],
    );
    let replica = Server::start(&[]);
    let (mut m, mut r) = (master.conn(), replica.conn());
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    r.wait_for("replication", "master_link_status", "up");
    const KEYS: usize = 50_000;
    const GROUPS: usize = 10;
    const GROUP: usize = 1000;
    for batch in 0..KEYS / 1000 {
        let keys: Vec<String> = (0..1000)
            .map(|i| small_key("old", batch * 1000 + i))
            .collect();
        let mut args = vec!["MSET"];
        for k in &keys {
            args.extend([k.as_str(), "v"]);
        }
        assert!(m.cmd(&args).ok());
    }
    m.limit_to(256 * KB);
    let body = "for i, k in ipairs(KEYS) do redis.call('SET', k, ARGV[1]) end return #KEYS";
    for g in 0..GROUPS {
        let keys: Vec<String> = (0..GROUP)
            .map(|i| small_key("new", g * GROUP + i))
            .collect();
        if script {
            let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
            m.writer
                .write_all(&eval_bytes(body, &refs, &["v"]))
                .unwrap();
            let reply = m.read();
            assert_eq!(reply, V::Int(GROUP as i64), "group {g}: {reply:?}");
        } else {
            let mut buf = command_bytes(&["MULTI"]);
            for k in &keys {
                buf.extend_from_slice(&command_bytes(&["SET", k, "v"]));
            }
            buf.extend_from_slice(&command_bytes(&["EXEC"]));
            m.writer.write_all(&buf).unwrap();
            assert!(m.read().ok());
            for _ in 0..GROUP {
                assert_eq!(m.read().s(), "QUEUED");
            }
            let V::Arr(replies) = m.read() else {
                panic!("group {g}: EXEC did not run");
            };
            assert!(
                replies.iter().all(V::ok),
                "group {g}: a write was refused: {:?}",
                replies.iter().find(|reply| !reply.ok())
            );
        }
    }
    m.lift_the_limit();
    let needed = (GROUPS * GROUP) as i64;
    let evicted = m.evicted();
    assert!(
        evicted > 0 && evicted <= 2 * needed,
        "{evicted} keys evicted to make room for {needed}"
    );
    let keys = all_keys(&mut m);
    assert_eq!(m.cmd(&["WAIT", "1", "20000"]).i(), 1);
    let offset: i64 = m.info("replication", "master_repl_offset").parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let at: i64 = r.info("replication", "slave_repl_offset").parse().unwrap();
        if at >= offset {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the replica is at {at}, not {offset}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(all_keys(&mut r) == keys, "replica keyspace check");
}

#[test]
fn small_keys_written_in_transactions_at_the_limit_take_only_the_room_needed() {
    for &model in io_models() {
        small_keys_in_groups(false, model);
    }
}

#[cfg(feature = "lua")]
#[test]
fn small_keys_written_by_scripts_at_the_limit_take_only_the_room_needed() {
    for &model in io_models() {
        small_keys_in_groups(true, model);
    }
}

// ── Memory checks in scripts and transactions, in detail ─────────────────────

/// A script that spins for `ARGV[1]` seconds of CPU, or returns at once
/// for `warm`; for the scripts that hold a hash tag while other clients
/// work. Run thrice with `warm` first, so that it is seen to be quick and
/// runs beside others under its tag.
#[cfg(feature = "lua")]
const SPINS: &str = "if ARGV[1] == 'warm' then return 0 end \
                     local s = os.clock() while os.clock() - s < tonumber(ARGV[1]) do end \
                     return 1";

/// Load `script` and run it thrice, quickly, with `KEYS[1]` `given`.
#[cfg(feature = "lua")]
fn warmed(c: &mut Conn, script: &str, given: &str) -> String {
    assert!(c.cmd(&["CONFIG", "SET", "lua-time-limit", "60000"]).ok());
    let sha = c.cmd(&["SCRIPT", "LOAD", script]).s().to_string();
    for _ in 0..3 {
        let reply = c.cmd(&["EVALSHA", &sha, "1", given, "warm", "warm"]);
        assert!(!reply.is_err(), "{reply:?}");
    }
    sha
}

/// Wait until the client named `name` is running a script, asking from
/// `watchers`, connections made before it started, all at once: one on the
/// script's own thread is not answered until the script ends. Returns one
/// that was answered while it ran, on another thread.
#[cfg(feature = "lua")]
fn running(watchers: Vec<Conn>, name: &str) -> Conn {
    let (seen_tx, seen_rx) = std::sync::mpsc::channel();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for mut c in watchers {
        let (seen_tx, stop) = (seen_tx.clone(), stop.clone());
        let name = format!("name={name} ");
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(30);
            while !stop.load(std::sync::atomic::Ordering::Relaxed) && Instant::now() < deadline {
                let list = c.cmd(&["CLIENT", "LIST"]);
                if list
                    .s()
                    .lines()
                    .any(|line| line.contains(&name) && line.contains("cmd=evalsha"))
                {
                    let _ = seen_tx.send(c);
                    return;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
    }
    let seen = seen_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("the script never started");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    seen
}

/// Memory over the limit from here: `room` bytes allowed, then a script
/// writing five times that, to `push1` .. `push10`, which is let through,
/// being under the limit when it starts. Nothing is evicted: the next
/// command makes room. (Not one big value: its command, read in, would
/// itself be over the limit.)
#[cfg(feature = "lua")]
fn push_over_the_limit(server: &Server, room: i64) -> i64 {
    push_over_the_limit_with(server, room, "push")
}

/// [`push_over_the_limit`], to keys `prefix1` .. `prefix10`.
#[cfg(feature = "lua")]
fn push_over_the_limit_with(server: &Server, room: i64, prefix: &str) -> i64 {
    let mut other = server.conn();
    let limit = other.limit_to(room);
    let body = "for i = 1, 10 do redis.call('SET', ARGV[2] .. i, string.rep('p', ARGV[1])) end \
                return 1";
    let reply = other.cmd(&["EVAL", body, "0", &(room / 2).to_string(), prefix]);
    assert_eq!(reply, V::Int(1));
    limit
}

/// A write refused inside a script (by its ACL rules, or for memory, by
/// `pcall`) is no write: the script's next write, memory having been over
/// the limit when it started, is also refused. (The `DEL` refused by the
/// ACL is one a script may run with memory over the limit.)
#[cfg(feature = "lua")]
#[test]
fn a_write_refused_inside_a_script_does_not_let_its_next_write_through() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(
        c.cmd(&["ACL", "SETUSER", "u", "on", ">pw", "~a*", "+@all"])
            .ok()
    );
    assert!(c.cmd(&["AUTH", "u", "pw"]).ok());
    push_over_the_limit(&server, 64 * KB);
    let after_acl = c.cmd(&[
        "EVAL",
        "redis.pcall('DEL', 'x') return redis.call('SET', 'a1', '1')",
        "0",
    ]);
    assert!(
        matches!(&after_acl, V::Err(e) if e.starts_with("OOM")),
        "after a write the ACL refused: {after_acl:?}"
    );
    let after_oom = c.cmd(&[
        "EVAL",
        "redis.pcall('SET', 'a2', '1') return redis.call('SET', 'a3', '1')",
        "0",
    ]);
    assert!(
        matches!(&after_oom, V::Err(e) if e.starts_with("OOM")),
        "after a write refused for memory: {after_oom:?}"
    );
    assert_eq!(c.cmd(&["EXISTS", "a1", "a2", "a3"]).i(), 0);
}

/// A function that may write is refused, memory over the limit when it is
/// called, unless it was registered `allow-oom`, as in Redis.
#[cfg(feature = "lua")]
#[test]
fn a_function_called_over_the_limit_runs_only_with_allow_oom() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let library = "#!lua name=lib\n\
        redis.register_function('w', function(keys, args) return redis.call('SET', keys[1], 'v') end)\n\
        redis.register_function{function_name='wo', \
            callback=function(keys, args) return redis.call('SET', keys[1], 'v') end, \
            flags={'allow-oom'}}";
    assert_eq!(c.cmd(&["FUNCTION", "LOAD", library]).s(), "lib");
    push_over_the_limit(&server, 64 * KB);
    let refused = c.cmd(&["FCALL", "w", "1", "f1"]);
    assert_eq!(
        refused,
        V::Err("OOM command not allowed when used memory > 'maxmemory'.".into())
    );
    let allowed = c.cmd(&["FCALL", "wo", "1", "f2"]);
    assert!(allowed.ok(), "{allowed:?}");
    assert_eq!(c.cmd(&["EXISTS", "f1", "f2"]).i(), 1);
}

/// Inside a transaction, memory over the limit when the `EXEC` starts, as
/// Redis: a script with a first line that does not say `allow-oom` keeps
/// the transaction from running, as a write does; one that says it runs;
/// one without a first line runs, and has its write refused.
#[cfg(feature = "lua")]
#[test]
fn scripts_in_a_transaction_over_the_limit_go_by_their_flags() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["MULTI"]).ok());
    let body = "#!lua\nreturn redis.call('SET', 'e1', 'v')";
    assert_eq!(c.cmd(&["EVAL", body, "0"]).s(), "QUEUED");
    push_over_the_limit(&server, 64 * KB);
    let refused = c.cmd(&["EXEC"]);
    assert_eq!(
        refused,
        V::Err(
            "EXECABORT Transaction discarded because of: OOM command not allowed when used \
             memory > 'maxmemory'."
                .into()
        )
    );
    assert!(c.cmd(&["MULTI"]).ok());
    for body in [
        "#!lua flags=allow-oom\nreturn redis.call('SET', 'e2', 'v')",
        "return redis.call('SET', 'e3', 'v')",
    ] {
        assert_eq!(c.cmd(&["EVAL", body, "0"]).s(), "QUEUED");
    }
    let V::Arr(replies) = c.cmd(&["EXEC"]) else {
        panic!("EXEC did not run");
    };
    assert!(replies[0].ok(), "{:?}", replies[0]);
    assert!(
        matches!(&replies[1], V::Err(e) if e.starts_with("OOM command not allowed")),
        "{:?}",
        replies[1]
    );
    assert_eq!(c.cmd(&["EXISTS", "e1", "e2", "e3"]).i(), 1);
}

/// An `EXEC` that finds memory over the limit and can make no room (under
/// `noeviction`, or a policy with nothing to evict), with a write queued
/// that adds to memory, is refused whole and the transaction discarded, as
/// Redis refuses it; one of reads only runs.
#[cfg(feature = "lua")]
#[test]
fn an_exec_that_can_make_no_room_for_its_writes_is_refused_whole() {
    for policy in ["noeviction", "volatile-lru"] {
        let server = Server::start(&["--maxmemory-policy", policy]);
        let mut c = server.conn();
        assert!(c.cmd(&["MULTI"]).ok());
        assert_eq!(c.cmd(&["SET", "t1", "v"]).s(), "QUEUED");
        assert_eq!(c.cmd(&["GET", "t1"]).s(), "QUEUED");
        push_over_the_limit(&server, 64 * KB);
        assert_eq!(
            c.cmd(&["EXEC"]),
            V::Err(
                "EXECABORT Transaction discarded because of: OOM command not allowed when used \
                 memory > 'maxmemory'."
                    .into()
            ),
            "{policy}"
        );
        assert_eq!(
            c.cmd(&["EXEC"]),
            V::Err("ERR EXEC without MULTI".into()),
            "{policy}"
        );
        assert_eq!(c.cmd(&["EXISTS", "t1"]).i(), 0, "{policy}");
        assert!(c.cmd(&["MULTI"]).ok());
        assert_eq!(c.cmd(&["GET", "push1"]).s(), "QUEUED");
        let V::Arr(replies) = c.cmd(&["EXEC"]) else {
            panic!("{policy}: a transaction of reads was refused");
        };
        assert_eq!(replies.len(), 1, "{policy}");
    }
}

/// An `EXEC` makes room before its commands, whatever the first of them
/// is: one the connection answers itself (`WAIT`, `AUTH`) too. The keys
/// counted inside it are those left once room was made.
#[cfg(feature = "lua")]
#[test]
fn an_exec_makes_room_before_its_commands_whatever_the_first_is() {
    for first in ["WAIT", "AUTH"] {
        let server = Server::start(&["--maxmemory-policy", "allkeys-lru"]);
        let mut c = server.conn();
        assert!(
            c.cmd(&["ACL", "SETUSER", "u", "on", ">pw", "~*", "&*", "+@all"])
                .ok()
        );
        let value = "o".repeat(1000);
        for i in 0..1000 {
            assert!(c.cmd(&["SET", &format!("old{i}"), &value]).ok());
        }
        assert!(c.cmd(&["MULTI"]).ok());
        let queued = if first == "WAIT" {
            c.cmd(&["WAIT", "0", "0"])
        } else {
            c.cmd(&["AUTH", "u", "pw"])
        };
        assert_eq!(queued.s(), "QUEUED");
        assert_eq!(c.cmd(&["DBSIZE"]).s(), "QUEUED");
        push_over_the_limit(&server, 64 * KB);
        let V::Arr(replies) = c.cmd(&["EXEC"]) else {
            panic!("{first}: EXEC did not run");
        };
        assert!(
            replies[1].i() < 1001,
            "{first}: nothing was evicted before the EXEC's commands ({:?})",
            replies[1]
        );
    }
}

/// A script that went past the limit (it started under it), applied by a
/// replica and replayed from the AOF, each with the same limit: nothing of
/// it is refused there and nothing evicted, and both end with the master's
/// keys.
#[cfg(feature = "lua")]
#[test]
fn a_script_that_went_past_the_limit_is_applied_whole_by_the_replica_and_the_aof() {
    let dir = tempfile::tempdir().unwrap().keep();
    let master = Server::start_in(
        dir,
        &[
            "--maxmemory-policy",
            "allkeys-lru",
            "--appendonly",
            "yes",
            "--appendfsync",
            "everysec",
            "--repl-backlog-size",
            "1048576",
        ],
    );
    let mut m = master.conn();
    let value = "o".repeat(1000);
    for i in 0..1000 {
        assert!(m.cmd(&["SET", &format!("old{i}"), &value]).ok());
    }
    let limit = m.limit_to(64 * KB);
    // The replica with the same limit from its start.
    let replica = Server::start(&[
        "--maxmemory",
        &limit.to_string(),
        "--maxmemory-policy",
        "allkeys-lru",
    ]);
    let mut r = replica.conn();
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    r.wait_for("replication", "master_link_status", "up");
    let body = "for i = 1, 2000 do redis.call('SET', 'new' .. i, string.rep('x', 1000)) end \
                return 2000";
    assert_eq!(m.cmd(&["EVAL", body, "0"]), V::Int(2000));
    // The next command makes room, on the master.
    assert!(m.cmd(&["SET", "after", "x"]).ok());
    assert!(m.evicted() > 0, "nothing was evicted after the script");
    m.lift_the_limit();
    let keys = all_keys(&mut m);
    assert_eq!(m.cmd(&["WAIT", "1", "20000"]).i(), 1);
    let offset: i64 = m.info("replication", "master_repl_offset").parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let at: i64 = r.info("replication", "slave_repl_offset").parse().unwrap();
        if at >= offset {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the replica is at {at}, not {offset}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.evicted(), 0, "replica evicted_keys");
    assert!(all_keys(&mut r) == keys, "replica keyspace check");
    let synced = m.cmd(&["WAITAOF", "1", "0", "50000"]);
    assert!(
        matches!(&synced, V::Arr(counts) if counts[0].i() >= 1),
        "WAITAOF: {synced:?}"
    );
    drop(m);
    let dir = master.kill_keeping_its_files();
    // Under `noeviction`, so that reading the keys back evicts none: a
    // write of the replay refused for memory would leave a key out.
    let reloaded = Server::start_in(
        dir,
        &[
            "--appendonly",
            "yes",
            "--maxmemory",
            &limit.to_string(),
            "--maxmemory-policy",
            "noeviction",
        ],
    );
    let mut l = reloaded.conn();
    assert!(all_keys(&mut l) == keys, "AOF reload keyspace check");
}

/// Every key under one hash tag, which a script holds: eviction finds them
/// all busy, and gives up in a bounded time, the write refused, rather
/// than holding the write gate while it tries each. (A connection on the
/// script's own thread waits for the script; the others do not.)
#[cfg(feature = "lua")]
#[test]
fn eviction_gives_up_quickly_when_every_key_is_under_a_busy_tag() {
    // Under `noeviction` until the script runs, so that nothing is evicted
    // before it holds the tag.
    let server = Server::start(&[]);
    let mut c = server.conn();
    let value = "o".repeat(200);
    for batch in 0..5 {
        let keys: Vec<String> = (0..1000)
            .map(|i| format!("{{t}}k{}", batch * 1000 + i))
            .collect();
        let mut args = vec!["MSET"];
        for k in &keys {
            args.extend([k.as_str(), value.as_str()]);
        }
        assert!(c.cmd(&args).ok());
    }
    let sha = warmed(&mut c, SPINS, "{t}given");
    // Nothing outside the tag to evict.
    push_over_the_limit_with(&server, 64 * KB, "{t}push");
    let mut long = server.conn();
    assert!(long.cmd(&["CLIENT", "SETNAME", "long"]).ok());
    let watchers = ready_conns(&server, 8);
    let spinning =
        std::thread::spawn(move || long.cmd(&["EVALSHA", &sha, "1", "{t}given", "6", "x"]));
    let mut beside = running(watchers, "long");
    assert!(
        beside
            .cmd(&["CONFIG", "SET", "maxmemory-policy", "allkeys-lru"])
            .ok()
    );
    let writers = ready_conns(&server, 8);
    let longest: Vec<(Duration, bool)> = std::thread::scope(|scope| {
        let handles: Vec<_> = writers
            .into_iter()
            .map(|mut writer| {
                scope.spawn(move || {
                    // The longest of three writes, and whether they were
                    // refused (nothing could be evicted while the script
                    // ran).
                    let mut longest = (Duration::ZERO, true);
                    for _ in 0..3 {
                        let started = Instant::now();
                        let reply = writer.cmd(&["SET", "w", "v"]);
                        longest.0 = longest.0.max(started.elapsed());
                        longest.1 &= matches!(&reply, V::Err(e) if e.starts_with("OOM"));
                    }
                    longest
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(
        !spinning.is_finished(),
        "the script ended before the writes"
    );
    let quickest = longest.iter().min().unwrap();
    assert!(
        quickest.0 < Duration::from_secs(1) && quickest.1,
        "eviction under a busy tag took {:?} at the least: {longest:?}",
        quickest.0
    );
    assert_eq!(spinning.join().unwrap(), V::Int(1));
}

// ── A replica and its limit ──────────────────────────────────────────────────

/// Wait until `r` has applied all its master `m` has sent.
fn caught_up(m: &mut Conn, r: &mut Conn) {
    assert_eq!(m.cmd(&["WAIT", "1", "20000"]).i(), 1);
    let offset: i64 = m.info("replication", "master_repl_offset").parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let at: i64 = r.info("replication", "slave_repl_offset").parse().unwrap();
        if at >= offset {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the replica is at {at}, not {offset}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `DEBUG DIGEST-VALUE` of each of `keys`, a hundred at a time.
fn digests(c: &mut Conn, keys: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in keys.chunks(100) {
        let mut args = vec!["DEBUG", "DIGEST-VALUE"];
        args.extend(chunk.iter().map(String::as_str));
        let V::Arr(reply) = c.cmd(&args) else {
            panic!("DEBUG DIGEST-VALUE");
        };
        out.extend(reply.iter().map(|d| d.s().to_string()));
    }
    out
}

/// A replica leaves eviction to its master, as Redis's do
/// (`replica-ignore-maxmemory yes`): given a limit below its dataset by
/// `CONFIG SET`, under an evicting policy, it keeps what its master has,
/// whatever it is sent (a read, a transaction, the master's writes).
/// Promoted, it evicts as a master does, at its next command.
#[test]
fn a_replica_leaves_eviction_to_its_master() {
    for &model in io_models() {
        let master = Server::start(&["--io-model", model]);
        let replica = Server::start(&["--io-model", model, "--maxmemory-policy", "allkeys-lru"]);
        let (mut m, mut r) = (master.conn(), replica.conn());
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        r.wait_for("replication", "master_link_status", "up");
        let value = "o".repeat(1000);
        for i in 0..4000 {
            assert!(m.cmd(&["SET", &format!("k{i}"), &value]).ok());
        }
        caught_up(&mut m, &mut r);
        // Well below what the keys take, and well above what the replica
        // takes without them (which moves by a megabyte or so).
        let limit = r.counted_now() - 1024 * KB;
        assert!(
            r.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
                .ok()
        );
        assert_eq!(r.cmd(&["GET", "k0"]).s(), value, "{model}");
        assert!(r.cmd(&["MULTI"]).ok());
        assert_eq!(r.cmd(&["GET", "k1"]).s(), "QUEUED");
        assert!(matches!(r.cmd(&["EXEC"]), V::Arr(_)), "{model}");
        for i in 4000..4050 {
            assert!(m.cmd(&["SET", &format!("k{i}"), &value]).ok());
        }
        caught_up(&mut m, &mut r);
        assert_eq!(r.evicted(), 0, "{model}: replica evicted_keys");
        assert_eq!(
            r.cmd(&["DBSIZE"]).i(),
            m.cmd(&["DBSIZE"]).i(),
            "{model}: DBSIZE"
        );
        let keys = all_keys(&mut m);
        assert_eq!(digests(&mut r, &keys), digests(&mut m, &keys), "{model}");
        // Promoted: the next command finds memory over the limit and evicts.
        assert!(r.cmd(&["REPLICAOF", "NO", "ONE"]).ok());
        let after = r.cmd(&["SET", "after", "x"]);
        assert!(after.ok(), "{model}: {after:?}");
        assert!(r.evicted() > 0, "{model}: evicted_keys");
        assert!(
            r.cmd(&["DBSIZE"]).i() > 0,
            "{model}: DBSIZE after promotion"
        );
    }
}

/// The replication backlog is not counted against `maxmemory`, nor is what
/// is queued for replicas: deleting keys gives none of it back. A master
/// with a replica, under `allkeys-lru`, its limit a little above its
/// dataset, takes a stream of writes of new keys and holds about as many
/// keys as the limit allows, the backlog (64 MB by default, far above the
/// limit; or 1 MB) filling meanwhile; its replica holds the same.
#[test]
fn the_replication_backlog_is_not_counted_against_maxmemory() {
    for &model in io_models() {
        for backlog in ["67108864", "1048576"] {
            let master = Server::start(&[
                "--io-model",
                model,
                "--maxmemory-policy",
                "allkeys-lru",
                "--repl-backlog-size",
                backlog,
            ]);
            let replica = Server::start(&["--io-model", model]);
            let (mut m, mut r) = (master.conn(), replica.conn());
            assert!(
                r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                    .ok()
            );
            r.wait_for("replication", "master_link_status", "up");
            let value = "o".repeat(1000);
            for i in 0..2000 {
                assert!(m.cmd(&["SET", &format!("old{i}"), &value]).ok());
            }
            caught_up(&mut m, &mut r);
            // 256 KB over what is counted now: the backlog is not.
            let limit = m.counted_now() + 256 * KB;
            assert!(
                m.cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
                    .ok()
            );
            // As many new keys again, a hundred to a pipeline.
            for batch in 0..20 {
                let mut buf = Vec::new();
                for i in 0..100 {
                    buf.extend_from_slice(&command_bytes(&[
                        "SET",
                        &format!("new{}", batch * 100 + i),
                        &value,
                    ]));
                }
                m.writer.write_all(&buf).unwrap();
                for _ in 0..100 {
                    let reply = m.read();
                    assert!(reply.ok(), "{model}, backlog {backlog}: {reply:?}");
                }
            }
            // The backlog's allocation is part of what is not counted.
            let fields = m.memory_fields(&["mem_not_counted_for_evict", "mem_replication_backlog"]);
            assert!(
                fields[1] > 0 && fields[0] >= fields[1],
                "{model}, backlog {backlog}: mem_not_counted_for_evict {},                  mem_replication_backlog {}",
                fields[0],
                fields[1]
            );
            // Any command over the limit makes room first: the limit taken
            // away, nothing more is evicted while the two are compared.
            m.lift_the_limit();
            caught_up(&mut m, &mut r);
            let keys = m.cmd(&["DBSIZE"]).i();
            // The limit holds the 2,000 keys there were and a little more:
            // Redis 8.10.2 holds 2,192 in the same run (its 1 MB backlog
            // counted, and full before the limit was set). The 64 MB
            // backlog doubles to 6.6 MB meanwhile: counted, that would leave
            // a few hundred at most. Nor are the buffers writes are copied
            // into for the hub counted, full or empty, however far they have
            // grown; nor what is queued for the replica when the writes end,
            // the batch its connection is writing included, which lets more
            // keys in the further behind it is. Measured on 4 CPUs, idle and
            // under load, each I/O model and backlog in each run: 1,969 to
            // 2,697 keys in 400 runs; with the batch in the replica's queue,
            // 2,061 to 2,935 in 100 runs under load.
            assert!(
                (1750..=3500).contains(&keys),
                "{model}, backlog {backlog}: {keys} keys held under a limit set for 2,000"
            );
            assert_eq!(r.cmd(&["DBSIZE"]).i(), keys, "{model}, backlog {backlog}");
            let names = all_keys(&mut m);
            assert_eq!(
                digests(&mut r, &names),
                digests(&mut m, &names),
                "{model}, backlog {backlog}"
            );
            // The room the hub kept for writes is let go of once it has
            // taken none for a second: nothing is left out then but the
            // backlog.
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let left_out = m.not_counted_besides_the_backlog();
                if left_out == 0 {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "{model}, backlog {backlog}: {left_out} bytes still left out besides the backlog"
                );
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// While writes are paused (`CLIENT PAUSE ... WRITE`), a transaction of
/// reads, which the pause does not hold, makes no room: nothing is evicted
/// and nothing goes down the replication stream, as for a single command.
#[test]
fn an_exec_makes_no_room_while_writes_are_paused() {
    for &model in io_models() {
        let master = Server::start(&["--io-model", model, "--maxmemory-policy", "allkeys-lru"]);
        let replica = Server::start(&["--io-model", model]);
        let (mut m, mut r) = (master.conn(), replica.conn());
        assert!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
                .ok()
        );
        r.wait_for("replication", "master_link_status", "up");
        let value = "o".repeat(1000);
        for i in 0..1000 {
            assert!(m.cmd(&["SET", &format!("old{i}"), &value]).ok());
        }
        caught_up(&mut m, &mut r);
        let mut pauser = master.conn();
        let mut c = master.conn();
        assert!(c.cmd(&["MULTI"]).ok());
        assert_eq!(c.cmd(&["GET", "old0"]).s(), "QUEUED");
        // Paused, then a limit under what is used: nothing makes room
        // while the pause lasts (`CONFIG SET maxmemory` included).
        assert!(pauser.cmd(&["CLIENT", "PAUSE", "5000", "WRITE"]).ok());
        m.limit_to(-200 * KB);
        let evicted = m.evicted();
        let offset = m.info("replication", "master_repl_offset");
        assert!(matches!(c.cmd(&["EXEC"]), V::Arr(_)), "{model}");
        assert_eq!(m.evicted(), evicted, "{model}: evicted_keys");
        assert_eq!(
            m.info("replication", "master_repl_offset"),
            offset,
            "{model}: master_repl_offset"
        );
        assert!(pauser.cmd(&["CLIENT", "UNPAUSE"]).ok());
    }
}

/// A `FUNCTION LOAD` queued in a transaction keeps it from running with
/// memory over the limit and no room to be made, as in Redis (`denyoom`).
#[cfg(feature = "lua")]
#[test]
fn a_function_load_queued_over_the_limit_is_refused_whole() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert!(c.cmd(&["MULTI"]).ok());
    let library = "#!lua name=queued\n\
        redis.register_function('q', function(keys, args) return 1 end)";
    assert_eq!(c.cmd(&["FUNCTION", "LOAD", library]).s(), "QUEUED");
    push_over_the_limit(&server, 64 * KB);
    assert_eq!(
        c.cmd(&["EXEC"]),
        V::Err(
            "EXECABORT Transaction discarded because of: OOM command not allowed when used \
             memory > 'maxmemory'."
                .into()
        )
    );
}

/// A script that started with memory over the limit has its first write
/// let through while `maxmemory` is off (0): that is its first write, and
/// its next one is not refused after a limit is set again, as in Redis.
#[cfg(feature = "lua")]
#[test]
fn a_write_let_through_while_maxmemory_is_off_is_a_scripts_first() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let script = "if ARGV[1] == 'warm' then return 0 end \
                  local s = os.clock() while os.clock() - s < tonumber(ARGV[1]) do end \
                  redis.call('SET', KEYS[1] .. ':a', 'v') \
                  s = os.clock() while os.clock() - s < tonumber(ARGV[1]) do end \
                  return redis.call('SET', KEYS[1] .. ':b', 'v')";
    let sha = warmed(&mut c, script, "{t}k");
    let limit = c.limit_to(-200 * KB);
    let mut long = server.conn();
    assert!(long.cmd(&["CLIENT", "SETNAME", "long"]).ok());
    let watchers = ready_conns(&server, 8);
    let spinning = std::thread::spawn(move || long.cmd(&["EVALSHA", &sha, "1", "{t}k", "1", "x"]));
    let mut beside = running(watchers, "long");
    assert!(beside.cmd(&["CONFIG", "SET", "maxmemory", "0"]).ok());
    // The first write goes through at about a second; the limit is back
    // before the second, at about two.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(
        beside
            .cmd(&["CONFIG", "SET", "maxmemory", &limit.to_string()])
            .ok()
    );
    let reply = spinning.join().unwrap();
    assert!(reply.ok(), "the script's second write: {reply:?}");
    assert_eq!(c.cmd(&["EXISTS", "{t}k:a", "{t}k:b"]).i(), 2);
}

/// A write queued in a transaction on a replica, which ignores
/// `maxmemory`, is not refused for memory: a replica answers it as a
/// replica does (its write is refused as read-only when the `EXEC` runs).
/// (On a master while writes are paused, a queued write is held by the
/// pause, and looked at when it ends, as in Redis.)
#[test]
fn a_write_queued_on_a_replica_is_not_refused_for_memory() {
    let master = Server::start(&[]);
    let replica = Server::start(&[]);
    let mut r = replica.conn();
    assert!(
        r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()])
            .ok()
    );
    r.wait_for("replication", "master_link_status", "up");
    r.limit_to(-200 * KB);
    assert!(r.cmd(&["MULTI"]).ok());
    let queued = r.cmd(&["SET", "inside", "v"]);
    assert!(
        !matches!(&queued, V::Err(e) if e.starts_with("OOM")),
        "{queued:?}"
    );
    let exec = r.cmd(&["EXEC"]);
    assert!(!matches!(&exec, V::Err(e) if e.contains("OOM")), "{exec:?}");
}
