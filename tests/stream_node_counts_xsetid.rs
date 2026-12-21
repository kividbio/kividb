#![allow(clippy::disallowed_methods)]
// `XSETID ... ENTRIESADDED` moves the starts of a stream's nodes with the
// count (#1086), so `radix-tree-keys`, `radix-tree-nodes` and `XTRIM ... ~`
// answer after it as Redis does. These tests raise and lower the count and
// check that a replica, a restart on the AOF and a snapshot give the same
// entries, and the same node counts where those are kept. The file has its
// own process: `tests/streams.rs` sets `stream-node-max-bytes` for all of its
// own.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
enum V {
    Simple(String),
    Error(String),
    Int(i64),
    Bulk(Vec<u8>),
    Array(Vec<V>),
    Nil,
}

impl V {
    fn arr(&self) -> &[V] {
        match self {
            V::Array(items) => items,
            V::Nil => &[],
            other => panic!("not an array: {other:?}"),
        }
    }

    fn str(&self) -> String {
        match self {
            V::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
            V::Simple(s) => s.clone(),
            V::Int(n) => n.to_string(),
            other => panic!("not a string: {other:?}"),
        }
    }

    fn int(&self) -> i64 {
        match self {
            V::Int(n) => *n,
            V::Bulk(_) => self.str().parse().unwrap(),
            other => panic!("not an integer: {other:?}"),
        }
    }

    /// A map reply in RESP2: alternating names and values.
    fn field(&self, name: &str) -> &V {
        let items = self.arr();
        let at = items
            .iter()
            .step_by(2)
            .position(|k| k.str() == name)
            .unwrap_or_else(|| panic!("no {name} in {self:?}"));
        &items[at * 2 + 1]
    }
}

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let stream = (0..200)
            .find_map(|_| {
                thread::sleep(Duration::from_millis(50));
                TcpStream::connect(("127.0.0.1", port)).ok()
            })
            .expect("could not connect to the server");
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Conn { stream, reader }
    }

    fn cmd<S: AsRef<[u8]>>(&mut self, args: &[S]) -> V {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            let arg = arg.as_ref();
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf).unwrap();
        self.read()
    }

    /// A command that must not fail.
    fn ok<S: AsRef<[u8]> + std::fmt::Debug>(&mut self, args: &[S]) -> V {
        let reply = self.cmd(args);
        assert!(!matches!(reply, V::Error(_)), "{args:?}: {reply:?}");
        reply
    }

    fn read(&mut self) -> V {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches("\r\n");
        match line.as_bytes().first() {
            Some(b'+') => V::Simple(line[1..].to_string()),
            Some(b'-') => V::Error(line[1..].to_string()),
            Some(b':') => V::Int(line[1..].parse().unwrap()),
            Some(b'$') => {
                let len: i64 = line[1..].parse().unwrap();
                if len < 0 {
                    return V::Nil;
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                V::Bulk(data)
            }
            Some(b'*') => {
                let n: i64 = line[1..].parse().unwrap();
                if n < 0 {
                    return V::Nil;
                }
                V::Array((0..n).map(|_| self.read()).collect())
            }
            _ => panic!("unexpected RESP line: {line:?}"),
        }
    }
}

/// Whether nothing has `port`. It is asked with a socket that is bound and
/// never listens. One that listened could be given a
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

/// A server process of its own, so it can be stopped and started again on
/// the same directory.
struct Server {
    child: Child,
    port: u16,
}

impl Server {
    /// On a port that was free a moment ago; on another if a server started
    /// alongside takes it first.
    fn start(dir: &Path, extra: &[&str]) -> Server {
        for _ in 0..5 {
            let port = free_port();
            let child = Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(dir)
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--dir", dir.to_str().unwrap()])
                .args(["--loglevel", "warning", "--update-check", "no"])
                .args(extra)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("could not start kividb");
            let mut server = Server { child, port };
            if server.is_listening() {
                return server;
            }
        }
        panic!("kividb did not start");
    }

