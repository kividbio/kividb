#![allow(clippy::disallowed_methods)]
// `XINFO STREAM` reports the nodes of a stream's tree as Redis would hold
// them (`radix-tree-keys`, `radix-tree-nodes`): streams after appends,
// `~` and exact trimming, `XDEL` and a `DUMP`/`RESTORE` round trip are
// each asked for both counts, plain and with FULL. The file has its own
// process, so its `stream-node-max-*` settings are the defaults.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

// ── Minimal RESP client ───────────────────────────────────────────────────────

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let stream = (0..20)
            .find_map(|_| {
                thread::sleep(Duration::from_millis(50));
                TcpStream::connect(("127.0.0.1", port)).ok()
            })
            .expect("could not connect to test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    fn cmd(&mut self, args: &[&[u8]]) -> RespValue {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf).unwrap();
        self.read_value()
    }

    fn cmds(&mut self, args: &[&str]) -> RespValue {
        let owned: Vec<Vec<u8>> = args.iter().map(|s| s.as_bytes().to_vec()).collect();
        let refs: Vec<&[u8]> = owned.iter().map(|v| v.as_slice()).collect();
        self.cmd(&refs)
    }

    fn read_value(&mut self) -> RespValue {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches("\r\n");
        match line.as_bytes().first() {
            Some(b'+') => RespValue::SimpleStr(line[1..].to_string()),
            Some(b'-') => RespValue::Error(line[1..].to_string()),
            Some(b':') => RespValue::Int(line[1..].parse().unwrap()),
            Some(b'$') => {
                let len: i64 = line[1..].parse().unwrap();
                if len == -1 {
                    return RespValue::Nil;
                }
                let len = len as usize;
                let mut data = vec![0u8; len + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len);
                RespValue::Bulk(data)
            }
            Some(b'*') => {
                let count: i64 = line[1..].parse().unwrap();
                if count == -1 {
                    return RespValue::Nil;
                }
                let items = (0..count).map(|_| self.read_value()).collect();
                RespValue::Array(items)
            }
            _ => panic!("unexpected RESP line: {:?}", line),
        }
    }
}

#[derive(Debug, PartialEq)]
enum RespValue {
    SimpleStr(String),
    Error(String),
    Int(i64),
    Bulk(Vec<u8>),
    Array(Vec<RespValue>),
    Nil,
}

impl RespValue {
    fn as_str(&self) -> &str {
        match self {
            RespValue::SimpleStr(s) => s,
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap(),
            _ => panic!("not a string: {:?}", self),
        }
    }
    fn as_int(&self) -> i64 {
        match self {
            RespValue::Int(n) => *n,
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap().parse().unwrap(),
            _ => panic!("not an int: {:?}", self),
        }
    }
    fn as_array(&self) -> &[RespValue] {
        match self {
            RespValue::Array(v) => v,
            _ => panic!("not an array: {:?}", self),
        }
    }
    fn is_nil(&self) -> bool {
        matches!(self, RespValue::Nil)
    }
    fn is_error(&self) -> bool {
        matches!(self, RespValue::Error(_))
    }
    fn is_ok(&self) -> bool {
        matches!(self, RespValue::SimpleStr(s) if s == "OK")
    }
}

// ── Server fixture ────────────────────────────────────────────────────────────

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

fn start_server(port: u16) {
    thread::spawn(move || {
        let config = kividb::config::Config {
            port,
            bind: "127.0.0.1".to_string(),
            threads: 2,
            aof: false,
            databases: 16,
            maxmemory: 0,
            loglevel: "error".to_string(),
            io_model: kividb::config::IoModel::Tokio,
            replicaof: None,
            replica_announced_port: 0,
            requirepass: "".to_string(),
            aclfile: "".to_string(),
            slowlog_log_slower_than: 10_000,
            slowlog_max_len: 128,
            cluster_enabled: false,
            cluster_node_timeout: 15000,
            configfile: "./kividb.conf".to_string(),
            ..Default::default()
        };
        kividb::run_for_test(config);
    });
}

// ── The streams ───────────────────────────────────────────────────────────────

fn add_ids(c: &mut Conn, key: &str, from: u64, to: u64, value: &str) {
    for i in from..=to {
        let id = format!("{i}-0");
        assert!(matches!(
            c.cmds(&["XADD", key, &id, "f", value]),
            RespValue::Bulk(_)
        ));
    }
}

fn info_map(reply: &RespValue) -> std::collections::HashMap<String, i64> {
    reply
        .as_array()
        .chunks(2)
        .filter_map(|pair| match &pair[1] {
            RespValue::Int(n) => Some((pair[0].as_str().to_string(), *n)),
            _ => None,
        })
        .collect()
}

/// `XINFO STREAM key` and `XINFO STREAM key FULL COUNT 1` both say `len`
/// entries in `keys` nodes (and one more in the tree above them, or one
/// with none).
fn check(c: &mut Conn, name: &str, key: &str, len: i64, keys: i64, nodes: i64) {
    let plain = info_map(&c.cmds(&["XINFO", "STREAM", key]));
    let full = info_map(&c.cmds(&["XINFO", "STREAM", key, "FULL", "COUNT", "1"]));
    for (form, m) in [("plain", &plain), ("full", &full)] {
        assert_eq!(m["length"], len, "{name} {form}: length");
        assert_eq!(m["radix-tree-keys"], keys, "{name} {form}: radix-tree-keys");
        assert_eq!(
            m["radix-tree-nodes"], nodes,
            "{name} {form}: radix-tree-nodes"
        );
    }
}