    /// This server, not another, answers on its port.
    fn is_listening(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return false;
            }
            if TcpStream::connect(("127.0.0.1", self.port)).is_ok() {
                let me = format!("process_id:{}\r\n", self.child.id());
                return match self.conn().cmd(&["INFO", "server"]) {
                    V::Bulk(info) => String::from_utf8_lossy(&info).contains(&me),
                    _ => false,
                };
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// Ended at once, as a crash would end it.
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What one stream answers: its node counts and its entries.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    keys: i64,
    nodes: i64,
    len: i64,
    entries: V,
}

fn seen(c: &mut Conn, key: &str) -> Seen {
    let info = c.ok(&["XINFO", "STREAM", key]);
    Seen {
        keys: info.field("radix-tree-keys").int(),
        nodes: info.field("radix-tree-nodes").int(),
        len: c.ok(&["XLEN", key]).int(),
        entries: c.ok(&["XRANGE", key, "-", "+"]),
    }
}

fn add_entries(c: &mut Conn, key: &str, ids: std::ops::RangeInclusive<u32>, value: &str) {
    for ms in ids {
        c.ok(&["XADD", key, &format!("{ms}-0"), "f", value]);
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// A master that writes an AOF, a replica of it, and what the master
/// answered for each stream the last time it was looked at.
struct Rig {
    dir: tempfile::TempDir,
    _rdir: tempfile::TempDir,
    master: Option<Server>,
    replica: Option<Server>,
    mc: Conn,
    rc: Conn,
    marks: u32,
    last: Vec<(String, Seen)>,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let rdir = tempfile::tempdir().unwrap();
        let master = Server::start(dir.path(), &["--aof", "--appendfsync", "always"]);
        let replica = Server::start(
            rdir.path(),
            &["--replicaof", "127.0.0.1", &master.port.to_string()],
        );
        let mc = master.conn();
        let mut rc = replica.conn();
        wait_until("the replica did not sync", || {
            matches!(rc.cmd(&["INFO", "replication"]), V::Bulk(b)
                if String::from_utf8_lossy(&b).contains("master_link_status:up"))
        });
        Rig {
            dir,
            _rdir: rdir,
            master: Some(master),
            replica: Some(replica),
            mc,
            rc,
            marks: 0,
            last: Vec::new(),
        }
    }

    /// The replica has applied everything the master has sent so far.
    fn settle(&mut self) {
        self.marks += 1;
        let mark = self.marks.to_string();
        self.mc.ok(&["SET", "mark", &mark]);
        let rc = &mut self.rc;
        wait_until(
            "the replica did not catch up",
            || matches!(rc.cmd(&["GET", "mark"]), V::Bulk(b) if b == mark.as_bytes()),
        );
    }

    /// Looks at `keys` on the master and the replica: the same node counts and
    /// entries on both. Returns the master's.
    fn same_on_replica(&mut self, step: &str, keys: &[&str]) -> Vec<Seen> {
        self.settle();
        let mut out = Vec::new();
        for key in keys {
            let on_master = seen(&mut self.mc, key);
            let on_replica = seen(&mut self.rc, key);
            assert_eq!(on_master, on_replica, "{step}: {key} on the replica");
            self.last.retain(|(k, _)| k != key);
            self.last.push((key.to_string(), on_master.clone()));
            out.push(on_master);
        }
        out
    }

    /// The master, ended as a crash would end it and started on its AOF:
    /// every stream answers as it did.
    fn replay_aof(&mut self, step: &str) {
        self.replica.take().unwrap().kill();
        self.master.take().unwrap().kill();
        let master = Server::start(self.dir.path(), &["--aof", "--appendfsync", "always"]);
        self.mc = master.conn();
        for (key, before) in self.last.clone() {
            assert_eq!(
                seen(&mut self.mc, &key),
                before,
                "{step}: {key} after the AOF"
            );
        }
        self.master = Some(master);
    }
}

/// Redis 8.10.3: 250 entries are three nodes, and `XSETID` moves none.
#[test]
fn a_raised_entries_added_keeps_the_nodes_and_the_trim() {
    let mut rig = Rig::new();
    add_entries(&mut rig.mc, "s", 1..=250, "v");
    let s = rig.same_on_replica("loaded", &["s"]).remove(0);
    assert_eq!((s.keys, s.len), (3, 250));

    rig.mc.ok(&["XSETID", "s", "250-0", "ENTRIESADDED", "1250"]);
    let after = rig.same_on_replica("raised", &["s"]).remove(0);
    assert_eq!(after.keys, 3);
    assert_eq!((after.nodes, after.entries), (s.nodes, s.entries));

    assert_eq!(
        rig.mc.ok(&["XTRIM", "s", "MAXLEN", "~", "100"]),
        V::Int(100)
    );
    let trimmed = rig.same_on_replica("trimmed", &["s"]).remove(0);
    assert_eq!((trimmed.keys, trimmed.len), (2, 150));

    // Lowered to what it held, nodes and all.
    rig.mc.ok(&["XSETID", "s", "250-0", "ENTRIESADDED", "150"]);
    let lowered = rig.same_on_replica("lowered", &["s"]).remove(0);
    assert_eq!(lowered.keys, 2);
    assert_eq!(lowered.entries, trimmed.entries);

    rig.replay_aof("raised, trimmed, lowered");
}

/// Redis 8.10.3: after an exact trim to 10 entries, `XSETID` to a count of
/// 10, and 150 more entries, the stream is three nodes and a `~` trim to 100
/// takes the 10 of the first.
#[test]
fn a_lowered_entries_added_keeps_the_nodes_and_the_trim() {
    let mut rig = Rig::new();
    add_entries(&mut rig.mc, "l", 1..=300, "v");
    assert_eq!(rig.mc.ok(&["XTRIM", "l", "MAXLEN", "10"]), V::Int(290));
    rig.mc.ok(&["XSETID", "l", "300-0", "ENTRIESADDED", "10"]);
    rig.same_on_replica("lowered", &["l"]);
    add_entries(&mut rig.mc, "l", 301..=450, "v");
    let s = rig.same_on_replica("refilled", &["l"]).remove(0);
    assert_eq!((s.keys, s.len), (3, 160));

    assert_eq!(rig.mc.ok(&["XTRIM", "l", "MAXLEN", "~", "100"]), V::Int(10));
    let trimmed = rig.same_on_replica("trimmed", &["l"]).remove(0);
    assert_eq!((trimmed.keys, trimmed.len), (2, 150));

    rig.replay_aof("lowered, refilled, trimmed");
}

/// Nodes closed by `stream-node-max-bytes` move with the count as well, and
/// a raise, a lower and a raise again leave them where they were.
#[test]
fn nodes_of_bytes_move_with_the_count() {
    let mut rig = Rig::new();
    let wide = "x".repeat(300);
    add_entries(&mut rig.mc, "b", 1..=100, &wide);
    let first = rig.same_on_replica("loaded", &["b"]).remove(0);
    assert_eq!((first.keys, first.len), (8, 100));

    for (count, step) in [
        ("1100", "raised"),
        ("100", "lowered to what it holds"),
        ("5000000000", "raised past 32 bits"),
        ("100", "lowered again"),
    ] {
        rig.mc.ok(&["XSETID", "b", "100-0", "ENTRIESADDED", count]);
        let s = rig.same_on_replica(step, &["b"]).remove(0);
        assert_eq!((s.keys, s.nodes), (first.keys, first.nodes), "{step}");
        assert_eq!(s.entries, first.entries, "{step}");
    }

    // More entries after a raise, and a `~` trim over all of them.
    rig.mc.ok(&["XSETID", "b", "100-0", "ENTRIESADDED", "7000"]);
    add_entries(&mut rig.mc, "b", 101..=160, &wide);
    let grown = rig.same_on_replica("grown", &["b"]).remove(0);
    assert_eq!(grown.len, 160);
    let removed = rig.mc.ok(&["XTRIM", "b", "MAXLEN", "~", "60"]).int();
    assert!(removed > 0, "a trim removed nothing");
    let trimmed = rig.same_on_replica("trimmed", &["b"]).remove(0);
    assert_eq!(trimmed.len, 160 - removed);

    // A stream that nothing holds any more takes the count too.
    rig.mc.ok(&["XTRIM", "b", "MAXLEN", "0"]);
    rig.mc.ok(&["XSETID", "b", "160-0", "ENTRIESADDED", "9000"]);
    add_entries(&mut rig.mc, "b", 161..=170, "v");
    let emptied = rig
        .same_on_replica("emptied and refilled", &["b"])
        .remove(0);
    assert_eq!((emptied.keys, emptied.len), (1, 10));

    rig.replay_aof("raised, lowered, grown, emptied");
}

/// Two streams in one server and one AOF, the second written after the
/// first was moved, are each as they were after the replay.
#[test]
fn several_streams_replay_alike() {
    let mut rig = Rig::new();
    add_entries(&mut rig.mc, "one", 1..=250, "v");
    add_entries(&mut rig.mc, "two", 1..=120, "v");
    rig.mc
        .ok(&["XSETID", "one", "250-0", "ENTRIESADDED", "9999"]);
    rig.mc.ok(&["XTRIM", "two", "MAXLEN", "~", "50"]);
    add_entries(&mut rig.mc, "one", 251..=300, "v");
    rig.mc
        .ok(&["XSETID", "two", "120-0", "ENTRIESADDED", "120"]);
    add_entries(&mut rig.mc, "two", 121..=300, "v");
    rig.mc.ok(&["XTRIM", "one", "MAXLEN", "~", "120"]);
    rig.same_on_replica("written", &["one", "two"]);
    rig.replay_aof("written");
}

/// A snapshot keeps the entries; where the nodes ended is not in it, so a
/// stream read back from one may count its nodes differently.
#[test]
fn a_snapshot_keeps_the_entries_after_xsetid() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(dir.path(), &[]);
    let mut c = server.conn();
    add_entries(&mut c, "s", 1..=250, "v");
    c.ok(&["XSETID", "s", "250-0", "ENTRIESADDED", "1250"]);
    let before = seen(&mut c, "s");
    assert_eq!(before.keys, 3);
    assert_eq!(c.ok(&["XTRIM", "s", "MAXLEN", "~", "100"]), V::Int(100));
    let trimmed = seen(&mut c, "s");
    c.ok(&["SAVE"]);
    drop(c);
    server.kill();

    let server = Server::start(dir.path(), &[]);
    let mut c = server.conn();
    let loaded = seen(&mut c, "s");
    assert_eq!(
        (loaded.len, &loaded.entries),
        (trimmed.len, &trimmed.entries)
    );
    // It still answers `XINFO STREAM` and takes the commands that move nodes.
    c.ok(&["XSETID", "s", "250-0", "ENTRIESADDED", "2000"]);
    c.ok(&["XADD", "s", "251-0", "f", "v"]);
    let after = seen(&mut c, "s");
    assert_eq!(after.len, trimmed.len + 1);
    assert!(after.keys >= 1 && after.nodes >= after.keys);
}