fn restore_of(c: &mut Conn, key: &str) -> String {
    let dumped = match c.cmds(&["DUMP", key]) {
        RespValue::Bulk(b) => b,
        other => panic!("DUMP {key}: {other:?}"),
    };
    let copy = format!("{key}_r");
    assert!(c.cmd(&[b"RESTORE", copy.as_bytes(), b"0", &dumped]).is_ok());
    copy
}

#[test]
fn xinfo_stream_counts_the_nodes_of_a_stream() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let big = "x".repeat(1000);
    let mid = "y".repeat(1500);

    // Appends only: nodes of 100 entries.
    add_ids(&mut c, "small", 1, 5, "v");
    check(&mut c, "small", "small", 5, 1, 2);
    add_ids(&mut c, "empty", 1, 1, "v");
    c.cmds(&["XTRIM", "empty", "MAXLEN", "0"]);
    check(&mut c, "empty", "empty", 0, 0, 1);
    add_ids(&mut c, "exact", 1, 100, "v");
    check(&mut c, "exact", "exact", 100, 1, 2);
    add_ids(&mut c, "over", 1, 101, "v");
    check(&mut c, "over", "over", 101, 2, 3);
    add_ids(&mut c, "multi", 1, 250, "v");
    check(&mut c, "multi", "multi", 250, 3, 4);

    // Entries large enough to end a node at `stream-node-max-bytes`.
    add_ids(&mut c, "big", 1, 400, &big);
    check(&mut c, "big", "big", 400, 100, 101);

    // `~` trimming removes whole nodes; an exact trim leaves a part of one.
    add_ids(&mut c, "trim", 1, 1000, "v");
    c.cmds(&["XTRIM", "trim", "MAXLEN", "~", "450"]);
    check(&mut c, "trim", "trim", 500, 5, 6);
    add_ids(&mut c, "trimid", 1, 1000, "v");
    c.cmds(&["XTRIM", "trimid", "MINID", "~", "555"]);
    check(&mut c, "trimid", "trimid", 500, 5, 6);
    add_ids(&mut c, "exacttrim", 1, 1000, "v");
    c.cmds(&["XTRIM", "exacttrim", "MAXLEN", "333"]);
    check(&mut c, "exacttrim", "exacttrim", 400, 4, 5);

    // Deleted entries: in the middle, and a whole node's worth from the front.
    add_ids(&mut c, "del", 1, 300, "v");
    for i in (120..180).step_by(2) {
        c.cmds(&["XDEL", "del", &format!("{i}-0")]);
    }
    check(&mut c, "del", "del", 270, 3, 4);
    add_ids(&mut c, "delall", 1, 300, "v");
    for i in 1..=100 {
        c.cmds(&["XDEL", "delall", &format!("{i}-0")]);
    }
    check(&mut c, "delall", "delall", 200, 2, 3);

    // Entries of different sizes, trimmed, and added to after.
    add_ids(&mut c, "mixed", 1, 300, "v");
    add_ids(&mut c, "mixed", 301, 500, &mid);
    add_ids(&mut c, "mixed", 501, 650, "v");
    check(&mut c, "mixed", "mixed", 650, 104, 105);
    c.cmds(&["XTRIM", "mixed", "MAXLEN", "~", "120"]);
    check(&mut c, "mixed trimmed", "mixed", 152, 2, 3);
    add_ids(&mut c, "mixed", 651, 900, &big);
    check(&mut c, "mixed added to", "mixed", 402, 64, 65);

    // A stream restored from a dump has not recorded its nodes: they are
    // taken to be 100 entries each. Entries added after record their own.
    for (key, len, keys, nodes) in [
        ("multi", 250, 3, 4),
        ("big", 400, 4, 5),
        ("trim", 500, 5, 6),
        ("del", 270, 3, 4),
        ("mixed", 402, 5, 6),
    ] {
        let copy = restore_of(&mut c, key);
        check(&mut c, &copy, &copy, len, keys, nodes);
    }
    add_ids(&mut c, "trim_r", 1001, 1130, "v");
    check(&mut c, "trim_r added to", "trim_r", 630, 7, 8);
    add_ids(&mut c, "big_r", 401, 450, &big);
    check(&mut c, "big_r added to", "big_r", 450, 17, 18);
}

#[test]
fn xsetid_entriesadded_keeps_the_node_counts_in_step() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // 1,000 entries added, 250 kept: the nodes begin at 750 or later.
    add_ids(&mut c, "s", 1, 1000, "v");
    c.cmds(&["XTRIM", "s", "MAXLEN", "250"]);
    check(&mut c, "trimmed", "s", 250, 3, 4);
    // A count set below where the newest node began, then more entries.
    assert!(c
        .cmds(&["XSETID", "s", "1000-0", "ENTRIESADDED", "300"])
        .is_ok());
    let info = info_map(&c.cmds(&["XINFO", "STREAM", "s"]));
    assert_eq!(info["entries-added"], 300);
    check(&mut c, "after XSETID", "s", 250, 3, 4);
    add_ids(&mut c, "s", 1001, 1005, "v");
    assert_eq!(c.cmds(&["XLEN", "s"]).as_int(), 255);
    let all = c.cmds(&["XRANGE", "s", "-", "+"]);
    assert_eq!(all.as_array().len(), 255);
    check(&mut c, "added to", "s", 255, 4, 5);
    // A count set higher: the recorded starts stay in order, below it.
    assert!(c
        .cmds(&["XSETID", "s", "1005-0", "ENTRIESADDED", "5000"])
        .is_ok());
    check(&mut c, "raised", "s", 255, 1, 2);
}
