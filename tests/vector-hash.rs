#![allow(clippy::disallowed_methods)]
// Integration tests for vector search and hash commands.
// Each test spins up a KiviDB server on a random port, runs commands
// via a raw TCP connection, and asserts the RESP responses.
//
// We don't use a Redis client crate to keep dependencies minimal —
// instead we have a tiny RESP writer/reader that's easy to audit.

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
        // Retry a few times — server needs a moment to bind
        let stream = (0..20)
            .find_map(|_| {
                thread::sleep(Duration::from_millis(50));
                TcpStream::connect(("127.0.0.1", port)).ok()
            })
            .expect("could not connect to test server");

        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    /// Send a RESP array command and return the raw response string.
    fn cmd(&mut self, args: &[&[u8]]) -> RespValue {
        // Encode as RESP array
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf).unwrap();
        self.read_value()
    }

    /// Convenience: send string args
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
            _ => panic!("unexpected RESP byte: {:?}", line),
        }
    }
}

// ── RESP value type ───────────────────────────────────────────────────────────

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
            _ => panic!("not an int: {:?}", self),
        }
    }

    fn as_array(&self) -> &[RespValue] {
        match self {
            RespValue::Array(v) => v,
            _ => panic!("not an array: {:?}", self),
        }
    }

    fn is_ok(&self) -> bool {
        matches!(self, RespValue::SimpleStr(s) if s == "OK")
    }

    fn is_nil(&self) -> bool {
        matches!(self, RespValue::Nil)
    }

    fn is_error(&self) -> bool {
        matches!(self, RespValue::Error(_))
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

/// Find a free port by binding to :0 and reading what the OS assigned.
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

/// Spawn a KiviDB server on `port` in a background thread.
/// Returns when the port is accepting connections.
fn start_server(port: u16) {
    thread::spawn(move || {
        // Build a Config directly rather than going through clap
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

// ── Vector helpers ────────────────────────────────────────────────────────────

/// Pack a slice of f32 into little-endian bytes — same as Python's struct.pack('Nf', ...)
fn pack_f32(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// Parse a score string like "0.020000" back to f32
fn parse_score(v: &RespValue) -> f32 {
    v.as_str().parse().unwrap()
}

// ── Hash command tests ────────────────────────────────────────────────────────

#[test]
fn test_hset_hget_hgetall() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&["HSET", "user:1", "name", "alice", "age", "30"])
            .as_int()
            == 2
    );
    assert_eq!(c.cmds(&["HGET", "user:1", "name"]).as_str(), "alice");
    assert_eq!(c.cmds(&["HGET", "user:1", "age"]).as_str(), "30");
    assert!(c.cmds(&["HGET", "user:1", "missing"]).is_nil());

    let all = c.cmds(&["HGETALL", "user:1"]);
    let pairs = all.as_array();
    // HGETALL returns field, value, field, value... in any order
    assert_eq!(pairs.len(), 4);
}

#[test]
fn test_hmset_hmget() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&["HMSET", "h", "f1", "v1", "f2", "v2", "f3", "v3"])
            .is_ok()
    );

    let got = c.cmds(&["HMGET", "h", "f1", "f3", "missing"]);
    let arr = got.as_array();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0].as_str(), "v1");
    assert_eq!(arr[1].as_str(), "v3");
    assert!(arr[2].is_nil());
}

#[test]
fn test_hdel_hexists_hlen() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "1", "b", "2", "c", "3"]);

    assert_eq!(c.cmds(&["HEXISTS", "h", "a"]).as_int(), 1);
    assert_eq!(c.cmds(&["HEXISTS", "h", "z"]).as_int(), 0);
    assert_eq!(c.cmds(&["HLEN", "h"]).as_int(), 3);

    // Delete two fields, one of which doesn't exist
    assert_eq!(c.cmds(&["HDEL", "h", "a", "z"]).as_int(), 1);
    assert_eq!(c.cmds(&["HLEN", "h"]).as_int(), 2);
    assert_eq!(c.cmds(&["HEXISTS", "h", "a"]).as_int(), 0);
}

#[test]
fn test_hkeys_hvals() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "x", "10", "y", "20"]);

    let keys = c.cmds(&["HKEYS", "h"]);
    let kv = keys.as_array();
    assert_eq!(kv.len(), 2);
    // Order not guaranteed — sort and compare
    let mut ks: Vec<&str> = kv.iter().map(|v| v.as_str()).collect();
    ks.sort();
    assert_eq!(ks, vec!["x", "y"]);

    let vals = c.cmds(&["HVALS", "h"]);
    let vv = vals.as_array();
    assert_eq!(vv.len(), 2);
    let mut vs: Vec<&str> = vv.iter().map(|v| v.as_str()).collect();
    vs.sort();
    assert_eq!(vs, vec!["10", "20"]);
}

#[test]
fn test_hincrby_hincrbyfloat() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Field doesn't exist yet — should start from 0
    assert_eq!(c.cmds(&["HINCRBY", "h", "n", "5"]).as_int(), 5);
    assert_eq!(c.cmds(&["HINCRBY", "h", "n", "3"]).as_int(), 8);
    assert_eq!(c.cmds(&["HINCRBY", "h", "n", "-2"]).as_int(), 6);

    let f: f64 = c
        .cmds(&["HINCRBYFLOAT", "h", "f", "1.5"])
        .as_str()
        .parse()
        .unwrap();
    assert!((f - 1.5).abs() < 1e-9);
    let f2: f64 = c
        .cmds(&["HINCRBYFLOAT", "h", "f", "0.5"])
        .as_str()
        .parse()
        .unwrap();
    assert!((f2 - 2.0).abs() < 1e-9);
}

#[test]
fn test_hincrby_uses_redis_integer_form() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for stored in ["01", "+1", "-0", " 1", "1 "] {
        c.cmds(&["HSET", "h", "f", stored]);
        let reply = c.cmds(&["HINCRBY", "h", "f", "1"]);
        assert!(matches!(&reply, RespValue::Error(e) if e == "ERR hash value is not an integer"));
        assert_eq!(c.cmds(&["HGET", "h", "f"]).as_str(), stored);
    }

    for delta in ["01", "+1", "-0"] {
        let reply = c.cmds(&["HINCRBY", "h", "new", delta]);
        assert!(
            matches!(&reply, RespValue::Error(e) if e == "ERR value is not an integer or out of range")
        );
        assert_eq!(c.cmds(&["HEXISTS", "h", "new"]).as_int(), 0);
    }
}

#[test]
fn test_hsetnx() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert_eq!(c.cmds(&["HSETNX", "h", "field", "original"]).as_int(), 1);
    assert_eq!(c.cmds(&["HSETNX", "h", "field", "overwrite"]).as_int(), 0);
    assert_eq!(c.cmds(&["HGET", "h", "field"]).as_str(), "original");
}

#[test]
fn test_hscan() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "apple", "1", "apricot", "2", "banana", "3"]);

    // Full scan from cursor 0 should return cursor=0 (done) and all fields
    let result = c.cmds(&["HSCAN", "h", "0"]);
    let parts = result.as_array();
    assert_eq!(parts[0].as_str(), "0"); // cursor wrapped back to 0 = complete
    let items = parts[1].as_array();
    assert_eq!(items.len(), 6); // 3 field-value pairs

    // MATCH filter
    let result2 = c.cmds(&["HSCAN", "h", "0", "MATCH", "ap*"]);
    let parts2 = result2.as_array();
    let items2 = parts2[1].as_array();
    // apple and apricot match, banana doesn't
    assert_eq!(items2.len(), 4);
}

#[test]
fn test_wrongtype_hash() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "strkey", "value"]);
    assert!(c.cmds(&["HSET", "strkey", "f", "v"]).is_error());
    assert!(c.cmds(&["HGET", "strkey", "f"]).is_error());
    assert!(c.cmds(&["HLEN", "strkey"]).is_error());
}

// ── Vector search tests ───────────────────────────────────────────────────────

#[test]
fn test_ft_create_list_info_drop() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Create
    assert!(
        c.cmds(&[
            "FT.CREATE",
            "idx:test",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "item:",
            "SCHEMA",
            "label",
            "TEXT",
            "vec",
            "VECTOR",
            "FLAT",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "4",
            "DISTANCE_METRIC",
            "L2",
        ])
        .is_ok()
    );

    // _LIST
    let list = c.cmds(&["FT._LIST"]);
    let names: Vec<&str> = list.as_array().iter().map(|v| v.as_str()).collect();
    assert!(names.contains(&"idx:test"));

    // INFO
    let info = c.cmds(&["FT.INFO", "idx:test"]);
    let arr = info.as_array();
    // Find index_name key and check value
    let pos = arr.iter().position(|v| v.as_str() == "index_name").unwrap();
    assert_eq!(arr[pos + 1].as_str(), "idx:test");

    // DROPINDEX
    assert!(c.cmds(&["FT.DROPINDEX", "idx:test"]).is_ok());
    let list2 = c.cmds(&["FT._LIST"]);
    assert!(list2.as_array().is_empty());
}

/// FLUSHALL must drop FT indexes, not just the hash keys. Vector graphs live
/// in `index_store` and were previously left resident after a vector benchmark.
#[test]
fn test_flushall_drops_hnsw_index() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&[
            "FT.CREATE",
            "idx:hnsw",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "v:",
            "SCHEMA",
            "vec",
            "VECTOR",
            "HNSW",
            "12",
            "TYPE",
            "FLOAT32",
            "DIM",
            "4",
            "DISTANCE_METRIC",
            "L2",
            "M",
            "16",
            "EF_CONSTRUCTION",
            "64",
        ])
        .is_ok()
    );

    for i in 0..32 {
        let key = format!("v:{i}");
        let v = [i as f32, 0.0, 0.0, 0.0];
        c.cmd(&[b"HSET", key.as_bytes(), b"vec", &pack_f32(&v)]);
    }

    let info = c.cmds(&["FT.INFO", "idx:hnsw"]);
    let arr = info.as_array();
    let pos = arr.iter().position(|v| v.as_str() == "index_name").unwrap();
    assert_eq!(arr[pos + 1].as_str(), "idx:hnsw");

    assert_eq!(c.cmds(&["DBSIZE"]).as_int(), 32);
    assert!(c.cmds(&["FLUSHALL"]).is_ok());
    assert_eq!(c.cmds(&["DBSIZE"]).as_int(), 0);

    let list = c.cmds(&["FT._LIST"]);
    assert!(
        list.as_array().is_empty(),
        "FLUSHALL must drop FT indexes, got {list:?}"
    );
    let missing = c.cmds(&["FT.INFO", "idx:hnsw"]);
    assert!(
        missing.is_error(),
        "index schema must not survive FLUSHALL: {missing:?}"
    );
}

/// FLUSHDB only drops indexes created in that database.
#[test]
fn test_flushdb_drops_indexes_for_selected_db_only() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx:db0",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "a:",
        "SCHEMA",
        "t",
        "TEXT",
    ]);
    c.cmds(&["SELECT", "1"]);
    c.cmds(&[
        "FT.CREATE",
        "idx:db1",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "b:",
        "SCHEMA",
        "t",
        "TEXT",
    ]);
    c.cmds(&["SET", "b:k", "1"]);

    assert!(c.cmds(&["FLUSHDB"]).is_ok());
    let list = c.cmds(&["FT._LIST"]);
    let names: Vec<&str> = list.as_array().iter().map(|v| v.as_str()).collect();
    assert!(
        !names.contains(&"idx:db1"),
        "FLUSHDB on db 1 must drop idx:db1, got {names:?}"
    );
    // `FT._LIST` lists the selected database's indexes.
    c.cmds(&["SELECT", "0"]);
    let list = c.cmds(&["FT._LIST"]);
    let names: Vec<&str> = list.as_array().iter().map(|v| v.as_str()).collect();
    assert!(
        names.contains(&"idx:db0"),
        "FLUSHDB on db 1 must keep idx:db0, got {names:?}"
    );
}

/// An index is its database's (#447). `FT._LIST` lists the selected
/// database's indexes only: it used to list those of every database. From
/// another database, an index, or an alias of one, is not there: every
/// command that names one replies as for an index that does not exist, and
/// none of them reads, changes or drops it.
#[test]
fn an_index_is_seen_only_from_its_own_database() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let names = |c: &mut Conn| -> Vec<String> {
        let mut names: Vec<String> = c
            .cmds(&["FT._LIST"])
            .as_array()
            .iter()
            .map(|v| v.as_str().to_string())
            .collect();
        names.sort();
        names
    };

    let create = |c: &mut Conn, name: &str, prefix: &str| {
        let reply = c.cmds(&[
            "FT.CREATE",
            name,
            "ON",
            "HASH",
            "PREFIX",
            "1",
            prefix,
            "SCHEMA",
            "t",
            "TEXT",
            "tag",
            "TAG",
        ]);
        assert!(reply.is_ok(), "{reply:?}");
    };
    create(&mut c, "idx:zero", "z:");
    c.cmds(&["HSET", "z:1", "t", "hello", "tag", "a"]);
    assert!(c.cmds(&["FT.ALIASADD", "al:zero", "idx:zero"]).is_ok());

    assert!(c.cmds(&["SELECT", "1"]).is_ok());
    assert!(names(&mut c).is_empty());
    let missing = |name: &str| format!("SEARCH_INDEX_NOT_FOUND Index not found: {name}");
    for (args, name) in [
        (vec!["FT.INFO", "idx:zero"], "idx:zero"),
        (vec!["FT.SEARCH", "idx:zero", "hello"], "idx:zero"),
        (vec!["FT.SEARCH", "al:zero", "hello"], "al:zero"),
        (vec!["FT.AGGREGATE", "idx:zero", "*"], "idx:zero"),
        (vec!["FT.EXPLAIN", "idx:zero", "hello"], "idx:zero"),
        (vec!["FT.TAGVALS", "idx:zero", "tag"], "idx:zero"),
        (vec!["FT.ALIASLIST", "idx:zero"], "idx:zero"),
        (
            vec!["FT.ALTER", "idx:zero", "SCHEMA", "ADD", "u", "TEXT"],
            "idx:zero",
        ),
        (vec!["FT.ALIASADD", "al:one", "idx:zero"], "idx:zero"),
        (vec!["FT.ALIASUPDATE", "al:one", "al:zero"], "al:zero"),
        (vec!["FT.CURSOR", "READ", "idx:zero", "1"], "idx:zero"),
        (vec!["FT.DEBUG", "POSTINGS", "idx:zero", "OFF"], "idx:zero"),
        (vec!["FT.DEBUG", "PAGE", "idx:zero", "OFF"], "idx:zero"),
        (vec!["FT.DEBUG", "COMPACT", "idx:zero", "t"], "idx:zero"),
        (vec!["FT.DROPINDEX", "idx:zero"], "idx:zero"),
        (vec!["FT.DROPINDEX", "idx:zero", "DD"], "idx:zero"),
    ] {
        let reply = c.cmds(&args);
        assert!(
            matches!(&reply, RespValue::Error(e) if *e == missing(name)),
            "{args:?}: {reply:?}"
        );
    }
    let reply = c.cmds(&["FT.ALIASDEL", "al:zero"]);
    assert!(
        matches!(&reply, RespValue::Error(e) if e == "ERR Alias does not exist"),
        "{reply:?}"
    );

    create(&mut c, "idx:one", "o:");
    c.cmds(&["HSET", "o:1", "t", "hello"]);
    assert_eq!(names(&mut c), ["idx:one"]);
    assert_eq!(
        c.cmds(&["FT.SEARCH", "idx:one", "hello", "NOCONTENT"])
            .as_array()[0]
            .as_int(),
        1
    );
    // Database 0's alias is not moved to this database's index: it used to
    // be, and was then gone from database 0.
    let reply = c.cmds(&["FT.ALIASUPDATE", "al:zero", "idx:one"]);
    assert!(
        matches!(&reply, RespValue::Error(e) if e == "ERR Alias already exists"),
        "{reply:?}"
    );

    // Nothing above reached database 0's index, nor its alias.
    assert!(c.cmds(&["SELECT", "0"]).is_ok());
    assert_eq!(names(&mut c), ["idx:zero"]);
    for index in ["idx:zero", "al:zero"] {
        let found = c.cmds(&["FT.SEARCH", index, "hello", "NOCONTENT"]);
        assert_eq!(found.as_array()[0].as_int(), 1, "{index}: {found:?}");
    }
    assert_eq!(c.cmds(&["EXISTS", "z:1"]).as_int(), 1);
    let reply = c.cmds(&["FT.INFO", "idx:one"]);
    assert!(
        matches!(&reply, RespValue::Error(e) if *e == missing("idx:one")),
        "{reply:?}"
    );
    assert!(c.cmds(&["FT.DROPINDEX", "idx:zero"]).is_ok());
    assert!(names(&mut c).is_empty());
    assert!(c.cmds(&["SELECT", "1"]).is_ok());
    assert_eq!(names(&mut c), ["idx:one"]);
}

#[test]
fn test_flat_knn_l2() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    // Insert 4 orthogonal unit vectors
    let vecs: &[(&str, &[f32])] = &[
        ("v:1", &[1.0, 0.0, 0.0, 0.0]),
        ("v:2", &[0.0, 1.0, 0.0, 0.0]),
        ("v:3", &[0.0, 0.0, 1.0, 0.0]),
        ("v:4", &[0.9, 0.1, 0.0, 0.0]),
    ];
    for (key, vec) in vecs {
        c.cmd(&[b"HSET", key.as_bytes(), b"vec", &pack_f32(vec)]);
    }

    // Query: [1, 0, 0, 0] — should return v:1 (dist=0) and v:4 (dist≈0.02)
    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 2 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    // arr[0] = count, arr[1] = key, arr[2] = fields, arr[3] = key, arr[4] = fields
    assert_eq!(arr[0].as_int(), 2);
    assert_eq!(arr[1].as_str(), "v:1");

    // Extract score from fields array: [b"score", b"0.000000"]
    let fields1 = arr[2].as_array();
    let score1 = parse_score(&fields1[1]);
    assert!(score1 < 1e-5, "v:1 score should be ~0, got {}", score1);

    assert_eq!(arr[3].as_str(), "v:4");
    let fields4 = arr[4].as_array();
    let score4 = parse_score(&fields4[1]);
    assert!(score4 < 0.05, "v:4 score should be ~0.02, got {}", score4);
}

#[test]
fn test_flat_knn_cosine() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "COSINE",
    ]);

    c.cmd(&[b"HSET", b"v:1", b"vec", &pack_f32(&[1.0, 0.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:2", b"vec", &pack_f32(&[0.0, 1.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:3", b"vec", &pack_f32(&[0.9, 0.1, 0.0, 0.0])]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 2 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    assert_eq!(arr[0].as_int(), 2);
    assert_eq!(arr[1].as_str(), "v:1");
    assert_eq!(arr[3].as_str(), "v:3");
}

#[test]
fn test_hnsw_knn() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "HNSW",
        "10",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
        "M",
        "16",
        "EF_CONSTRUCTION",
        "200",
    ]);

    let vecs: &[(&str, &[f32])] = &[
        ("v:1", &[1.0, 0.0, 0.0, 0.0]),
        ("v:2", &[0.0, 1.0, 0.0, 0.0]),
        ("v:3", &[0.0, 0.0, 1.0, 0.0]),
        ("v:4", &[0.9, 0.1, 0.0, 0.0]),
    ];
    for (key, vec) in vecs {
        c.cmd(&[b"HSET", key.as_bytes(), b"vec", &pack_f32(vec)]);
    }

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 2 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    assert_eq!(arr[0].as_int(), 2);
    assert_eq!(arr[1].as_str(), "v:1");

    let score1 = parse_score(&arr[2].as_array()[1]);
    assert!(score1 < 1e-5);
}

#[test]
fn test_tombstone_counts_track_correctly() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "HNSW",
        "10",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
        "M",
        "16",
        "EF_CONSTRUCTION",
        "200",
    ]);
    c.cmd(&[b"HSET", b"v:1", b"vec", &pack_f32(&[1.0, 0.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:2", b"vec", &pack_f32(&[0.0, 1.0, 0.0, 0.0])]);
    c.cmds(&["DEL", "v:1"]);
    // A KNN should still find v:2 even though entry point may be tombstoned.
    let q = pack_f32(&[0.0, 1.0, 0.0, 0.0]);
    let r = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 1 @vec $q AS s]",
        b"PARAMS",
        b"2",
        b"q",
        &q,
        b"DIALECT",
        b"2",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 1);
    assert_eq!(arr[1].as_str(), "v:2");
}

#[test]
fn test_ft_info_hnsw_stats_and_debug_compact() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "HNSW",
        "10",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
        "M",
        "16",
        "EF_CONSTRUCTION",
        "200",
    ]);

    c.cmd(&[b"HSET", b"v:1", b"vec", &pack_f32(&[1.0, 0.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:2", b"vec", &pack_f32(&[0.0, 1.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:3", b"vec", &pack_f32(&[0.0, 0.0, 1.0, 0.0])]);

    fn find<'a>(arr: &'a [RespValue], key: &str) -> Option<&'a RespValue> {
        let mut i = 0;
        while i + 1 < arr.len() {
            let matches = match &arr[i] {
                RespValue::Bulk(b) => b.as_slice() == key.as_bytes(),
                RespValue::SimpleStr(s) => s == key,
                _ => false,
            };
            if matches {
                return Some(&arr[i + 1]);
            }
            i += 2;
        }
        None
    }

    let info = c.cmds(&["FT.INFO", "idx"]);
    let arr = info.as_array();

    // Flat back-compat keys — these mirror the FIRST hnsw field
    assert_eq!(find(arr, "hnsw_live_count").unwrap().as_str(), "3");
    assert_eq!(find(arr, "hnsw_tombstone_count").unwrap().as_str(), "0");

    // Canonical nested array — one entry per hnsw field
    let nested = find(arr, "hnsw_indexes").expect("hnsw_indexes missing");
    let entries = nested.as_array();
    assert_eq!(entries.len(), 1, "one hnsw field declared");
    let entry = entries[0].as_array();
    assert_eq!(find(entry, "field").unwrap().as_str(), "vec");
    assert_eq!(find(entry, "live_count").unwrap().as_str(), "3");
    assert_eq!(find(entry, "tombstone_count").unwrap().as_str(), "0");

    // The helper-thread fields come after `hnsw_indexes`: the fields that
    // were there before them keep their places.
    let names: Vec<String> = arr
        .iter()
        .step_by(2)
        .map(|v| match v {
            RespValue::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
            RespValue::SimpleStr(s) => s.clone(),
            _ => String::new(),
        })
        .filter(|n| n.starts_with("hnsw_"))
        .collect();
    assert_eq!(
        names,
        [
            "hnsw_live_count",
            "hnsw_tombstone_count",
            "hnsw_tombstone_ratio",
            "hnsw_compaction_in_progress",
            "hnsw_backlog",
            "hnsw_backlog_bytes",
            "hnsw_indexes",
            "hnsw_index_threads",
            "hnsw_index_threads_active",
        ],
        "FT.INFO's hnsw fields, in order"
    );

    // Delete bumps tombstone count
    c.cmds(&["DEL", "v:2"]);
    let info2 = c.cmds(&["FT.INFO", "idx"]);
    let arr2 = info2.as_array();
    assert_eq!(find(arr2, "hnsw_live_count").unwrap().as_str(), "2");
    assert_eq!(find(arr2, "hnsw_tombstone_count").unwrap().as_str(), "1");

    // Force compaction with the now-required field argument
    assert!(c.cmds(&["FT.DEBUG", "COMPACT", "idx", "vec"]).is_ok());
    std::thread::sleep(std::time::Duration::from_millis(100));

    let info3 = c.cmds(&["FT.INFO", "idx"]);
    let arr3 = info3.as_array();
    assert_eq!(
        find(arr3, "hnsw_tombstone_count").unwrap().as_str(),
        "0",
        "compaction should have cleared tombstones"
    );

    // Error paths
    assert!(c.cmds(&["FT.DEBUG", "COMPACT", "nosuch", "vec"]).is_error());
    assert!(c.cmds(&["FT.DEBUG", "COMPACT", "idx", "nosuch"]).is_error());
    assert!(c.cmds(&["FT.DEBUG", "COMPACT", "idx"]).is_error()); // missing field
    assert!(c.cmds(&["FT.DEBUG", "BOGUS", "idx", "vec"]).is_error());
    assert!(c.cmds(&["FT.DEBUG"]).is_error());
}

#[test]
fn test_ft_alter_adds_second_vector_field() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "d:",
        "SCHEMA",
        "v1",
        "VECTOR",
        "HNSW",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    // Populate some docs with both fields, even though v2 isn't indexed yet.
    c.cmd(&[
        b"HSET",
        b"d:1",
        b"v1",
        &pack_f32(&[1.0, 0.0, 0.0, 0.0]),
        b"v2",
        &pack_f32(&[0.0, 1.0, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"d:2",
        b"v1",
        &pack_f32(&[0.0, 1.0, 0.0, 0.0]),
        b"v2",
        &pack_f32(&[1.0, 0.0, 0.0, 0.0]),
    ]);

    // Add v2 to the schema. Backfill should pick up the existing values.
    c.cmds(&[
        "FT.ALTER",
        "idx",
        "SCHEMA",
        "ADD",
        "v2",
        "VECTOR",
        "HNSW",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    // KNN on v1: closest to [1,0,0,0] should be d:1.
    let q1 = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let r1 = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 1 @v1 $q]",
        b"PARAMS",
        b"2",
        b"q",
        &q1,
        b"DIALECT",
        b"2",
    ]);
    let arr1 = r1.as_array();
    assert_eq!(arr1[0].as_int(), 1);
    assert_eq!(arr1[1].as_str(), "d:1");

    // KNN on v2: closest to [1,0,0,0] should be d:2 (because d:2's v2 = [1,0,0,0]).
    let r2 = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 1 @v2 $q]",
        b"PARAMS",
        b"2",
        b"q",
        &q1,
        b"DIALECT",
        b"2",
    ]);
    let arr2 = r2.as_array();
    assert_eq!(arr2[0].as_int(), 1);
    assert_eq!(
        arr2[1].as_str(),
        "d:2",
        "v2's KNN should resolve to d:2, not d:1 — proves the right field's index is queried"
    );

    // Adding a *third* vector field should also work.
    c.cmds(&[
        "FT.ALTER",
        "idx",
        "SCHEMA",
        "ADD",
        "v3",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);
    // No data for v3 yet — search should return zero results, not error.
    let r3 = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 1 @v3 $q]",
        b"PARAMS",
        b"2",
        b"q",
        &q1,
        b"DIALECT",
        b"2",
    ]);
    let arr3 = r3.as_array();
    assert_eq!(arr3[0].as_int(), 0);
}

#[test]
fn test_ft_spellcheck_uses_incremental_vocab() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "body",
        "TEXT",
    ]);

    // Seed some docs at index creation time, then add more dynamically.
    c.cmds(&["HSET", "doc:1", "body", "hello world programming"]);
    c.cmds(&["HSET", "doc:2", "body", "rust is great"]);

    // First spell-check — should find suggestions from the seeded docs
    let r1 = c.cmds(&["FT.SPELLCHECK", "idx", "helo", "DISTANCE", "1"]);
    let arr1 = r1.as_array();
    assert!(!arr1.is_empty());
    let suggestions1 = arr1[0].as_array()[2].as_array();
    assert!(
        suggestions1
            .iter()
            .any(|s| s.as_array()[1].as_str() == "hello")
    );

    // Add a new doc with new vocabulary
    c.cmds(&["HSET", "doc:3", "body", "fantastic"]);

    // The new word should now appear in spell-check candidates
    let r2 = c.cmds(&["FT.SPELLCHECK", "idx", "fantasic", "DISTANCE", "2"]);
    let arr2 = r2.as_array();
    assert!(!arr2.is_empty());
    let suggestions2 = arr2[0].as_array()[2].as_array();
    assert!(
        suggestions2
            .iter()
            .any(|s| s.as_array()[1].as_str() == "fantastic"),
        "newly added word should be found in vocabulary"
    );

    // A word no document holds any more is not offered, as in RediSearch
    // once its GC has run (#583).
    c.cmds(&["DEL", "doc:1"]);
    let r3 = c.cmds(&["FT.SPELLCHECK", "idx", "helo", "DISTANCE", "1"]);
    let arr3 = r3.as_array();
    assert!(!arr3.is_empty(), "helo is still misspelled");
    let suggestions3 = arr3[0].as_array()[2].as_array();
    assert!(
        !suggestions3
            .iter()
            .any(|s| s.as_array()[1].as_str() == "hello"),
        "hello is in no document after doc:1 is deleted: {r3:?}"
    );
}

#[test]
fn test_backfill_on_ft_create() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Write hashes BEFORE creating the index
    c.cmd(&[b"HSET", b"item:1", b"vec", &pack_f32(&[1.0, 0.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"item:2", b"vec", &pack_f32(&[0.0, 1.0, 0.0, 0.0])]);

    // Create index AFTER — backfill should pick up existing keys
    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "item:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 1 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    assert_eq!(arr[0].as_int(), 1);
    assert_eq!(arr[1].as_str(), "item:1");
}

#[test]
fn test_delete_removes_from_index() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    c.cmd(&[b"HSET", b"v:1", b"vec", &pack_f32(&[1.0, 0.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:2", b"vec", &pack_f32(&[0.0, 1.0, 0.0, 0.0])]);
    c.cmd(&[b"HSET", b"v:3", b"vec", &pack_f32(&[0.0, 0.0, 1.0, 0.0])]);

    // Delete the exact match
    c.cmds(&["DEL", "v:1"]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"*=>[KNN 1 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    assert_eq!(arr[0].as_int(), 1);
    // v:1 is gone — next closest should be returned, not v:1
    assert_ne!(arr[1].as_str(), "v:1");
}

#[test]
fn test_hybrid_tag_filter() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "category",
        "TAG",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    // Two electronics, one furniture — all close to query vector
    c.cmd(&[
        b"HSET",
        b"p:1",
        b"category",
        b"electronics",
        b"vec",
        &pack_f32(&[1.0, 0.0, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:2",
        b"category",
        b"furniture",
        b"vec",
        &pack_f32(&[0.95, 0.05, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:3",
        b"category",
        b"electronics",
        b"vec",
        &pack_f32(&[0.9, 0.1, 0.0, 0.0]),
    ]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"(@category:{electronics})=>[KNN 3 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    // Only 2 electronics, even though we asked for 3
    assert_eq!(arr[0].as_int(), 2);

    // furniture (p:2) must not appear
    let keys: Vec<&str> = arr[1..].chunks(2).map(|chunk| chunk[0].as_str()).collect();
    assert!(!keys.contains(&"p:2"), "furniture should be filtered out");
    assert!(keys.contains(&"p:1"));
    assert!(keys.contains(&"p:3"));
}

#[test]
fn test_hybrid_numeric_filter() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "price",
        "NUMERIC",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    c.cmd(&[
        b"HSET",
        b"p:1",
        b"price",
        b"99",
        b"vec",
        &pack_f32(&[1.0, 0.0, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:2",
        b"price",
        b"199",
        b"vec",
        &pack_f32(&[0.99, 0.01, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:3",
        b"price",
        b"49",
        b"vec",
        &pack_f32(&[0.95, 0.05, 0.0, 0.0]),
    ]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"(@price:[0 100])=>[KNN 3 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    // p:1 ($99) and p:3 ($49) pass — p:2 ($199) does not
    assert_eq!(arr[0].as_int(), 2);
    let keys: Vec<&str> = arr[1..].chunks(2).map(|chunk| chunk[0].as_str()).collect();
    assert!(!keys.contains(&"p:2"));
    assert!(keys.contains(&"p:1"));
    assert!(keys.contains(&"p:3"));
}

#[test]
fn test_hybrid_text_filter() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    c.cmd(&[
        b"HSET",
        b"p:1",
        b"name",
        b"hdmi cable",
        b"vec",
        &pack_f32(&[1.0, 0.0, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:2",
        b"name",
        b"usb cable",
        b"vec",
        &pack_f32(&[0.9, 0.1, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:3",
        b"name",
        b"keyboard",
        b"vec",
        &pack_f32(&[0.8, 0.2, 0.0, 0.0]),
    ]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"(@name:cable)=>[KNN 3 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    assert_eq!(arr[0].as_int(), 2); // only cable products
    let keys: Vec<&str> = arr[1..].chunks(2).map(|chunk| chunk[0].as_str()).collect();
    assert!(!keys.contains(&"p:3")); // keyboard filtered out
}

#[test]
fn test_hybrid_combined_filter() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "category",
        "TAG",
        "price",
        "NUMERIC",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    c.cmd(&[
        b"HSET",
        b"p:1",
        b"category",
        b"electronics",
        b"price",
        b"99",
        b"vec",
        &pack_f32(&[1.0, 0.0, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:2",
        b"category",
        b"electronics",
        b"price",
        b"299",
        b"vec",
        &pack_f32(&[0.95, 0.05, 0.0, 0.0]),
    ]);
    c.cmd(&[
        b"HSET",
        b"p:3",
        b"category",
        b"furniture",
        b"price",
        b"49",
        b"vec",
        &pack_f32(&[0.9, 0.1, 0.0, 0.0]),
    ]);

    let query = pack_f32(&[1.0, 0.0, 0.0, 0.0]);

    // Electronics AND price <= 100 → only p:1 qualifies
    let result = c.cmd(&[
        b"FT.SEARCH",
        b"idx",
        b"(@category:{electronics} @price:[0 100])=>[KNN 3 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"RETURN",
        b"1",
        b"score",
        b"DIALECT",
        b"2",
    ]);

    let arr = result.as_array();
    assert_eq!(arr[0].as_int(), 1);
    assert_eq!(arr[1].as_str(), "p:1");
}

// ── NEW TESTS: paste these at the bottom of tests/vector-hash.rs ─────────────
//
// Covers commands added since the original file:
//   FT.ALTER, FT.AGGREGATE, FT.TAGVALS,
//   FT.SYNUPDATE, FT.SYNDUMP, FT.SPELLCHECK,
//   FT.ALIASADD, FT.ALIASDEL, FT.ALIASUPDATE,
//   FT.DICTADD, FT.DICTDEL, FT.DICTDUMP

// ── FT.ALTER ─────────────────────────────────────────────────────────────────

#[test]
fn test_ft_alter_adds_fields() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    // Helper: safely find a string key in a flat key-value INFO array,
    // skipping over nested array values without panicking.
    fn find_info_value<'a>(arr: &'a [RespValue], key: &str) -> Option<&'a RespValue> {
        let mut i = 0;
        while i + 1 < arr.len() {
            let is_match = match &arr[i] {
                RespValue::Bulk(b) => b.as_slice() == key.as_bytes(),
                RespValue::SimpleStr(s) => s == key,
                _ => false,
            };
            if is_match {
                return Some(&arr[i + 1]);
            }
            // Skip by 2 — but the value at i+1 might itself be an array,
            // which is fine since we're just advancing the cursor.
            i += 2;
        }
        None
    }

    let info = c.cmds(&["FT.INFO", "idx"]);
    let arr = info.as_array();
    let nf = find_info_value(arr, "num_fields").expect("num_fields missing");
    assert_eq!(nf.as_str(), "1");

    assert!(
        c.cmds(&[
            "FT.ALTER", "idx", "SCHEMA", "ADD", "category", "TAG", "price", "NUMERIC",
        ])
        .is_ok()
    );

    let info2 = c.cmds(&["FT.INFO", "idx"]);
    let arr2 = info2.as_array();
    let nf2 = find_info_value(arr2, "num_fields").expect("num_fields missing after ALTER");
    assert_eq!(nf2.as_str(), "3");
}

#[test]
fn test_ft_alter_duplicate_field_errors() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    // Trying to add a field that already exists should error
    let r = c.cmds(&["FT.ALTER", "idx", "SCHEMA", "ADD", "name", "TAG"]);
    assert!(r.is_error(), "duplicate field name should return error");
}

#[test]
fn test_ft_alter_missing_index_errors() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let r = c.cmds(&["FT.ALTER", "nosuch", "SCHEMA", "ADD", "field", "TEXT"]);
    assert!(r.is_error());
}

#[test]
fn test_ft_alter_skipinitialscan() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    // SKIPINITIALSCAN should be accepted without error
    assert!(
        c.cmds(&[
            "FT.ALTER",
            "idx",
            "SKIPINITIALSCAN",
            "SCHEMA",
            "ADD",
            "score",
            "NUMERIC",
        ])
        .is_ok()
    );
}

// ── FT.AGGREGATE ─────────────────────────────────────────────────────────────

#[test]
fn test_ft_aggregate_count_all() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "item:",
        "SCHEMA",
        "category",
        "TAG",
        "price",
        "NUMERIC",
    ]);

    for (key, cat, price) in &[
        ("item:1", "electronics", "99"),
        ("item:2", "electronics", "199"),
        ("item:3", "furniture", "49"),
        ("item:4", "furniture", "299"),
        ("item:5", "electronics", "149"),
    ] {
        c.cmds(&["HSET", key, "category", cat, "price", price]);
    }

    // GROUP BY category, REDUCE COUNT → 2 groups
    let r = c.cmds(&[
        "FT.AGGREGATE",
        "idx",
        "*",
        "GROUPBY",
        "1",
        "@category",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "cnt",
    ]);
    let arr = r.as_array();

    // First element is the count of result rows
    assert_eq!(arr[0].as_int(), 2, "should have 2 category groups");

    // Each row is a flat key-value array; find the electronics row
    let rows: Vec<&[RespValue]> = arr[1..].iter().map(|v| v.as_array()).collect();
    let mut electronics_count = None;
    let mut furniture_count = None;
    for row in rows {
        // row is [field, value, field, value, ...]
        let cat_pos = row.iter().position(|v| v.as_str() == "category");
        let cnt_pos = row.iter().position(|v| v.as_str() == "cnt");
        if let (Some(cp), Some(np)) = (cat_pos, cnt_pos) {
            let cat = row[cp + 1].as_str();
            let cnt: i64 = row[np + 1].as_str().parse().unwrap();
            match cat {
                "electronics" => electronics_count = Some(cnt),
                "furniture" => furniture_count = Some(cnt),
                _ => {}
            }
        }
    }
    assert_eq!(electronics_count, Some(3), "3 electronics items");
    assert_eq!(furniture_count, Some(2), "2 furniture items");
}

#[test]
fn test_ft_aggregate_sum_avg() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "dept",
        "TAG",
        "salary",
        "NUMERIC",
    ]);

    c.cmds(&["HSET", "p:1", "dept", "eng", "salary", "100000"]);
    c.cmds(&["HSET", "p:2", "dept", "eng", "salary", "120000"]);
    c.cmds(&["HSET", "p:3", "dept", "hr", "salary", "80000"]);

    let r = c.cmds(&[
        "FT.AGGREGATE",
        "idx",
        "*",
        "GROUPBY",
        "1",
        "@dept",
        "REDUCE",
        "SUM",
        "1",
        "@salary",
        "AS",
        "total",
        "REDUCE",
        "AVG",
        "1",
        "@salary",
        "AS",
        "avg_salary",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 2);

    let rows: Vec<&[RespValue]> = arr[1..].iter().map(|v| v.as_array()).collect();
    for row in rows {
        let dept_pos = row.iter().position(|v| v.as_str() == "dept").unwrap();
        let dept = row[dept_pos + 1].as_str();
        let total_pos = row.iter().position(|v| v.as_str() == "total").unwrap();
        let total: f64 = row[total_pos + 1].as_str().parse().unwrap();
        let avg_pos = row.iter().position(|v| v.as_str() == "avg_salary").unwrap();
        let avg: f64 = row[avg_pos + 1].as_str().parse().unwrap();

        match dept {
            "eng" => {
                assert!((total - 220000.0).abs() < 1.0, "eng total {total}");
                assert!((avg - 110000.0).abs() < 1.0, "eng avg {avg}");
            }
            "hr" => {
                assert!((total - 80000.0).abs() < 1.0, "hr total {total}");
                assert!((avg - 80000.0).abs() < 1.0, "hr avg {avg}");
            }
            _ => panic!("unexpected dept {dept}"),
        }
    }
}

#[test]
fn test_ft_aggregate_min_max() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "score",
        "NUMERIC",
    ]);

    c.cmds(&["HSET", "p:1", "score", "10"]);
    c.cmds(&["HSET", "p:2", "score", "50"]);
    c.cmds(&["HSET", "p:3", "score", "30"]);

    // No GROUPBY — aggregate everything into one group
    let r = c.cmds(&[
        "FT.AGGREGATE",
        "idx",
        "*",
        "GROUPBY",
        "0",
        "REDUCE",
        "MIN",
        "1",
        "@score",
        "AS",
        "lo",
        "REDUCE",
        "MAX",
        "1",
        "@score",
        "AS",
        "hi",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 1, "one group when GROUPBY 0");

    let row = arr[1].as_array();
    let lo_pos = row.iter().position(|v| v.as_str() == "lo").unwrap();
    let hi_pos = row.iter().position(|v| v.as_str() == "hi").unwrap();
    let lo: f64 = row[lo_pos + 1].as_str().parse().unwrap();
    let hi: f64 = row[hi_pos + 1].as_str().parse().unwrap();
    assert!((lo - 10.0).abs() < 1.0, "min should be 10, got {lo}");
    assert!((hi - 50.0).abs() < 1.0, "max should be 50, got {hi}");
}

#[test]
fn test_ft_aggregate_sortby_limit() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "category",
        "TAG",
        "price",
        "NUMERIC",
    ]);

    for (key, cat, price) in &[
        ("p:1", "a", "30"),
        ("p:2", "b", "10"),
        ("p:3", "c", "20"),
        ("p:4", "d", "40"),
        ("p:5", "e", "50"),
    ] {
        c.cmds(&["HSET", key, "category", cat, "price", price]);
    }

    // GROUPBY category, COUNT, then SORTBY count ASC, LIMIT 0 3
    let r = c.cmds(&[
        "FT.AGGREGATE",
        "idx",
        "*",
        "GROUPBY",
        "1",
        "@category",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "cnt",
        "SORTBY",
        "2",
        "@category",
        "ASC",
        "LIMIT",
        "0",
        "3",
    ]);
    let arr = r.as_array();
    // The total is the number of groups (5), as Redis 8.10 reports it, not
    // the page; the page is the 3 rows after it.
    assert_eq!(arr[0].as_int(), 5, "the total is the number of groups");
    assert_eq!(arr.len() - 1, 3, "LIMIT 3 should return 3 rows");

    // Rows should be sorted by category ASC: a, b, c
    let rows: Vec<&[RespValue]> = arr[1..].iter().map(|v| v.as_array()).collect();
    let cats: Vec<&str> = rows
        .iter()
        .map(|row| {
            let pos = row.iter().position(|v| v.as_str() == "category").unwrap();
            row[pos + 1].as_str()
        })
        .collect();
    assert_eq!(
        cats,
        vec!["a", "b", "c"],
        "should be sorted ascending by category"
    );
}

#[test]
fn test_ft_aggregate_with_filter_query() {
    // Aggregate with a pre-filter query (not just *)
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "active",
        "TAG",
        "region",
        "TAG",
        "revenue",
        "NUMERIC",
    ]);

    c.cmds(&[
        "HSET", "p:1", "active", "yes", "region", "us", "revenue", "1000",
    ]);
    c.cmds(&[
        "HSET", "p:2", "active", "yes", "region", "eu", "revenue", "2000",
    ]);
    c.cmds(&[
        "HSET", "p:3", "active", "no", "region", "us", "revenue", "500",
    ]);
    c.cmds(&[
        "HSET", "p:4", "active", "yes", "region", "us", "revenue", "1500",
    ]);

    // Only aggregate active=yes items
    let r = c.cmds(&[
        "FT.AGGREGATE",
        "idx",
        "@active:{yes}",
        "GROUPBY",
        "1",
        "@region",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "cnt",
        "REDUCE",
        "SUM",
        "1",
        "@revenue",
        "AS",
        "total",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 2, "2 regions with active=yes");

    let rows: Vec<&[RespValue]> = arr[1..].iter().map(|v| v.as_array()).collect();
    for row in rows {
        let region_pos = row.iter().position(|v| v.as_str() == "region").unwrap();
        let region = row[region_pos + 1].as_str();
        let cnt_pos = row.iter().position(|v| v.as_str() == "cnt").unwrap();
        let cnt: i64 = row[cnt_pos + 1].as_str().parse().unwrap();
        let total_pos = row.iter().position(|v| v.as_str() == "total").unwrap();
        let total: f64 = row[total_pos + 1].as_str().parse().unwrap();

        match region {
            "us" => {
                assert_eq!(cnt, 2, "2 active us items");
                assert!((total - 2500.0).abs() < 1.0, "us revenue {total}");
            }
            "eu" => {
                assert_eq!(cnt, 1, "1 active eu item");
                assert!((total - 2000.0).abs() < 1.0, "eu revenue {total}");
            }
            _ => panic!("unexpected region {region}"),
        }
    }
}

// ── FT.TAGVALS ───────────────────────────────────────────────────────────────

#[test]
fn test_ft_tagvals_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "color",
        "TAG",
    ]);

    c.cmds(&["HSET", "p:1", "color", "red"]);
    c.cmds(&["HSET", "p:2", "color", "blue"]);
    c.cmds(&["HSET", "p:3", "color", "red"]); // duplicate — should deduplicate
    c.cmds(&["HSET", "p:4", "color", "green"]);

    let r = c.cmds(&["FT.TAGVALS", "idx", "color"]);
    let arr = r.as_array();
    let mut vals: Vec<&str> = arr.iter().map(|v| v.as_str()).collect();
    vals.sort();

    assert_eq!(
        vals,
        vec!["blue", "green", "red"],
        "should return deduplicated sorted values"
    );
}

#[test]
fn test_ft_tagvals_empty_index() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "category",
        "TAG",
    ]);

    // No keys — should return empty array
    let r = c.cmds(&["FT.TAGVALS", "idx", "category"]);
    assert_eq!(r.as_array().len(), 0);
}

#[test]
fn test_ft_tagvals_wrong_field_type() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
        "score",
        "NUMERIC",
    ]);

    // Querying a TEXT field should error (not TAG)
    assert!(c.cmds(&["FT.TAGVALS", "idx", "name"]).is_error());
    assert!(c.cmds(&["FT.TAGVALS", "idx", "score"]).is_error());
}

#[test]
fn test_ft_tagvals_pipe_separated() {
    // A TAG field's values are separated by a comma unless the schema says
    // otherwise — here it says `|`.
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "tags",
        "TAG",
        "SEPARATOR",
        "|",
    ]);

    // Pipe-separated multi-value TAG
    c.cmds(&["HSET", "p:1", "tags", "electronics|gadgets"]);
    c.cmds(&["HSET", "p:2", "tags", "electronics|furniture"]);

    let r = c.cmds(&["FT.TAGVALS", "idx", "tags"]);
    let mut vals: Vec<&str> = r.as_array().iter().map(|v| v.as_str()).collect();
    vals.sort();
    assert_eq!(vals, vec!["electronics", "furniture", "gadgets"]);
}

// ── FT.SYNUPDATE / FT.SYNDUMP ─────────────────────────────────────────────────

#[test]
fn test_ft_synupdate_syndump_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    // Add a synonym group
    assert!(
        c.cmds(&["FT.SYNUPDATE", "idx", "grp1", "hello", "hi", "hey"])
            .is_ok()
    );

    // SYNDUMP should show the inverted mapping: term → [group_id]
    let r = c.cmds(&["FT.SYNDUMP", "idx"]);
    let arr = r.as_array();
    // Format: [term1, [grp], term2, [grp], ...]
    assert!(arr.len() >= 2, "should have at least one term entry");

    // Collect term → groups mapping from the flat array
    let mut found_terms = std::collections::HashSet::new();
    let mut i = 0;
    while i + 1 < arr.len() {
        let term = arr[i].as_str();
        found_terms.insert(term);
        let groups = arr[i + 1].as_array();
        assert!(
            groups.iter().any(|g| g.as_str() == "grp1"),
            "term {term} should belong to grp1"
        );
        i += 2;
    }
    assert!(found_terms.contains("hello"));
    assert!(found_terms.contains("hi"));
    assert!(found_terms.contains("hey"));
}

#[test]
fn test_ft_synupdate_multiple_groups() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    c.cmds(&["FT.SYNUPDATE", "idx", "grp1", "world", "earth"]);
    c.cmds(&["FT.SYNUPDATE", "idx", "grp2", "world", "globe"]);

    let r = c.cmds(&["FT.SYNDUMP", "idx"]);
    let arr = r.as_array();

    // "world" belongs to both grp1 and grp2
    let mut i = 0;
    while i + 1 < arr.len() {
        if arr[i].as_str() == "world" {
            let groups = arr[i + 1].as_array();
            let gids: Vec<&str> = groups.iter().map(|g| g.as_str()).collect();
            assert!(gids.contains(&"grp1"), "world should be in grp1");
            assert!(gids.contains(&"grp2"), "world should be in grp2");
        }
        i += 2;
    }
}

#[test]
fn test_ft_syndump_empty() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    let r = c.cmds(&["FT.SYNDUMP", "idx"]);
    assert_eq!(r.as_array().len(), 0, "no synonyms → empty array");
}

// ── FT.SPELLCHECK ─────────────────────────────────────────────────────────────

#[test]
fn test_ft_spellcheck_finds_suggestions() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "body",
        "TEXT",
    ]);

    // Populate vocabulary
    c.cmds(&["HSET", "doc:1", "body", "hello world programming"]);
    c.cmds(&["HSET", "doc:2", "body", "database indexing search"]);

    // "helo" is one edit from "hello"
    let r = c.cmds(&["FT.SPELLCHECK", "idx", "helo", "DISTANCE", "1"]);
    let arr = r.as_array();

    // Should return at least one TERM entry
    assert!(!arr.is_empty(), "should have spell-check results");

    // Each entry: ["TERM", term, [[score, suggestion], ...]]
    // `TERM` is a simple string, as RediSearch sends it (#590).
    let entry = arr[0].as_array();
    assert!(
        matches!(&entry[0], RespValue::SimpleStr(term) if term == "TERM"),
        "{entry:?}"
    );
    assert_eq!(entry[1].as_str(), "helo");
    let suggestions = entry[2].as_array();
    assert!(
        !suggestions.is_empty(),
        "should have at least one suggestion"
    );

    // Under RESP3 the reply is a map of `results`, a simple string too
    // (RediSearch's `RedisModule_ReplyKV_Map(reply, "results")`).
    let mut raw = TcpStream::connect(("127.0.0.1", port)).unwrap();
    raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut reader = BufReader::new(raw.try_clone().unwrap());
    raw.write_all(b"*2\r\n$5\r\nHELLO\r\n$1\r\n3\r\n").unwrap();
    raw.write_all(b"*3\r\n$13\r\nFT.SPELLCHECK\r\n$3\r\nidx\r\n$4\r\nhelo\r\n")
        .unwrap();
    // After what `HELLO` answers: the map, and its one name.
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if line == "+results\r\n" {
            break;
        }
        assert!(lines.len() < 512, "no `+results` in {lines:?}");
        lines.push(line);
    }
    assert_eq!(lines.last().map(String::as_str), Some("%1\r\n"));

    // Each suggestion: [score, word]
    let found_hello = suggestions.iter().any(|s| {
        let pair = s.as_array();
        pair[1].as_str() == "hello"
    });
    assert!(found_hello, "hello should be suggested for helo");
}

#[test]
fn test_ft_spellcheck_correct_word_skipped() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "body",
        "TEXT",
    ]);
    c.cmds(&["HSET", "doc:1", "body", "hello world"]);

    // "hello" is already in the vocabulary — should not appear in results
    let r = c.cmds(&["FT.SPELLCHECK", "idx", "hello"]);
    assert_eq!(
        r.as_array().len(),
        0,
        "correctly spelled word should produce no results"
    );
}

#[test]
fn test_ft_spellcheck_distance_zero_no_results() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "body",
        "TEXT",
    ]);
    c.cmds(&["HSET", "doc:1", "body", "hello world"]);

    // DISTANCE 0 means exact match only — typo gets no suggestions
    let r = c.cmds(&["FT.SPELLCHECK", "idx", "helo", "DISTANCE", "0"]);
    let arr = r.as_array();
    // Either empty or the term entry has no suggestions
    if !arr.is_empty() {
        let entry = arr[0].as_array();
        let suggestions = entry[2].as_array();
        assert!(
            suggestions.is_empty(),
            "distance 0 should give no suggestions"
        );
    }
}

// ── FT.ALIAS ─────────────────────────────────────────────────────────────────

#[test]
fn test_ft_alias_add_del_update() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "myidx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
    ]);

    // ALIASADD
    assert!(c.cmds(&["FT.ALIASADD", "myalias", "myidx"]).is_ok());

    // An alias is a name for the index, listed by FT.ALIASLIST. It is not an
    // index of its own, so FT._LIST does not show it.
    let aliases = c.cmds(&["FT.ALIASLIST", "myidx"]);
    let names: Vec<&str> = aliases.as_array().iter().map(|v| v.as_str()).collect();
    assert_eq!(names, ["myalias"]);
    let list = c.cmds(&["FT._LIST"]);
    let names: Vec<&str> = list.as_array().iter().map(|v| v.as_str()).collect();
    assert!(!names.contains(&"myalias"), "an alias is not an index");

    // Can't add the same alias twice
    assert!(c.cmds(&["FT.ALIASADD", "myalias", "myidx"]).is_error());

    // ALIASUPDATE overwrites
    c.cmds(&[
        "FT.CREATE",
        "otheridx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "x:",
        "SCHEMA",
        "tag",
        "TAG",
    ]);
    assert!(c.cmds(&["FT.ALIASUPDATE", "myalias", "otheridx"]).is_ok());

    // ALIASDEL
    assert!(c.cmds(&["FT.ALIASDEL", "myalias"]).is_ok());
    let list2 = c.cmds(&["FT._LIST"]);
    let names2: Vec<&str> = list2.as_array().iter().map(|v| v.as_str()).collect();
    assert!(
        !names2.contains(&"myalias"),
        "alias should be gone after ALIASDEL"
    );
}

#[test]
fn test_ft_alias_missing_index_errors() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Aliasing a non-existent index should error
    assert!(c.cmds(&["FT.ALIASADD", "alias", "doesnotexist"]).is_error());
    assert!(
        c.cmds(&["FT.ALIASUPDATE", "alias", "doesnotexist"])
            .is_error()
    );
}

#[test]
fn test_ft_alias_searchable() {
    // An alias should be usable in FT.SEARCH and FT.INFO
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "real",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "vec",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "2",
        "DISTANCE_METRIC",
        "L2",
    ]);
    c.cmds(&["FT.ALIASADD", "alias", "real"]);

    let blob = pack_f32(&[1.0, 0.0]);
    c.cmd(&[b"HSET", b"v:1", b"vec", &blob]);

    // FT.INFO via alias
    let info = c.cmds(&["FT.INFO", "alias"]);
    assert!(!info.is_error(), "FT.INFO via alias should work");

    // FT.SEARCH via alias
    let query = pack_f32(&[1.0, 0.0]);
    let r = c.cmd(&[
        b"FT.SEARCH",
        b"alias",
        b"*=>[KNN 1 @vec $q AS score]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"DIALECT",
        b"2",
    ]);
    assert!(!r.is_error(), "FT.SEARCH via alias should work");
    assert_eq!(r.as_array()[0].as_int(), 1);
}

// ── FT.DICTADD / FT.DICTDEL / FT.DICTDUMP ────────────────────────────────────

#[test]
fn test_ft_dict_add_dump_del() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // DICTADD — returns count of newly added words
    let added = c.cmds(&["FT.DICTADD", "mydict", "apple", "banana", "cherry"]);
    assert_eq!(added.as_int(), 3);

    // Adding the same words again returns 0 (already exist)
    let added2 = c.cmds(&["FT.DICTADD", "mydict", "apple", "banana"]);
    assert_eq!(added2.as_int(), 0);

    // DICTDUMP returns all words sorted
    let r = c.cmds(&["FT.DICTDUMP", "mydict"]);
    let mut words: Vec<&str> = r.as_array().iter().map(|v| v.as_str()).collect();
    words.sort();
    assert_eq!(words, vec!["apple", "banana", "cherry"]);

    // DICTDEL — returns count of words removed
    let del = c.cmds(&["FT.DICTDEL", "mydict", "apple", "nosuch"]);
    assert_eq!(del.as_int(), 1, "only apple should be removed");

    // DICTDUMP after delete
    let r2 = c.cmds(&["FT.DICTDUMP", "mydict"]);
    let mut words2: Vec<&str> = r2.as_array().iter().map(|v| v.as_str()).collect();
    words2.sort();
    assert_eq!(words2, vec!["banana", "cherry"]);
}

#[test]
fn test_ft_dictdump_missing_dict() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // DICTDUMP on a dict that doesn't exist returns empty array
    let r = c.cmds(&["FT.DICTDUMP", "nosuch"]);
    assert_eq!(r.as_array().len(), 0);
}

#[test]
fn test_ft_dictdel_missing_dict() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // DICTDEL on a dict that doesn't exist returns 0
    let r = c.cmds(&["FT.DICTDEL", "nosuch", "word"]);
    assert_eq!(r.as_int(), 0);
}

#[test]
fn test_ft_dict_multiple_dicts() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    // Dicts are independent namespaces
    c.cmds(&["FT.DICTADD", "fruits", "apple", "pear"]);
    c.cmds(&["FT.DICTADD", "colors", "red", "blue"]);

    let fruits = c.cmds(&["FT.DICTDUMP", "fruits"]);
    let mut fw: Vec<&str> = fruits.as_array().iter().map(|v| v.as_str()).collect();
    fw.sort();
    assert_eq!(fw, vec!["apple", "pear"]);

    let colors = c.cmds(&["FT.DICTDUMP", "colors"]);
    let mut cw: Vec<&str> = colors.as_array().iter().map(|v| v.as_str()).collect();
    cw.sort();
    assert_eq!(cw, vec!["blue", "red"]);
}

// ── FT.SPELLCHECK with TERMS INCLUDE/EXCLUDE ──────────────────────────────────

#[test]
fn test_ft_spellcheck_terms_include() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "body",
        "TEXT",
    ]);
    // Sparse text so vocabulary is small
    c.cmds(&["HSET", "doc:1", "body", "car"]);

    // Add a dict with additional words
    c.cmds(&["FT.DICTADD", "extra", "cart", "card", "care"]);

    // Query "carz" — with INCLUDE extra, suggestions from dict are also considered
    let r = c.cmds(&[
        "FT.SPELLCHECK",
        "idx",
        "carz",
        "DISTANCE",
        "1",
        "TERMS",
        "INCLUDE",
        "extra",
    ]);
    let arr = r.as_array();
    if !arr.is_empty() {
        let entry = arr[0].as_array();
        let suggestions = entry[2].as_array();
        let words: Vec<&str> = suggestions
            .iter()
            .map(|s| s.as_array()[1].as_str())
            .collect();
        // Should suggest "cart", "card", or "care" from the included dict
        let has_dict_word = words
            .iter()
            .any(|&w| matches!(w, "cart" | "card" | "care" | "car"));
        assert!(
            has_dict_word,
            "included dict words should appear in suggestions: {:?}",
            words
        );
    }
}

// ── FT.HYBRID ─────────────────────────────────────────────────────────────────
//
// The reply is Redis 8.10's: `total_results N results [row ...] warnings [...]
// execution_time ms`, each row a flat list of names and values.

/// `total_results` and the rows of an FT.HYBRID reply.
fn hybrid_rows(reply: &RespValue) -> (i64, Vec<Vec<(String, String)>>) {
    let top = reply.as_array();
    assert_eq!(top.len(), 8, "{reply:?}");
    assert_eq!(top[0].as_str(), "total_results");
    assert_eq!(top[2].as_str(), "results");
    assert_eq!(top[4].as_str(), "warnings");
    assert_eq!(top[6].as_str(), "execution_time");
    assert!(top[7].as_str().parse::<f64>().is_ok(), "{reply:?}");
    let rows = top[3]
        .as_array()
        .iter()
        .map(|row| {
            row.as_array()
                .chunks(2)
                .map(|kv| {
                    let value = match &kv[1] {
                        RespValue::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
                        other => other.as_str().to_string(),
                    };
                    (kv[0].as_str().to_string(), value)
                })
                .collect()
        })
        .collect();
    (top[1].as_int(), rows)
}

fn row_get<'a>(row: &'a [(String, String)], name: &str) -> Option<&'a str> {
    row.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn row_names(row: &[(String, String)]) -> Vec<&str> {
    row.iter().map(|(k, _)| k.as_str()).collect()
}

fn hybrid_keys(rows: &[Vec<(String, String)>]) -> Vec<&str> {
    rows.iter()
        .map(|row| row_get(row, "__key").unwrap())
        .collect()
}

fn error_text(reply: &RespValue) -> &str {
    match reply {
        RespValue::Error(e) => e.trim_start_matches('-'),
        other => panic!("not an error: {other:?}"),
    }
}

/// An index `idx` on `d:` with a TEXT `title` and a 4-dimensional L2 `v`.
fn hybrid_index(c: &mut Conn, extra: &[&str]) {
    let mut args = vec![
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "d:",
        "SCHEMA",
    ];
    args.extend_from_slice(&["title", "TEXT"]);
    args.extend_from_slice(extra);
    args.extend_from_slice(&[
        "v",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);
    assert!(c.cmds(&args).is_ok());
}

/// `FT.HYBRID` with `words`, then the vector `q` as `PARAMS 2 q`.
fn hybrid(c: &mut Conn, words: &[&str], q: &[f32]) -> RespValue {
    let q = pack_f32(q);
    let mut args: Vec<&[u8]> = words.iter().map(|w| w.as_bytes()).collect();
    args.extend_from_slice(&[b"PARAMS", b"2", b"q", &q]);
    c.cmd(&args)
}

#[test]
fn test_ft_hybrid_rrf_default() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v_match = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let v_far = pack_f32(&[0.0, 0.0, 1.0, 0.0]);
    c.cmd(&[
        b"HSET",
        b"d:1",
        b"title",
        b"rust programming",
        b"v",
        &v_match,
    ]);
    c.cmd(&[b"HSET", b"d:2", b"title", b"python tutorial", b"v", &v_far]);
    c.cmd(&[b"HSET", b"d:3", b"title", b"rust deep dive", b"v", &v_match]);

    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:rust",
            "VSIM",
            "@v",
            "$q",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 3);
    // Without LOAD a row is the key and the fused score.
    assert_eq!(row_names(&rows[0]), ["__key", "__score"]);
    let mut top = hybrid_keys(&rows)[..2].to_vec();
    top.sort();
    assert_eq!(
        top,
        ["d:1", "d:3"],
        "matched by text and by vector: {rows:?}"
    );
    assert_eq!(hybrid_keys(&rows)[2], "d:2");
}

#[test]
fn test_ft_hybrid_linear_alpha_text_heavy() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v_close = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let v_medium = pack_f32(&[0.7, 0.7, 0.0, 0.0]);
    c.cmd(&[
        b"HSET",
        b"d:text",
        b"title",
        b"rust programming",
        b"v",
        &v_medium,
    ]);
    c.cmd(&[
        b"HSET",
        b"d:vec",
        b"title",
        b"unrelated content",
        b"v",
        &v_close,
    ]);
    let q = [1.0, 0.0, 0.0, 0.0];
    let linear = |c: &mut Conn, alpha: &str, beta: &str| {
        let r = hybrid(
            c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "@title:rust",
                "VSIM",
                "@v",
                "$q",
                "COMBINE",
                "LINEAR",
                "4",
                "ALPHA",
                alpha,
                "BETA",
                beta,
            ],
            &q,
        );
        hybrid_rows(&r).1
    };
    // The text weighs most: the text match first, for all its far vector.
    assert_eq!(hybrid_keys(&linear(&mut c, "0.9", "0.1"))[0], "d:text");
    // The vector weighs most: the closer vector first.
    assert_eq!(hybrid_keys(&linear(&mut c, "0.1", "0.9"))[0], "d:vec");
}

#[test]
fn test_ft_hybrid_errors() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v = [1.0, 0.0, 0.0, 0.0];

    let r = hybrid(
        &mut c,
        &["FT.HYBRID", "nosuch", "SEARCH", "x", "VSIM", "@v", "$q"],
        &v,
    );
    assert_eq!(
        error_text(&r),
        "SEARCH_INDEX_NOT_FOUND Index not found: nosuch"
    );
    assert!(c.cmds(&["FT.HYBRID", "idx", "SEARCH", "x"]).is_error());
    assert!(
        c.cmds(&[
            "FT.HYBRID",
            "idx",
            "VSIM",
            "@v",
            "$q",
            "PARAMS",
            "2",
            "q",
            "x"
        ])
        .is_error()
    );
    let r = c.cmds(&[
        "FT.HYBRID",
        "idx",
        "SEARCH",
        "@title:x",
        "VSIM",
        "@v",
        "$q",
        "PARAMS",
        "0",
    ]);
    assert_eq!(
        error_text(&r),
        "SEARCH_PARAM_NOT_FOUND Parameter not found `q`"
    );
    let r = hybrid(
        &mut c,
        &["FT.HYBRID", "idx", "SEARCH", "x", "VSIM", "@title", "$q"],
        &v,
    );
    assert_eq!(
        error_text(&r),
        "SEARCH_SYNTAX Expected a VECTOR field `title`"
    );
    let r = c.cmds(&[
        "FT.HYBRID",
        "idx",
        "SEARCH",
        "x",
        "VSIM",
        "@v",
        "$q",
        "PARAMS",
        "2",
        "q",
        "abc",
    ]);
    assert_eq!(
        error_text(&r),
        "SEARCH_QUERY_BAD Error parsing vector similarity query: query vector blob size (3) does not match index's expected size (16)."
    );
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "x",
            "VSIM",
            "@v",
            "$q",
            "KNN",
            "4",
            "K",
            "2",
            "EF_RUNTIME",
            "10",
        ],
        &v,
    );
    assert_eq!(
        error_text(&r),
        "SEARCH_OPTION_INVALID Invalid option (Error parsing vector similarity parameters)"
    );
}

/// #767: `SCORER` in the `SEARCH` clause, as every RedisVL `HybridQuery`
/// sends it. An unknown scorer, or one not in capitals, is refused with
/// Redis's error.
#[test]
fn test_ft_hybrid_scorer_unknown() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v = [1.0, 0.0, 0.0, 0.0];
    for name in ["NOPE", "tfidf"] {
        let r = hybrid(
            &mut c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "@title:rust",
                "SCORER",
                name,
                "VSIM",
                "@v",
                "$q",
            ],
            &v,
        );
        assert_eq!(
            error_text(&r),
            format!("SEARCH_QUERY_BAD No such scorer {name}")
        );
    }
}

/// The five documents of the Redis 8.10.2 comparison, as a hash or a JSON
/// document, under an index `idx` on `d:` with `title`, `tag`, `n` and `v`.
fn scorer_corpus(c: &mut Conn, json: bool) {
    let docs: [(&str, &str, &str, &str, [f32; 4]); 5] = [
        (
            "1",
            "rust programming rust",
            "tech",
            "1",
            [1.0, 0.0, 0.0, 0.0],
        ),
        ("2", "python tutorial", "tech", "2", [0.0, 0.0, 1.0, 0.0]),
        (
            "3",
            "rust deep dive into the rust compiler internals",
            "tech",
            "3",
            [0.9, 0.1, 0.0, 0.0],
        ),
        (
            "4",
            "cooking with rust pans",
            "food",
            "4",
            [0.0, 1.0, 0.0, 0.0],
        ),
        ("5", "compiler design", "tech", "5", [0.5, 0.5, 0.0, 0.0]),
    ];
    let schema: &[&str] = if json {
        &[
            "FT.CREATE",
            "idx",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "d:",
            "SCHEMA",
            "$.title",
            "AS",
            "title",
            "TEXT",
            "$.tag",
            "AS",
            "tag",
            "TAG",
            "$.n",
            "AS",
            "n",
            "NUMERIC",
            "$.v",
            "AS",
            "v",
            "VECTOR",
            "FLAT",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "4",
            "DISTANCE_METRIC",
            "L2",
        ]
    } else {
        &[
            "FT.CREATE",
            "idx",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "d:",
            "SCHEMA",
            "title",
            "TEXT",
            "tag",
            "TAG",
            "n",
            "NUMERIC",
            "v",
            "VECTOR",
            "FLAT",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "4",
            "DISTANCE_METRIC",
            "L2",
        ]
    };
    assert!(c.cmds(schema).is_ok());
    for (id, title, tag, n, v) in docs {
        let key = format!("d:{id}");
        if json {
            let doc = format!(
                r#"{{"title":"{title}","tag":"{tag}","n":{n},"v":[{},{},{},{}]}}"#,
                v[0], v[1], v[2], v[3]
            );
            assert!(c.cmds(&["JSON.SET", &key, "$", &doc]).is_ok());
        } else {
            let packed = pack_f32(&v);
            c.cmd(&[
                b"HSET",
                key.as_bytes(),
                b"title",
                title.as_bytes(),
                b"tag",
                tag.as_bytes(),
                b"n",
                n.as_bytes(),
                b"v",
                &packed,
            ]);
        }
    }
}

/// (key, text score, vector score, fused score) of each row, as yielded.
fn scored(rows: &[Vec<(String, String)>]) -> Vec<(String, Option<String>, Option<String>, String)> {
    rows.iter()
        .map(|row| {
            let get = |name| row_get(row, name).map(str::to_string);
            (
                get("__key").unwrap(),
                get("ts"),
                get("vs"),
                get("hs").unwrap(),
            )
        })
        .collect()
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

/// #767: the scorer `SCORER` names scores the text side, and that score is
/// the one LINEAR fuses. Keys, order and scores as Redis 8.10.2 gives them.
#[test]
fn test_ft_hybrid_scorer_linear_matches_redis() {
    for json in [false, true] {
        scorer_linear_matches_redis(json);
    }
}

fn scorer_linear_matches_redis(json: bool) {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    scorer_corpus(&mut c, json);
    let linear = |c: &mut Conn, scorer: &str| {
        let r = hybrid(
            c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "@title:(rust|compiler)",
                "SCORER",
                scorer,
                "YIELD_SCORE_AS",
                "ts",
                "VSIM",
                "@v",
                "$q",
                "YIELD_SCORE_AS",
                "vs",
                "COMBINE",
                "LINEAR",
                "6",
                "ALPHA",
                "0.7",
                "BETA",
                "0.3",
                "YIELD_SCORE_AS",
                "hs",
            ],
            &[1.0, 0.0, 0.0, 0.0],
        );
        let (total, rows) = hybrid_rows(&r);
        assert_eq!(total, 5);
        scored(&rows)
    };
    let row = |k: &str, ts: Option<String>, vs: &str, hs: &str| {
        (k.to_string(), ts, s(vs), hs.to_string())
    };
    assert_eq!(
        linear(&mut c, "BM25STD"),
        [
            row("d:5", s("2.0682214534"), "0.666666666667", "1.64775501738"),
            row("d:3", s("1.88414804122"), "0.980392151921", "1.61302127443"),
            row("d:1", s("0.754380793747"), "1", "0.828066555623"),
            row(
                "d:4",
                s("0.55313926632"),
                "0.333333333333",
                "0.487197486424"
            ),
            row("d:2", None, "0.333333333333", "0.1"),
        ]
    );
    assert_eq!(
        linear(&mut c, "TFIDF"),
        [
            row("d:5", s("4"), "0.666666666667", "3"),
            row("d:3", s("3"), "0.980392151921", "2.39411764558"),
            row("d:1", s("1"), "1", "1"),
            row("d:4", s("1"), "0.333333333333", "0.8"),
            row("d:2", None, "0.333333333333", "0.1"),
        ]
    );
    // Another scorer, another order: BM25 ranks d:3 first.
    assert_eq!(linear(&mut c, "BM25")[0].0, "d:3");
    assert_eq!(linear(&mut c, "DISMAX")[0].0, "d:1");
}

/// #767: RRF ranks the text side by the chosen scorer.
#[test]
fn test_ft_hybrid_scorer_rrf_matches_redis() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    scorer_corpus(&mut c, false);
    let rrf = |c: &mut Conn, scorer: &str| {
        let r = hybrid(
            c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "@title:(rust|compiler)",
                "SCORER",
                scorer,
                "VSIM",
                "@v",
                "$q",
                "COMBINE",
                "RRF",
                "4",
                "WINDOW",
                "20",
                "CONSTANT",
                "60",
                "LOAD",
                "2",
                "@__key",
                "@__score",
            ],
            &[1.0, 0.0, 0.0, 0.0],
        );
        let (_, rows) = hybrid_rows(&r);
        rows.iter()
            .map(|row| {
                (
                    row_get(row, "__key").unwrap().to_string(),
                    row_get(row, "__score").unwrap().to_string(),
                )
            })
            .collect::<Vec<_>>()
    };
    let got = rrf(&mut c, "TFIDF");
    let keys: Vec<&str> = got.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["d:1", "d:5", "d:3", "d:4", "d:2"]);
    assert_eq!(got[0].1, "0.032266458496");
    assert_eq!(got[2].1, "0.0322580645161");
    assert_eq!(got[4].1, "0.015625");
    let keys: Vec<String> = rrf(&mut c, "BM25STD").into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["d:1", "d:5", "d:3", "d:4", "d:2"]);
}

/// #767: `FILTER` in the `VSIM` clause limits the vector side only, as
/// RedisVL's filtered `HybridQuery` sends it.
#[test]
fn test_ft_hybrid_vsim_filter_matches_redis() {
    for json in [false, true] {
        let port = free_port();
        start_server(port);
        let mut c = Conn::connect(port);
        scorer_corpus(&mut c, json);
        let r = hybrid(
            &mut c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "@title:rust",
                "SCORER",
                "BM25STD",
                "VSIM",
                "@v",
                "$q",
                "FILTER",
                "@tag:{food}",
            ],
            &[1.0, 0.0, 0.0, 0.0],
        );
        let (total, rows) = hybrid_rows(&r);
        assert_eq!(total, 3, "json {json}");
        assert_eq!(hybrid_keys(&rows), ["d:4", "d:1", "d:3"], "json {json}");
        let scores: Vec<&str> = rows
            .iter()
            .map(|r| row_get(r, "__score").unwrap())
            .collect();
        assert_eq!(
            scores,
            ["0.032266458496", "0.016393442623", "0.0161290322581"]
        );

        // Both sides filtered, as RedisVL sends a filter: one document.
        let r = hybrid(
            &mut c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "(~@title:(compiler) (@tag:{tech}))",
                "SCORER",
                "TFIDF",
                "VSIM",
                "@v",
                "$q",
                "FILTER",
                "@tag:{food}",
                "COMBINE",
                "RRF",
                "4",
                "WINDOW",
                "20",
                "CONSTANT",
                "60",
                "LOAD",
                "2",
                "@title",
                "@tag",
                "LIMIT",
                "0",
                "4",
            ],
            &[0.0, 1.0, 0.0, 0.0],
        );
        let (total, rows) = hybrid_rows(&r);
        assert_eq!(total, 5, "json {json}: {rows:?}");
        // LOAD shows what it names, without the key or the score.
        assert_eq!(row_names(&rows[0]), ["title", "tag"], "json {json}");
        // The first three as Redis ranks them. (The fourth is one of the two
        // documents only `~` admits, which FT.SEARCH scores otherwise.)
        let titles: Vec<&str> = rows.iter().map(|r| row_get(r, "title").unwrap()).collect();
        assert_eq!(
            titles[..3],
            [
                "cooking with rust pans",
                "compiler design",
                "rust deep dive into the rust compiler internals",
            ],
            "json {json}"
        );
    }
}

/// #767 on a JSON index: the same scorer, the same order as on a hash.
#[test]
fn test_ft_hybrid_scorer_on_json() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    scorer_corpus(&mut c, true);
    for (scorer, method, first) in [
        ("TFIDF", "LINEAR", "compiler design"),
        ("BM25STD", "LINEAR", "compiler design"),
        ("TFIDF", "RRF", "rust programming rust"),
    ] {
        let mut words = vec![
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:(rust|compiler)",
            "SCORER",
            scorer,
            "VSIM",
            "@v",
            "$q",
            "COMBINE",
            method,
        ];
        if method == "LINEAR" {
            words.extend_from_slice(&["4", "ALPHA", "0.7", "BETA", "0.3"]);
        } else {
            words.push("0");
        }
        words.extend_from_slice(&["LOAD", "2", "@title", "@tag"]);
        let (total, rows) = hybrid_rows(&hybrid(&mut c, &words, &[1.0, 0.0, 0.0, 0.0]));
        assert_eq!(total, 5, "{scorer} {method}");
        assert_eq!(
            row_get(&rows[0], "title"),
            Some(first),
            "{scorer} {method}: {rows:?}"
        );
        assert_eq!(row_get(&rows[4], "title"), Some("python tutorial"));
    }
}

#[test]
fn test_ft_hybrid_yield_score_as() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    c.cmd(&[b"HSET", b"d:1", b"title", b"rust", b"v", &v]);
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:rust",
            "YIELD_SCORE_AS",
            "my_text",
            "VSIM",
            "@v",
            "$q",
            "YIELD_SCORE_AS",
            "my_vec",
            "COMBINE",
            "RRF",
            "2",
            "CONSTANT",
            "60",
            "YIELD_SCORE_AS",
            "my_hybrid",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 1);
    // The fused score goes by its name instead of `__score`.
    assert_eq!(
        row_names(&rows[0]),
        ["my_text", "__key", "my_vec", "my_hybrid"]
    );
    assert_eq!(row_get(&rows[0], "my_vec"), Some("1"));
}

#[test]
fn test_ft_hybrid_sortby_text_score() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v_close = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let v_far = pack_f32(&[0.0, 0.0, 1.0, 0.0]);
    // d:a — strong text match, far vector. d:b — weak text, close vector.
    c.cmd(&[b"HSET", b"d:a", b"title", b"rust rust rust", b"v", &v_far]);
    c.cmd(&[b"HSET", b"d:b", b"title", b"rust", b"v", &v_close]);
    let sorted = |c: &mut Conn, by: &str, order: &str| {
        let r = hybrid(
            c,
            &[
                "FT.HYBRID",
                "idx",
                "SEARCH",
                "@title:rust",
                "YIELD_SCORE_AS",
                "ts",
                "VSIM",
                "@v",
                "$q",
                "YIELD_SCORE_AS",
                "vs",
                "SORTBY",
                "2",
                by,
                order,
            ],
            &[1.0, 0.0, 0.0, 0.0],
        );
        hybrid_rows(&r).1
    };
    assert_eq!(hybrid_keys(&sorted(&mut c, "@ts", "DESC"))[0], "d:a");
    // The vector score is a similarity: higher is closer.
    assert_eq!(hybrid_keys(&sorted(&mut c, "@vs", "DESC"))[0], "d:b");
}

#[test]
fn test_ft_hybrid_sortby_loaded_field() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &["price", "NUMERIC"]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    for (key, price) in [("d:1", "100"), ("d:2", "200"), ("d:3", "50")] {
        c.cmd(&[
            b"HSET",
            key.as_bytes(),
            b"title",
            b"rust",
            b"price",
            price.as_bytes(),
            b"v",
            &v,
        ]);
    }
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:rust",
            "VSIM",
            "@v",
            "$q",
            "SORTBY",
            "2",
            "@price",
            "DESC",
            "LOAD",
            "2",
            "@__key",
            "@price",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (_, rows) = hybrid_rows(&r);
    assert_eq!(hybrid_keys(&rows), ["d:2", "d:1", "d:3"]);
}

#[test]
fn test_ft_hybrid_load_star_returns_all_fields() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    c.cmd(&[
        b"HSET", b"d:1", b"title", b"rust", b"author", b"Steve", b"v", &v,
    ]);
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:rust",
            "VSIM",
            "@v",
            "$q",
            "LOAD",
            "*",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 1);
    assert_eq!(row_get(&rows[0], "title"), Some("rust"));
    assert_eq!(row_get(&rows[0], "author"), Some("Steve"));
}

#[test]
fn test_ft_hybrid_load_specific_fields() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    c.cmd(&[
        b"HSET", b"d:1", b"title", b"rust", b"author", b"Steve", b"secret", b"shh", b"v", &v,
    ]);
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:rust",
            "VSIM",
            "@v",
            "$q",
            "LOAD",
            "2",
            "@title",
            "@author",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (_, rows) = hybrid_rows(&r);
    assert_eq!(row_names(&rows[0]), ["title", "author"]);
}

#[test]
fn test_ft_hybrid_with_full_pipeline() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert!(
        c.cmds(&[
            "FT.CREATE",
            "idx",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "p:",
            "SCHEMA",
            "title",
            "TEXT",
            "category",
            "TAG",
            "price",
            "NUMERIC",
            "v",
            "VECTOR",
            "FLAT",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "4",
            "DISTANCE_METRIC",
            "L2",
        ])
        .is_ok()
    );
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    for (key, title, category, price) in [
        ("p:1", "laptop", "electronics", "1000"),
        ("p:2", "phone", "electronics", "500"),
        ("p:3", "tablet", "electronics", "300"),
        ("p:4", "chair", "furniture", "100"),
    ] {
        c.cmd(&[
            b"HSET",
            key.as_bytes(),
            b"title",
            title.as_bytes(),
            b"category",
            category.as_bytes(),
            b"price",
            price.as_bytes(),
            b"v",
            &v,
        ]);
    }
    // GROUPBY category, REDUCE COUNT and AVG, FILTER on the count.
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "*",
            "VSIM",
            "@v",
            "$q",
            "LOAD",
            "2",
            "@category",
            "@price",
            "GROUPBY",
            "1",
            "@category",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "cnt",
            "REDUCE",
            "AVG",
            "1",
            "@price",
            "AS",
            "avg_price",
            "FILTER",
            "@cnt > 1",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 1, "FILTER @cnt > 1 should leave only electronics");
    assert_eq!(row_get(&rows[0], "category"), Some("electronics"));
    assert_eq!(row_get(&rows[0], "cnt"), Some("3"));
    let avg: f64 = row_get(&rows[0], "avg_price").unwrap().parse().unwrap();
    assert!((avg - 600.0).abs() < 0.5, "avg should be 600, got {avg}");
}

#[test]
fn test_ft_hybrid_apply_after_fusion() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &["price", "NUMERIC"]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    c.cmd(&[b"HSET", b"d:1", b"title", b"a", b"price", b"100", b"v", &v]);
    c.cmd(&[b"HSET", b"d:2", b"title", b"a", b"price", b"200", b"v", &v]);
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:a",
            "VSIM",
            "@v",
            "$q",
            "LOAD",
            "1",
            "@price",
            "APPLY",
            "@price * 1.1",
            "AS",
            "with_tax",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 2);
    for row in &rows {
        let v: f64 = row_get(row, "with_tax").unwrap().parse().unwrap();
        assert!(v > 0.0);
    }
}

#[test]
fn test_ft_hybrid_filter_before_groupby() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &["price", "NUMERIC"]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    c.cmd(&[b"HSET", b"d:1", b"title", b"a", b"price", b"100", b"v", &v]);
    c.cmd(&[b"HSET", b"d:2", b"title", b"a", b"price", b"200", b"v", &v]);
    c.cmd(&[b"HSET", b"d:3", b"title", b"a", b"price", b"50", b"v", &v]);
    // A FILTER after the VSIM clause's own is a step after fusion. The
    // total counts what it leaves; LIMIT pages it.
    let r = hybrid(
        &mut c,
        &[
            "FT.HYBRID",
            "idx",
            "SEARCH",
            "@title:a",
            "VSIM",
            "@v",
            "$q",
            "YIELD_SCORE_AS",
            "vs",
            "LOAD",
            "1",
            "@price",
            "FILTER",
            "@price > 75",
            "LIMIT",
            "0",
            "1",
        ],
        &[1.0, 0.0, 0.0, 0.0],
    );
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 2, "FILTER @price > 75 should drop d:3");
    assert_eq!(rows.len(), 1);
}

/// What the server sends back to `commands`, sent at once on a fresh
/// connection, up to the end of the line after `until`.
fn raw_replies(port: u16, commands: &[Vec<&[u8]>], until: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    for args in commands {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
        stream.write_all(&buf).unwrap();
    }
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&out).into_owned();
        if let Some(at) = text.find(until)
            && text[at + until.len()..].contains("\r\n")
        {
            return text;
        }
        let n = stream.read(&mut chunk).expect(&text);
        assert!(n > 0, "closed: {text}");
        out.extend_from_slice(&chunk[..n]);
    }
}

/// RESP3: the reply and each row are maps, and the time a double.
#[test]
fn test_ft_hybrid_resp3_maps() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    hybrid_index(&mut c, &[]);
    let v = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    c.cmd(&[b"HSET", b"d:1", b"title", b"rust", b"v", &v]);
    let hybrid: Vec<&[u8]> = vec![
        b"FT.HYBRID",
        b"idx",
        b"SEARCH",
        b"@title:rust",
        b"VSIM",
        b"@v",
        b"$q",
        b"PARAMS",
        b"2",
        b"q",
        &v,
    ];
    let raw = raw_replies(port, &[vec![b"HELLO", b"3"], hybrid], "execution_time\r\n");
    let reply = &raw[raw.find("%4\r\n+total_results").expect(&raw)..];
    assert!(
        reply.starts_with(
            "%4\r\n+total_results\r\n:1\r\n+results\r\n*1\r\n%2\r\n$5\r\n__key\r\n$3\r\nd:1\r\n$7\r\n__score\r\n"
        ),
        "{reply}"
    );
    assert!(
        reply.contains("+warnings\r\n*0\r\n+execution_time\r\n,"),
        "{reply}"
    );
}

#[test]
fn test_ft_aggregate_geodistance_and_timefmt() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "events",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "e:",
        "SCHEMA",
        "name",
        "TEXT",
        "lat",
        "NUMERIC",
        "lon",
        "NUMERIC",
        "ts",
        "NUMERIC",
    ]);

    // San Francisco → New York is roughly 4129 km
    c.cmds(&[
        "HSET",
        "e:1",
        "name",
        "trip",
        "lat",
        "37.7749",
        "lon",
        "-122.4194", // SF
        "ts",
        "1700000000", // 2023-11-14
    ]);

    // geodistance from doc point to NYC (40.7128, -74.0060)
    let r1 = c.cmds(&[
        "FT.AGGREGATE",
        "events",
        "*",
        "APPLY",
        "geodistance(@lat, @lon, 40.7128, -74.0060)",
        "AS",
        "dist_m",
    ]);
    let arr1 = r1.as_array();
    let row1 = arr1[1].as_array();
    let dist_pos = row1.iter().position(|v| v.as_str() == "dist_m").unwrap();
    let dist: f64 = row1[dist_pos + 1].as_str().parse().unwrap();
    assert!(
        (dist - 4_129_000.0).abs() < 30_000.0,
        "SF→NYC should be ~4129 km, got {} m",
        dist
    );

    // timefmt with default ISO format
    let r2 = c.cmds(&[
        "FT.AGGREGATE",
        "events",
        "*",
        "APPLY",
        "timefmt(@ts)",
        "AS",
        "iso",
    ]);
    let arr2 = r2.as_array();
    let row2 = arr2[1].as_array();
    let iso_pos = row2.iter().position(|v| v.as_str() == "iso").unwrap();
    let iso = row2[iso_pos + 1].as_str();
    assert_eq!(iso, "2023-11-14T22:13:20Z");

    // timefmt with custom format
    let r3 = c.cmds(&[
        "FT.AGGREGATE",
        "events",
        "*",
        "APPLY",
        r#"timefmt(@ts, "%Y-%m-%d")"#,
        "AS",
        "date",
    ]);
    let arr3 = r3.as_array();
    let row3 = arr3[1].as_array();
    let date_pos = row3.iter().position(|v| v.as_str() == "date").unwrap();
    assert_eq!(row3[date_pos + 1].as_str(), "2023-11-14");

    // timefmt with non-ASCII literal text in the format (#978)
    let r4 = c.cmds(&[
        "FT.AGGREGATE",
        "events",
        "*",
        "APPLY",
        r#"timefmt(@ts, "%Y年%m月%d日")"#,
        "AS",
        "day",
    ]);
    let arr4 = r4.as_array();
    let row4 = arr4[1].as_array();
    let day_pos = row4.iter().position(|v| v.as_str() == "day").unwrap();
    assert_eq!(row4[day_pos + 1].as_str(), "2023年11月14日");
}

#[test]
fn test_p1_multi_vector_hybrid_with_compaction() {
    // Exercises all P1 items in one flow:
    //   - multi-VECTOR schema (image + text embedding)
    //   - FT.HYBRID searching across one of them
    //   - delete enough docs to cross the compaction threshold
    //   - confirm compaction happens, search still returns correct results
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "title",
        "TEXT",
        "category",
        "TAG",
        "img_vec",
        "VECTOR",
        "HNSW",
        "10",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
        "M",
        "16",
        "EF_CONSTRUCTION",
        "200",
        "txt_vec",
        "VECTOR",
        "HNSW",
        "10",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "COSINE",
        "M",
        "16",
        "EF_CONSTRUCTION",
        "200",
    ]);

    // Seed 200 docs with both vectors populated
    for i in 0..200 {
        let img = pack_f32(&[(i as f32) / 200.0, ((200 - i) as f32) / 200.0, 0.0, 0.0]);
        let txt = pack_f32(&[
            ((i * 3) % 200) as f32 / 200.0,
            ((i * 7) % 200) as f32 / 200.0,
            0.0,
            0.0,
        ]);
        let cat = if i % 2 == 0 { "even" } else { "odd" };
        let key = format!("p:{i}");
        c.cmd(&[
            b"HSET",
            key.as_bytes(),
            b"title",
            format!("doc {i}").as_bytes(),
            b"category",
            cat.as_bytes(),
            b"img_vec",
            &img,
            b"txt_vec",
            &txt,
        ]);
    }

    // Hybrid search using only img_vec
    let q = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let r = c.cmd(&[
        b"FT.HYBRID",
        b"idx",
        b"SEARCH",
        b"@category:{even}",
        b"VSIM",
        b"@img_vec",
        b"$q",
        b"COMBINE",
        b"RRF",
        b"0",
        b"LIMIT",
        b"0",
        b"5",
        b"PARAMS",
        b"2",
        b"q",
        &q,
    ]);
    let (count, _) = hybrid_rows(&r);
    assert!(count > 0, "hybrid search should return results");

    // Delete 100 docs to cross the compaction threshold (>= 64 tombstones,
    // > 20% ratio means >40 tombstones out of 200).
    for i in 0..100 {
        c.cmds(&["DEL", &format!("p:{i}")]);
    }

    // Wait for the background compaction worker to drain
    std::thread::sleep(std::time::Duration::from_millis(500));

    fn find_info_value<'a>(arr: &'a [RespValue], key: &str) -> Option<&'a RespValue> {
        let mut i = 0;
        while i + 1 < arr.len() {
            let is_match = match &arr[i] {
                RespValue::Bulk(b) => b.as_slice() == key.as_bytes(),
                RespValue::SimpleStr(s) => s == key,
                _ => false,
            };
            if is_match {
                return Some(&arr[i + 1]);
            }
            i += 2;
        }
        None
    }

    // After compaction, tombstone count should be back to 0 for img_vec
    let info = c.cmds(&["FT.INFO", "idx"]);
    let arr = info.as_array();
    let nested = find_info_value(arr, "hnsw_indexes")
        .expect("hnsw_indexes missing")
        .as_array();
    for entry in nested {
        let entry_arr = entry.as_array();
        let mut field_name = "";
        let mut tombstone = "";
        let mut i = 0;
        while i + 1 < entry_arr.len() {
            match entry_arr[i].as_str() {
                "field" => field_name = entry_arr[i + 1].as_str(),
                "tombstone_count" => tombstone = entry_arr[i + 1].as_str(),
                _ => {}
            }
            i += 2;
        }
        assert_eq!(
            tombstone, "0",
            "field {field_name} should have 0 tombstones after compaction"
        );
    }

    // Search still returns correct results
    let r2 = c.cmd(&[
        b"FT.HYBRID",
        b"idx",
        b"SEARCH",
        b"@category:{odd}",
        b"VSIM",
        b"@img_vec",
        b"$q",
        b"PARAMS",
        b"2",
        b"q",
        &q,
    ]);
    let (count, rows) = hybrid_rows(&r2);
    assert!(count > 0, "search should still work post-compaction");
    // No deleted keys in results
    for key in hybrid_keys(&rows) {
        let n: usize = key.strip_prefix("p:").and_then(|s| s.parse().ok()).unwrap();
        assert!(n >= 100, "deleted key {key} should not appear in results");
    }
}

#[test]
fn test_spellcheck_vocab_across_multiple_text_fields() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "title",
        "TEXT",
        "body",
        "TEXT",
        "tags",
        "TEXT",
    ]);

    // Each TEXT field contributes different tokens to the vocab
    c.cmds(&[
        "HSET",
        "doc:1",
        "title",
        "ergonomic keyboard",
        "body",
        "mechanical switches comfortable typing",
        "tags",
        "office productivity",
    ]);
    c.cmds(&[
        "HSET",
        "doc:2",
        "title",
        "wireless mouse",
        "body",
        "bluetooth ergonomic",
        "tags",
        "office accessories",
    ]);

    // Misspelled "ergonomik" should suggest "ergonomic" — this token
    // appears in both title (doc:1) and body (doc:2).
    let r = c.cmds(&["FT.SPELLCHECK", "idx", "ergonomik", "DISTANCE", "1"]);
    let arr = r.as_array();
    assert!(!arr.is_empty(), "should find suggestions");
    let suggestions = arr[0].as_array()[2].as_array();
    let words: Vec<&str> = suggestions
        .iter()
        .map(|s| s.as_array()[1].as_str())
        .collect();
    assert!(
        words.contains(&"ergonomic"),
        "vocab should aggregate across all TEXT fields, got {words:?}"
    );

    // Add a doc with a brand-new term in only the tags field
    c.cmds(&[
        "HSET",
        "doc:3",
        "title",
        "stand",
        "body",
        "for laptop",
        "tags",
        "ergonomical",
    ]);

    let r2 = c.cmds(&["FT.SPELLCHECK", "idx", "ergonomicl", "DISTANCE", "1"]);
    let arr2 = r2.as_array();
    let suggestions2 = arr2[0].as_array()[2].as_array();
    let words2: Vec<&str> = suggestions2
        .iter()
        .map(|s| s.as_array()[1].as_str())
        .collect();
    assert!(
        words2.contains(&"ergonomical"),
        "incremental vocab should include the new tag-only term"
    );
}

#[test]
fn test_hybrid_picks_correct_vector_field() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "title",
        "TEXT",
        "v1",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
        "v2",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "COSINE",
    ]);

    // d:1 is closest to [1,0,0,0] in v1 but to [0,0,0,1] in v2
    let v1_close = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let v2_close = pack_f32(&[0.0, 0.0, 0.0, 1.0]);
    c.cmd(&[
        b"HSET", b"p:1", b"title", b"alpha", b"v1", &v1_close, b"v2", &v2_close,
    ]);

    // d:2 is the opposite
    c.cmd(&[
        b"HSET", b"p:2", b"title", b"alpha", b"v1", &v2_close, b"v2", &v1_close,
    ]);

    let q = pack_f32(&[1.0, 0.0, 0.0, 0.0]);

    // Hybrid on v1 — d:1 should rank highest
    // Hybrid on v1, vector-only weighting — d:1 should rank first
    let r1 = c.cmd(&[
        b"FT.HYBRID",
        b"idx",
        b"SEARCH",
        b"@title:alpha",
        b"VSIM",
        b"@v1",
        b"$q",
        b"COMBINE",
        b"LINEAR",
        b"4",
        b"ALPHA",
        b"0.0",
        b"BETA",
        b"1.0",
        b"PARAMS",
        b"2",
        b"q",
        &q,
    ]);
    assert_eq!(
        hybrid_keys(&hybrid_rows(&r1).1)[0],
        "p:1",
        "v1-anchored hybrid (vector-only) should rank d:1 first"
    );

    // Hybrid on v2, vector-only weighting — d:2 should rank first
    let r2 = c.cmd(&[
        b"FT.HYBRID",
        b"idx",
        b"SEARCH",
        b"@title:alpha",
        b"VSIM",
        b"@v2",
        b"$q",
        b"COMBINE",
        b"LINEAR",
        b"4",
        b"ALPHA",
        b"0.0",
        b"BETA",
        b"1.0",
        b"PARAMS",
        b"2",
        b"q",
        &q,
    ]);
    assert_eq!(
        hybrid_keys(&hybrid_rows(&r2).1)[0],
        "p:2",
        "v2-anchored hybrid (vector-only) should rank d:2 first"
    );
}

#[test]
fn test_aggregate_geodistance_and_timefmt_combined() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "events",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "e:",
        "SCHEMA",
        "name",
        "TEXT",
        "lat",
        "NUMERIC",
        "lon",
        "NUMERIC",
        "ts",
        "NUMERIC",
    ]);

    // Three events at different cities and times
    c.cmds(&[
        "HSET",
        "e:1",
        "name",
        "sf",
        "lat",
        "37.7749",
        "lon",
        "-122.4194",
        "ts",
        "1700000000",
    ]);
    c.cmds(&[
        "HSET",
        "e:2",
        "name",
        "nyc",
        "lat",
        "40.7128",
        "lon",
        "-74.0060",
        "ts",
        "1700100000",
    ]);
    c.cmds(&[
        "HSET",
        "e:3",
        "name",
        "london",
        "lat",
        "51.5074",
        "lon",
        "-0.1278",
        "ts",
        "1700200000",
    ]);

    // Compute distance from each event to a reference (Tokyo)
    // and format the timestamp as YYYY-MM-DD
    let r = c.cmds(&[
        "FT.AGGREGATE",
        "events",
        "*",
        // A row shows what is loaded, computed or sorted by — `name` is
        // none of the last two.
        "LOAD",
        "1",
        "@name",
        "APPLY",
        "geodistance(@lat, @lon, 35.6762, 139.6503)",
        "AS",
        "to_tokyo_m",
        "APPLY",
        r#"timefmt(@ts, "%F")"#,
        "AS",
        "date",
        "FILTER",
        "@to_tokyo_m < 12000000", // closer than 12,000 km
        "SORTBY",
        "2",
        "@to_tokyo_m",
        "ASC",
    ]);
    let arr = r.as_array();
    let count = arr[0].as_int();
    assert!(count >= 1, "at least one event within 12,000 km of Tokyo");

    // First row should be the closest — that's SF (~ 8,250 km)
    let first = arr[1].as_array();
    let mut name = "";
    let mut date = "";
    let mut dist = 0.0;
    let mut i = 0;
    while i + 1 < first.len() {
        match first[i].as_str() {
            "name" => name = first[i + 1].as_str(),
            "date" => date = first[i + 1].as_str(),
            "to_tokyo_m" => dist = first[i + 1].as_str().parse().unwrap_or(0.0),
            _ => {}
        }
        i += 2;
    }
    assert_eq!(name, "sf");
    assert_eq!(date, "2023-11-14");
    assert!(
        dist > 8_000_000.0 && dist < 9_000_000.0,
        "SF→Tokyo should be roughly 8,250 km, got {dist} m"
    );
}

#[test]
fn test_hybrid_full_pipeline_with_geodistance() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "stores",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "s:",
        "SCHEMA",
        "name",
        "TEXT",
        "city",
        "TAG",
        "lat",
        "NUMERIC",
        "lon",
        "NUMERIC",
        "embedding",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "COSINE",
    ]);

    let v_a = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let v_b = pack_f32(&[0.7, 0.7, 0.0, 0.0]);
    let v_c = pack_f32(&[0.0, 1.0, 0.0, 0.0]);

    c.cmd(&[
        b"HSET",
        b"s:1",
        b"name",
        b"cafe alpha",
        b"city",
        b"sf",
        b"lat",
        b"37.77",
        b"lon",
        b"-122.41",
        b"embedding",
        &v_a,
    ]);
    c.cmd(&[
        b"HSET",
        b"s:2",
        b"name",
        b"cafe beta",
        b"city",
        b"sf",
        b"lat",
        b"37.78",
        b"lon",
        b"-122.42",
        b"embedding",
        &v_b,
    ]);
    c.cmd(&[
        b"HSET",
        b"s:3",
        b"name",
        b"cafe gamma",
        b"city",
        b"nyc",
        b"lat",
        b"40.71",
        b"lon",
        b"-74.00",
        b"embedding",
        &v_c,
    ]);

    let q = pack_f32(&[1.0, 0.0, 0.0, 0.0]);

    // Hybrid retrieval, then groupby city to get per-city stats
    let r = c.cmd(&[
        b"FT.HYBRID",
        b"stores",
        b"SEARCH",
        b"@name:cafe",
        b"VSIM",
        b"@embedding",
        b"$q",
        b"COMBINE",
        b"LINEAR",
        b"4",
        b"ALPHA",
        b"0.5",
        b"BETA",
        b"0.5",
        b"LOAD",
        b"3",
        b"@city",
        b"@lat",
        b"@lon",
        b"PARAMS",
        b"2",
        b"q",
        &q,
        b"GROUPBY",
        b"1",
        b"@city",
        b"REDUCE",
        b"COUNT",
        b"0",
        b"AS",
        b"cnt",
        b"FILTER",
        b"@cnt > 1",
    ]);
    let (total, rows) = hybrid_rows(&r);
    assert_eq!(total, 1, "only sf has cnt > 1");
    assert_eq!(row_get(&rows[0], "city"), Some("sf"));
    assert_eq!(row_get(&rows[0], "cnt"), Some("2"));
}

#[test]
fn test_alter_then_hybrid_on_new_vector_field() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "title",
        "TEXT",
        "v1",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    let v_match = pack_f32(&[1.0, 0.0, 0.0, 0.0]);
    let v_other = pack_f32(&[0.0, 1.0, 0.0, 0.0]);
    c.cmd(&[
        b"HSET", b"p:1", b"title", b"alpha", b"v1", &v_match, b"v2", &v_other,
    ]); // v2 not in schema yet
    c.cmd(&[
        b"HSET", b"p:2", b"title", b"alpha", b"v1", &v_other, b"v2", &v_match,
    ]);

    // Add v2 to the schema; backfill should pick up existing values
    c.cmds(&[
        "FT.ALTER",
        "idx",
        "SCHEMA",
        "ADD",
        "v2",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "4",
        "DISTANCE_METRIC",
        "L2",
    ]);

    let q = pack_f32(&[1.0, 0.0, 0.0, 0.0]);

    // Hybrid using the just-added v2 field — p:2 should win (better VSIM on @v2).
    //
    // Use COMBINE LINEAR with ALPHA=0 BETA=1 so ordering follows vector rank only.
    // Default RRF gives both docs the same fused score when each is rank-1 in one
    // list and rank-2 in the other; `sort_unstable_by` then picks first arbitrarily.
    let r = c.cmd(&[
        b"FT.HYBRID",
        b"idx",
        b"SEARCH",
        b"@title:alpha",
        b"VSIM",
        b"@v2",
        b"$q",
        b"COMBINE",
        b"LINEAR",
        b"4",
        b"ALPHA",
        b"0",
        b"BETA",
        b"1",
        b"PARAMS",
        b"2",
        b"q",
        &q,
    ]);
    assert_eq!(
        hybrid_keys(&hybrid_rows(&r).1)[0],
        "p:2",
        "hybrid on FT.ALTER-added field should work end-to-end"
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// HEXPIRE / HPEXPIRE — Redis 7.4 hash field TTL commands
// ═════════════════════════════════════════════════════════════════════════════

// HEXPIRE on a missing key returns -2 for every field
#[test]
fn test_hexpire_missing_key() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let r = c.cmds(&["HEXPIRE", "nosuch", "100", "FIELDS", "2", "a", "b"]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0].as_int(), -2);
    assert_eq!(arr[1].as_int(), -2);
}

// HEXPIRE returns -2 for fields that don't exist on a real hash
#[test]
fn test_hexpire_missing_fields() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "1"]);
    let r = c.cmds(&["HEXPIRE", "h", "100", "FIELDS", "2", "a", "missing"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 1); // a got the TTL
    assert_eq!(arr[1].as_int(), -2); // missing didn't
}

// Basic happy path: set TTL, check it actually evicts the field after expiry
#[test]
fn test_hexpire_basic_eviction() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x", "b", "y"]);
    let r = c.cmds(&["HPEXPIRE", "h", "100", "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_int(), 1);

    // a still alive briefly
    assert_eq!(c.cmds(&["HGET", "h", "a"]).as_str(), "x");

    std::thread::sleep(std::time::Duration::from_millis(220));

    // After expiry, HGET returns nil for a but b is intact
    assert!(c.cmds(&["HGET", "h", "a"]).is_nil());
    assert_eq!(c.cmds(&["HGET", "h", "b"]).as_str(), "y");
}

// HEXPIRE and HPEXPIRE take 0 as now: the field goes, with 2, as in Redis
// 8.10. A negative time is refused.
#[test]
fn test_hexpire_zero_is_now_and_negative_is_refused() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "1", "b", "2"]);
    assert_eq!(
        c.cmds(&["HEXPIRE", "h", "0", "FIELDS", "1", "a"])
            .as_array()[0]
            .as_int(),
        2
    );
    assert!(c.cmds(&["HEXISTS", "h", "a"]).as_int() == 0);
    assert_eq!(
        c.cmds(&["HPEXPIRE", "h", "0", "FIELDS", "1", "b"])
            .as_array()[0]
            .as_int(),
        2
    );
    c.cmds(&["HSET", "h", "c", "3"]);
    for args in [["HEXPIRE", "h", "-5"], ["HPEXPIRE", "h", "-5"]] {
        let mut cmd = args.to_vec();
        cmd.extend_from_slice(&["FIELDS", "1", "c"]);
        assert!(c.cmds(&cmd).is_error(), "{args:?}");
    }
    assert!(c.cmds(&["HEXISTS", "h", "c"]).as_int() == 1);
}

// HEXPIRE NX: only sets if no TTL is currently set
#[test]
fn test_hexpire_nx() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);

    // First NX → sets it
    let r1 = c.cmds(&["HEXPIRE", "h", "100", "NX", "FIELDS", "1", "a"]);
    assert_eq!(r1.as_array()[0].as_int(), 1);

    // Second NX → blocked
    let r2 = c.cmds(&["HEXPIRE", "h", "200", "NX", "FIELDS", "1", "a"]);
    assert_eq!(r2.as_array()[0].as_int(), 0);
}

// HEXPIRE XX: only sets if a TTL is currently set
#[test]
fn test_hexpire_xx() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);

    // XX with no current TTL → blocked
    let r1 = c.cmds(&["HEXPIRE", "h", "100", "XX", "FIELDS", "1", "a"]);
    assert_eq!(r1.as_array()[0].as_int(), 0);

    // Set one, then XX → sets
    c.cmds(&["HEXPIRE", "h", "50", "FIELDS", "1", "a"]);
    let r2 = c.cmds(&["HEXPIRE", "h", "200", "XX", "FIELDS", "1", "a"]);
    assert_eq!(r2.as_array()[0].as_int(), 1);
}

// HEXPIRE GT: only sets if new TTL is greater than current
#[test]
fn test_hexpire_gt() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HEXPIRE", "h", "100", "FIELDS", "1", "a"]);

    // GT with smaller → blocked
    let r1 = c.cmds(&["HEXPIRE", "h", "10", "GT", "FIELDS", "1", "a"]);
    assert_eq!(r1.as_array()[0].as_int(), 0);

    // GT with larger → sets
    let r2 = c.cmds(&["HEXPIRE", "h", "300", "GT", "FIELDS", "1", "a"]);
    assert_eq!(r2.as_array()[0].as_int(), 1);
}

// HEXPIRE LT: only sets if new TTL is less than current
#[test]
fn test_hexpire_lt() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HEXPIRE", "h", "100", "FIELDS", "1", "a"]);

    let r1 = c.cmds(&["HEXPIRE", "h", "999", "LT", "FIELDS", "1", "a"]);
    assert_eq!(r1.as_array()[0].as_int(), 0);

    let r2 = c.cmds(&["HEXPIRE", "h", "50", "LT", "FIELDS", "1", "a"]);
    assert_eq!(r2.as_array()[0].as_int(), 1);
}

// HEXPIRE on a non-hash key returns WRONGTYPE
#[test]
fn test_hexpire_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "s", "string"]);
    assert!(
        c.cmds(&["HEXPIRE", "s", "100", "FIELDS", "1", "a"])
            .is_error()
    );
}

// FIELDS keyword and numfields validation
#[test]
fn test_hexpire_arity_and_syntax() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);

    // Missing FIELDS keyword
    assert!(c.cmds(&["HEXPIRE", "h", "100", "1", "a"]).is_error());
    // numfields=0 is invalid
    assert!(c.cmds(&["HEXPIRE", "h", "100", "FIELDS", "0"]).is_error());
    // numfields doesn't match argument count
    assert!(
        c.cmds(&["HEXPIRE", "h", "100", "FIELDS", "3", "a"])
            .is_error()
    );
}

// Multiple fields in one call — mix of existing and missing
#[test]
fn test_hexpire_multiple_fields() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "1", "b", "2", "c", "3"]);
    let r = c.cmds(&[
        "HEXPIRE", "h", "100", "FIELDS", "4", "a", "b", "c", "missing",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 1);
    assert_eq!(arr[1].as_int(), 1);
    assert_eq!(arr[2].as_int(), 1);
    assert_eq!(arr[3].as_int(), -2);
}

// Calling HEXPIRE upgrades a plain Hash to HashEx; subsequent HSET on the
// same key continues to work normally.
#[test]
fn test_hexpire_upgrades_then_hset_still_works() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "1"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);

    // HSET on the now-HashEx key should still add new fields
    assert_eq!(c.cmds(&["HSET", "h", "b", "2"]).as_int(), 1);
    assert_eq!(c.cmds(&["HGET", "h", "b"]).as_str(), "2");
    assert_eq!(c.cmds(&["HLEN", "h"]).as_int(), 2);
}

// ═════════════════════════════════════════════════════════════════════════════
// HEXPIREAT / HPEXPIREAT
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_hexpireat_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);
    let future = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        + 300;
    let r = c.cmds(&["HEXPIREAT", "h", &future.to_string(), "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_int(), 1);

    // Field is still there
    assert_eq!(c.cmds(&["HGET", "h", "a"]).as_str(), "x");
}

#[test]
fn test_hexpireat_past_timestamp_deletes_field() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x", "b", "y"]);
    let past = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        - 10;
    let r = c.cmds(&["HEXPIREAT", "h", &past.to_string(), "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_int(), 2); // deleted due to past time
    assert!(c.cmds(&["HGET", "h", "a"]).is_nil());
    assert_eq!(c.cmds(&["HGET", "h", "b"]).as_str(), "y");
}

#[test]
fn test_hpexpireat_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);
    let future_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        + 300_000;
    let r = c.cmds(&[
        "HPEXPIREAT",
        "h",
        &future_ms.to_string(),
        "FIELDS",
        "1",
        "a",
    ]);
    assert_eq!(r.as_array()[0].as_int(), 1);
}

#[test]
fn test_hpexpireat_past_deletes() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);
    let past_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        - 5_000;
    let r = c.cmds(&["HPEXPIREAT", "h", &past_ms.to_string(), "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_int(), 2);
    assert!(c.cmds(&["HGET", "h", "a"]).is_nil());
}

#[test]
fn test_hexpireat_missing_key() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let future = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        + 100;
    let r = c.cmds(&[
        "HEXPIREAT",
        "nosuch",
        &future.to_string(),
        "FIELDS",
        "2",
        "a",
        "b",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), -2);
    assert_eq!(arr[1].as_int(), -2);
}

#[test]
fn test_hexpireat_conditions() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "x"]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;

    // NX with no TTL → sets
    let r1 = c.cmds(&[
        "HEXPIREAT",
        "h",
        &(now + 100).to_string(),
        "NX",
        "FIELDS",
        "1",
        "a",
    ]);
    assert_eq!(r1.as_array()[0].as_int(), 1);

    // NX with existing TTL → blocked
    let r2 = c.cmds(&[
        "HEXPIREAT",
        "h",
        &(now + 999).to_string(),
        "NX",
        "FIELDS",
        "1",
        "a",
    ]);
    assert_eq!(r2.as_array()[0].as_int(), 0);

    // GT with later → sets
    let r3 = c.cmds(&[
        "HEXPIREAT",
        "h",
        &(now + 500).to_string(),
        "GT",
        "FIELDS",
        "1",
        "a",
    ]);
    assert_eq!(r3.as_array()[0].as_int(), 1);

    // LT with earlier → sets
    let r4 = c.cmds(&[
        "HEXPIREAT",
        "h",
        &(now + 50).to_string(),
        "LT",
        "FIELDS",
        "1",
        "a",
    ]);
    assert_eq!(r4.as_array()[0].as_int(), 1);
}

#[test]
fn test_hexpireat_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "s", "string"]);
    let future = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        + 100;
    assert!(
        c.cmds(&["HEXPIREAT", "s", &future.to_string(), "FIELDS", "1", "a"])
            .is_error()
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// HTTL / HPTTL / HEXPIRETIME / HPEXPIRETIME
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_httl_missing_key() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let r = c.cmds(&["HTTL", "nosuch", "FIELDS", "2", "a", "b"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), -2);
    assert_eq!(arr[1].as_int(), -2);
}

#[test]
fn test_httl_no_ttl_set() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x", "b", "y"]);
    let r = c.cmds(&["HTTL", "h", "FIELDS", "3", "a", "b", "missing"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), -1);
    assert_eq!(arr[1].as_int(), -1);
    assert_eq!(arr[2].as_int(), -2);
}

#[test]
fn test_httl_after_hexpire_returns_remaining_secs() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);
    let r = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    let v = r.as_array()[0].as_int();
    assert!(v > 290 && v <= 300, "expected ~300, got {v}");
}

/// A field's time is told in full when it is asked for at once: ten seconds
/// as ten, where cutting what had gone by since said nine, and the time of
/// day it was given as that same time.
#[test]
fn a_fields_time_is_told_in_full_when_asked_at_once() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x", "b", "y", "c", "z"]);
    for _ in 0..20 {
        c.cmds(&["HEXPIRE", "h", "10", "FIELDS", "1", "a"]);
        let told = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]).as_array()[0].as_int();
        assert_eq!(told, 10, "HTTL");
        c.cmds(&["HPEXPIRE", "h", "5000", "FIELDS", "1", "b"]);
        let told = c.cmds(&["HPTTL", "h", "FIELDS", "1", "b"]).as_array()[0].as_int();
        assert!((4990..=5000).contains(&told), "HPTTL {told}");
        let at = "4102444800123";
        c.cmds(&["HPEXPIREAT", "h", at, "FIELDS", "1", "c"]);
        let told = c
            .cmds(&["HPEXPIRETIME", "h", "FIELDS", "1", "c"])
            .as_array()[0]
            .as_int();
        assert_eq!(told.to_string(), at, "HPEXPIRETIME");
        // Rounded up, as Redis does: (expire + 999) / 1000.
        let told = c.cmds(&["HEXPIRETIME", "h", "FIELDS", "1", "c"]).as_array()[0].as_int();
        assert_eq!(told, 4102444801, "HEXPIRETIME");
    }
}

/// A field's time is rounded as Redis's `httlGenericCommand` rounds it:
/// `HTTL` and `HEXPIRETIME` up to the next second, `HPTTL` and
/// `HPEXPIRETIME` in whole milliseconds. Not to the nearest second, as a
/// key's `TTL` and `EXPIRETIME` are (#557).
#[test]
fn a_fields_time_is_rounded_up_as_in_redis() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x", "b", "y", "c", "z"]);
    c.cmds(&["HPEXPIRE", "h", "1400", "FIELDS", "1", "a"]);
    let told = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]).as_array()[0].as_int();
    assert_eq!(told, 2, "HTTL of 1400 ms");
    let told = c.cmds(&["HPTTL", "h", "FIELDS", "1", "a"]).as_array()[0].as_int();
    assert!((1000..=1400).contains(&told), "HPTTL {told}");
    // A whole second reads back as itself; a millisecond past it, as the
    // next.
    for (at, secs) in [("4102444800000", 4102444800), ("4102444800001", 4102444801)] {
        c.cmds(&["HPEXPIREAT", "h", at, "FIELDS", "1", "b"]);
        let told = c.cmds(&["HEXPIRETIME", "h", "FIELDS", "1", "b"]).as_array()[0].as_int();
        assert_eq!(told, secs, "HEXPIRETIME of {at}");
        let told = c
            .cmds(&["HPEXPIRETIME", "h", "FIELDS", "1", "b"])
            .as_array()[0]
            .as_int();
        assert_eq!(told.to_string(), at, "HPEXPIRETIME of {at}");
    }
}

#[test]
fn test_hpttl_after_hpexpire_returns_remaining_ms() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HPEXPIRE", "h", "300000", "FIELDS", "1", "a"]);
    let r = c.cmds(&["HPTTL", "h", "FIELDS", "1", "a"]);
    let v = r.as_array()[0].as_int();
    assert!(v > 295_000 && v <= 300_000, "expected ~300000, got {v}");
}

#[test]
fn test_hexpiretime_roundtrip() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let target = now + 600;
    c.cmds(&["HEXPIREAT", "h", &target.to_string(), "FIELDS", "1", "a"]);

    let r = c.cmds(&["HEXPIRETIME", "h", "FIELDS", "1", "a"]);
    let got = r.as_array()[0].as_int();
    assert!(
        (got - target).abs() <= 1,
        "HEXPIRETIME drift: target={target} got={got}"
    );
}

#[test]
fn test_hpexpiretime_roundtrip() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let target_ms = now_ms + 600_000;
    c.cmds(&[
        "HPEXPIREAT",
        "h",
        &target_ms.to_string(),
        "FIELDS",
        "1",
        "a",
    ]);

    let r = c.cmds(&["HPEXPIRETIME", "h", "FIELDS", "1", "a"]);
    let got = r.as_array()[0].as_int();
    assert!(
        (got - target_ms).abs() <= 50,
        "HPEXPIRETIME drift: target={target_ms} got={got}"
    );
}

#[test]
fn test_httl_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "s", "string"]);
    assert!(c.cmds(&["HTTL", "s", "FIELDS", "1", "a"]).is_error());
}

#[test]
fn test_httl_arity() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    assert!(c.cmds(&["HTTL", "h"]).is_error());
    assert!(c.cmds(&["HTTL", "h", "FIELDS"]).is_error());
    assert!(c.cmds(&["HTTL", "h", "FIELDS", "0"]).is_error());
    assert!(c.cmds(&["HTTL", "h", "FIELDS", "2", "a"]).is_error()); // count mismatch
}

#[test]
fn test_httl_after_field_expires_returns_minus_two() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HPEXPIRE", "h", "50", "FIELDS", "1", "a"]);
    std::thread::sleep(std::time::Duration::from_millis(120));
    // After expiry, the field is gone — HTTL should report -2
    let r = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_int(), -2);
}

// ═════════════════════════════════════════════════════════════════════════════
// HPERSIST
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_hpersist_missing_key() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let r = c.cmds(&["HPERSIST", "nosuch", "FIELDS", "2", "a", "b"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), -2);
    assert_eq!(arr[1].as_int(), -2);
}

#[test]
fn test_hpersist_plain_hash_no_ttls() {
    // A hash that's never had HEXPIRE called → all fields return -1 if
    // present, -2 if missing.
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x", "b", "y"]);
    let r = c.cmds(&["HPERSIST", "h", "FIELDS", "3", "a", "b", "missing"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), -1);
    assert_eq!(arr[1].as_int(), -1);
    assert_eq!(arr[2].as_int(), -2);
}

#[test]
fn test_hpersist_removes_ttl() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x", "b", "y"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);

    // a has TTL, b does not, missing doesn't exist
    let r = c.cmds(&["HPERSIST", "h", "FIELDS", "3", "a", "b", "missing"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 1); // removed
    assert_eq!(arr[1].as_int(), -1); // had no TTL
    assert_eq!(arr[2].as_int(), -2); // missing

    // After HPERSIST, HTTL on a should report -1 (no TTL)
    let ttl = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    assert_eq!(ttl.as_array()[0].as_int(), -1);
}

#[test]
fn test_hpersist_idempotent() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);

    let r1 = c.cmds(&["HPERSIST", "h", "FIELDS", "1", "a"]);
    assert_eq!(r1.as_array()[0].as_int(), 1);

    // Second call: TTL is already gone → -1
    let r2 = c.cmds(&["HPERSIST", "h", "FIELDS", "1", "a"]);
    assert_eq!(r2.as_array()[0].as_int(), -1);
}

#[test]
fn test_hpersist_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "s", "string"]);
    assert!(c.cmds(&["HPERSIST", "s", "FIELDS", "1", "a"]).is_error());
}

#[test]
fn test_hpersist_arity() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    assert!(c.cmds(&["HPERSIST", "h"]).is_error());
    assert!(c.cmds(&["HPERSIST", "h", "FIELDS"]).is_error());
    assert!(c.cmds(&["HPERSIST", "h", "FIELDS", "0"]).is_error());
    assert!(c.cmds(&["HPERSIST", "h", "FIELDS", "2", "a"]).is_error());
}

// ═════════════════════════════════════════════════════════════════════════════
// HGETDEL
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_hgetdel_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    c.cmds(&["HSET", "h", "a", "1", "b", "2", "c", "3"]);
    let r = c.cmds(&["HGETDEL", "h", "FIELDS", "3", "a", "b", "missing"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_str(), "1");
    assert_eq!(arr[1].as_str(), "2");
    assert!(arr[2].is_nil());

    // a and b are gone, c remains
    assert!(c.cmds(&["HGET", "h", "a"]).is_nil());
    assert!(c.cmds(&["HGET", "h", "b"]).is_nil());
    assert_eq!(c.cmds(&["HGET", "h", "c"]).as_str(), "3");
}

#[test]
fn test_hgetdel_missing_key() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let r = c.cmds(&["HGETDEL", "nosuch", "FIELDS", "2", "a", "b"]);
    let arr = r.as_array();
    assert!(arr[0].is_nil());
    assert!(arr[1].is_nil());
}

#[test]
fn test_hgetdel_clears_field_ttl() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "x"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);

    let r = c.cmds(&["HGETDEL", "h", "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_str(), "x");

    // HTTL should report -2 (no such field) since it was deleted
    let ttl = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    assert_eq!(ttl.as_array()[0].as_int(), -2);
}

#[test]
fn test_hgetdel_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "s", "string"]);
    assert!(c.cmds(&["HGETDEL", "s", "FIELDS", "1", "a"]).is_error());
}

// ═════════════════════════════════════════════════════════════════════════════
// HGETEX
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_hgetex_no_action_just_reads() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "1", "b", "2"]);
    let r = c.cmds(&["HGETEX", "h", "FIELDS", "2", "a", "missing"]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_str(), "1");
    assert!(arr[1].is_nil());
}

#[test]
fn test_hgetex_ex_sets_ttl() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "1"]);
    let r = c.cmds(&["HGETEX", "h", "EX", "300", "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_str(), "1");

    let ttl = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    let v = ttl.as_array()[0].as_int();
    assert!(v > 290 && v <= 300, "expected ~300, got {v}");
}

#[test]
fn test_hgetex_persist_clears_ttl() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "1"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);

    let r = c.cmds(&["HGETEX", "h", "PERSIST", "FIELDS", "1", "a"]);
    assert_eq!(r.as_array()[0].as_str(), "1");

    let ttl = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    assert_eq!(ttl.as_array()[0].as_int(), -1);
}

#[test]
fn test_hgetex_exat_past_deletes_field() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "1"]);

    let past = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        - 10;
    let r = c.cmds(&["HGETEX", "h", "EXAT", &past.to_string(), "FIELDS", "1", "a"]);
    // We still get the value back, even though the field is gone afterwards
    assert_eq!(r.as_array()[0].as_str(), "1");
    assert!(c.cmds(&["HGET", "h", "a"]).is_nil());
}

#[test]
fn test_hgetex_missing_key() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let r = c.cmds(&["HGETEX", "nosuch", "EX", "100", "FIELDS", "1", "a"]);
    assert!(r.as_array()[0].is_nil());
}

// ═════════════════════════════════════════════════════════════════════════════
// HSETEX
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_hsetex_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let r = c.cmds(&["HSETEX", "h", "300", "FIELDS", "2", "a", "1", "b", "2"]);
    assert_eq!(r.as_int(), 1);

    assert_eq!(c.cmds(&["HGET", "h", "a"]).as_str(), "1");
    assert_eq!(c.cmds(&["HGET", "h", "b"]).as_str(), "2");

    let ttl = c.cmds(&["HTTL", "h", "FIELDS", "2", "a", "b"]);
    let arr = ttl.as_array();
    assert!(arr[0].as_int() > 290);
    assert!(arr[1].as_int() > 290);
}

#[test]
fn test_hsetex_fnx() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "old"]);

    // FNX with one existing field → blocked
    let r = c.cmds(&[
        "HSETEX", "h", "300", "FNX", "FIELDS", "2", "a", "new", "b", "new",
    ]);
    assert_eq!(r.as_int(), 0);
    assert_eq!(c.cmds(&["HGET", "h", "a"]).as_str(), "old");
    assert!(c.cmds(&["HGET", "h", "b"]).is_nil());

    // FNX with no existing fields → succeeds
    let r2 = c.cmds(&["HSETEX", "h", "300", "FNX", "FIELDS", "1", "fresh", "v"]);
    assert_eq!(r2.as_int(), 1);
}

#[test]
fn test_hsetex_fxx() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "1"]);

    // FXX: a exists but b doesn't → blocked
    let r = c.cmds(&[
        "HSETEX", "h", "300", "FXX", "FIELDS", "2", "a", "x", "b", "y",
    ]);
    assert_eq!(r.as_int(), 0);

    // FXX with all fields existing → succeeds
    c.cmds(&["HSET", "h", "b", "2"]);
    let r2 = c.cmds(&[
        "HSETEX", "h", "300", "FXX", "FIELDS", "2", "a", "x", "b", "y",
    ]);
    assert_eq!(r2.as_int(), 1);
    assert_eq!(c.cmds(&["HGET", "h", "a"]).as_str(), "x");
}

#[test]
fn test_hsetex_keepttl() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "1"]);
    c.cmds(&["HEXPIRE", "h", "1000", "FIELDS", "1", "a"]);

    // KEEPTTL: don't overwrite a's existing 1000s TTL with 100s
    let r = c.cmds(&[
        "HSETEX", "h", "100", "KEEPTTL", "FIELDS", "1", "a", "newval",
    ]);
    assert_eq!(r.as_int(), 1);

    let ttl = c.cmds(&["HTTL", "h", "FIELDS", "1", "a"]);
    let v = ttl.as_array()[0].as_int();
    assert!(v > 900, "KEEPTTL should preserve original ~1000, got {v}");
}

#[test]
fn test_hsetex_invalid_seconds() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert!(
        c.cmds(&["HSETEX", "h", "0", "FIELDS", "1", "a", "v"])
            .is_error()
    );
    assert!(
        c.cmds(&["HSETEX", "h", "-1", "FIELDS", "1", "a", "v"])
            .is_error()
    );
}

#[test]
fn test_hsetex_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "s", "string"]);
    assert!(
        c.cmds(&["HSETEX", "s", "300", "FIELDS", "1", "a", "v"])
            .is_error()
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// HSTRLEN
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn test_hstrlen_basic() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "hello", "b", ""]);
    assert_eq!(c.cmds(&["HSTRLEN", "h", "a"]).as_int(), 5);
    assert_eq!(c.cmds(&["HSTRLEN", "h", "b"]).as_int(), 0);
    assert_eq!(c.cmds(&["HSTRLEN", "h", "missing"]).as_int(), 0);
    assert_eq!(c.cmds(&["HSTRLEN", "nosuch", "a"]).as_int(), 0);
}

#[test]
fn test_hstrlen_after_hexpire() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["HSET", "h", "a", "abcdef"]);
    c.cmds(&["HEXPIRE", "h", "300", "FIELDS", "1", "a"]);
    // HSTRLEN should still see the field (TTL hasn't elapsed)
    assert_eq!(c.cmds(&["HSTRLEN", "h", "a"]).as_int(), 6);
}

#[test]
fn test_hstrlen_wrongtype() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    c.cmds(&["SET", "s", "string"]);
    assert!(c.cmds(&["HSTRLEN", "s", "f"]).is_error());
}

/// A hash gives its fields back in the order they were first set, as a Redis
/// hash small enough for a listpack does: clients rely on it (BullMQ's
/// paginate tests). Setting a field again does not move it; deleting one
/// leaves the others in order; one set afterwards goes to the end.
#[test]
fn test_hash_fields_keep_insertion_order() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let names = ["j", "a", "h", "b", "i", "c", "g", "d", "f", "e"];
    for name in names {
        c.cmds(&["HSET", "ordered", name, &format!("v-{name}")]);
    }
    let strs = |v: &RespValue| -> Vec<String> {
        v.as_array()
            .iter()
            .map(|x| x.as_str().to_string())
            .collect()
    };
    assert_eq!(strs(&c.cmds(&["HKEYS", "ordered"])), names);
    let values: Vec<String> = names.iter().map(|n| format!("v-{n}")).collect();
    assert_eq!(strs(&c.cmds(&["HVALS", "ordered"])), values);
    let all = strs(&c.cmds(&["HGETALL", "ordered"]));
    let fields: Vec<&str> = all.iter().step_by(2).map(String::as_str).collect();
    assert_eq!(fields, names);
    let scan = c.cmds(&["HSCAN", "ordered", "0"]);
    let scanned = strs(&scan.as_array()[1]);
    let fields: Vec<&str> = scanned.iter().step_by(2).map(String::as_str).collect();
    assert_eq!(fields, names);

    c.cmds(&["HSET", "ordered", "h", "again"]);
    c.cmds(&["HDEL", "ordered", "b", "g"]);
    c.cmds(&["HSET", "ordered", "z", "last"]);
    assert_eq!(
        strs(&c.cmds(&["HKEYS", "ordered"])),
        ["j", "a", "h", "i", "c", "d", "f", "e", "z"]
    );

    // The order survives a save and a reload of the key.
    let dumped = c.cmd(&[b"DUMP", b"ordered"]);
    let RespValue::Bulk(payload) = dumped else {
        panic!("DUMP: {dumped:?}");
    };
    c.cmd(&[b"RESTORE", b"restored", b"0", &payload]);
    assert_eq!(
        strs(&c.cmds(&["HKEYS", "restored"])),
        ["j", "a", "h", "i", "c", "d", "f", "e", "z"]
    );
}

// ── Vector element types ──────────────────────────────────────────────────────

/// `values` as little-endian elements of `ty`. The test values are exactly
/// representable in every type, so half precision needs no rounding here.
fn pack_as(ty: &str, values: &[f32]) -> Vec<u8> {
    let half = |v: f32| -> u16 {
        if v == 0.0 {
            return 0;
        }
        let bits = v.to_bits();
        let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
        (((bits >> 16) & 0x8000) | ((exponent as u32) << 10) | ((bits >> 13) & 0x3ff)) as u16
    };
    values
        .iter()
        .flat_map(|v| match ty {
            "FLOAT32" => v.to_le_bytes().to_vec(),
            "FLOAT64" => f64::from(*v).to_le_bytes().to_vec(),
            "FLOAT16" => half(*v).to_le_bytes().to_vec(),
            "BFLOAT16" => ((v.to_bits() >> 16) as u16).to_le_bytes().to_vec(),
            other => panic!("no packing for {other}"),
        })
        .collect()
}

/// FLOAT64, FLOAT16 and BFLOAT16 vector fields, as Redis has them: the blobs
/// in the hash, and the query blob, are elements of the field's type. The
/// distances are what Redis 8.10.2 returns for the same data.
#[test]
fn test_vector_types_other_than_float32_on_hash() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for ty in ["FLOAT64", "FLOAT16", "BFLOAT16"] {
        for algo in ["FLAT", "HNSW"] {
            let index = format!("idx_{ty}_{algo}");
            let prefix = format!("{ty}_{algo}:");
            let created = c.cmds(&[
                "FT.CREATE",
                &index,
                "ON",
                "HASH",
                "PREFIX",
                "1",
                &prefix,
                "SCHEMA",
                "v",
                "VECTOR",
                algo,
                "6",
                "TYPE",
                ty,
                "DIM",
                "2",
                "DISTANCE_METRIC",
                "L2",
            ]);
            assert!(created.is_ok(), "{index}: {created:?}");

            let key = |k: &str| format!("{prefix}{k}");
            c.cmd(&[
                b"HSET",
                key("a").as_bytes(),
                b"v",
                &pack_as(ty, &[0.0, 0.0]),
            ]);
            c.cmd(&[
                b"HSET",
                key("b").as_bytes(),
                b"v",
                &pack_as(ty, &[3.0, 4.0]),
            ]);
            // A FLOAT32 blob is the wrong size for every one of these types.
            c.cmd(&[
                b"HSET",
                key("bad").as_bytes(),
                b"v",
                &pack_f32(&[1.0, 1.0, 1.0]),
            ]);

            let r = c.cmd(&[
                b"FT.SEARCH",
                index.as_bytes(),
                b"*=>[KNN 3 @v $q AS d]",
                b"PARAMS",
                b"2",
                b"q",
                &pack_as(ty, &[3.0, 3.5]),
                b"SORTBY",
                b"d",
                b"RETURN",
                b"1",
                b"d",
                b"DIALECT",
                b"2",
            ]);
            let arr = r.as_array();
            assert_eq!(arr.first().map(|v| v.as_int()), Some(2), "{index}: {r:?}");
            assert_eq!(arr[1].as_str(), key("b"), "{index}");
            assert_eq!(parse_score(&arr[2].as_array()[1]), 0.25, "{index}");
            assert_eq!(arr[3].as_str(), key("a"), "{index}");
            assert_eq!(parse_score(&arr[4].as_array()[1]), 21.25, "{index}");

            let r = c.cmd(&[
                b"FT.SEARCH",
                index.as_bytes(),
                b"@v:[VECTOR_RANGE 1 $q]",
                b"PARAMS",
                b"2",
                b"q",
                &pack_as(ty, &[3.0, 4.0]),
                b"NOCONTENT",
                b"DIALECT",
                b"2",
            ]);
            assert_eq!(r.as_array().len(), 2, "{index}: {r:?}");
            assert_eq!(r.as_array()[1].as_str(), key("b"), "{index}");

            // A query blob of the wrong size is refused, with its size.
            let r = c.cmd(&[
                b"FT.SEARCH",
                index.as_bytes(),
                b"*=>[KNN 1 @v $q AS d]",
                b"PARAMS",
                b"2",
                b"q",
                &pack_f32(&[3.0, 4.0, 5.0]),
                b"DIALECT",
                b"2",
            ]);
            let want = if ty == "FLOAT64" { 16 } else { 4 };
            assert!(
                r.is_error()
                    && format!("{r:?}").contains(&format!(
                        "query vector blob size (12) does not match index's expected size ({want})"
                    )),
                "{index}: {r:?}"
            );

            let info = c.cmds(&["FT.INFO", &index]);
            let info = format!("{info:?}");
            assert!(
                info.contains(&format!("{:?}", ty.as_bytes())),
                "{index}: FT.INFO must report data_type {ty}: {info}"
            );
        }
    }
}

/// A FLOAT64 vector field of a JSON index: the document holds a number array
/// and the query blob is FLOAT64.
#[test]
fn test_vector_type_float64_on_json() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    let created = c.cmds(&[
        "FT.CREATE",
        "j",
        "ON",
        "JSON",
        "PREFIX",
        "1",
        "j:",
        "SCHEMA",
        "$.v",
        "AS",
        "v",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT64",
        "DIM",
        "2",
        "DISTANCE_METRIC",
        "L2",
    ]);
    assert!(created.is_ok(), "{created:?}");
    c.cmds(&["JSON.SET", "j:a", "$", r#"{"v":[0,0]}"#]);
    c.cmds(&["JSON.SET", "j:b", "$", r#"{"v":[3,4]}"#]);

    let r = c.cmd(&[
        b"FT.SEARCH",
        b"j",
        b"*=>[KNN 1 @v $q AS d]",
        b"PARAMS",
        b"2",
        b"q",
        &pack_as("FLOAT64", &[3.0, 3.5]),
        b"RETURN",
        b"1",
        b"d",
        b"DIALECT",
        b"2",
    ]);
    let arr = r.as_array();
    assert_eq!(arr.first().map(|v| v.as_int()), Some(1), "{r:?}");
    assert_eq!(arr[1].as_str(), "j:b");
    assert_eq!(parse_score(&arr[2].as_array()[1]), 0.25);
}

/// A type Redis does not know is refused at FT.CREATE, with the reply Redis
/// 8.2.10 gives (Redis 8.10 puts `SEARCH_PARSE_ARGS` in front of it).
#[test]
fn test_vector_type_unknown_is_refused() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);

    for algo in ["FLAT", "HNSW"] {
        let index = format!("x_{algo}");
        let r = c.cmds(&[
            "FT.CREATE",
            &index,
            "SCHEMA",
            "v",
            "VECTOR",
            algo,
            "6",
            "TYPE",
            "FLOAT8",
            "DIM",
            "2",
            "DISTANCE_METRIC",
            "L2",
        ]);
        let want =
            format!("Bad arguments for vector similarity {algo} index `TYPE`: Unknown argument");
        assert!(
            matches!(&r, RespValue::Error(e) if *e == want),
            "{algo}: {r:?}"
        );
    }
}

// ── #162: BM25 statistics, FT.DROPINDEX DD, KNN in FT.AGGREGATE ───────────────

fn score_of(reply: &RespValue) -> String {
    reply.as_array()[2].as_str().to_string()
}

/// What a document scores for a word does not change when other documents
/// come and go: the BM25 statistics count what is there. They only grew,
/// and a score fell a hundredfold after 200 documents were added and
/// deleted (#162).
#[test]
fn test_bm25_statistics_follow_updates_and_deletes() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert!(
        !c.cmds(&[
            "FT.CREATE",
            "docs",
            "PREFIX",
            "1",
            "doc:",
            "SCHEMA",
            "body",
            "TEXT"
        ])
        .is_error()
    );
    c.cmds(&["HSET", "doc:keep", "body", "rare word here"]);
    c.cmds(&["HSET", "doc:other", "body", "common filler text"]);
    let before = score_of(&c.cmds(&["FT.SEARCH", "docs", "rare", "WITHSCORES", "NOCONTENT"]));
    for i in 0..200 {
        c.cmds(&[
            "HSET",
            &format!("doc:{i}"),
            "body",
            "rare common filler text",
        ]);
    }
    for i in 0..200 {
        c.cmds(&["DEL", &format!("doc:{i}")]);
    }
    // Written again, with the same words: counted once.
    for _ in 0..50 {
        c.cmds(&["HSET", "doc:other", "body", "common filler text"]);
    }
    let after = score_of(&c.cmds(&["FT.SEARCH", "docs", "rare", "WITHSCORES", "NOCONTENT"]));
    assert_eq!(before, after);

    // A field written again no longer matches what it held.
    c.cmds(&["HSET", "doc:keep", "body", "another thing"]);
    let found = c.cmds(&["FT.SEARCH", "docs", "rare", "NOCONTENT"]);
    assert_eq!(found.as_array()[0].as_int(), 0, "{found:?}");
    let found = c.cmds(&["FT.SEARCH", "docs", "another", "NOCONTENT"]);
    assert_eq!(found.as_array()[0].as_int(), 1, "{found:?}");
}

/// `FT.DROPINDEX index DD` deletes the documents the index covered; they
/// were kept (#162).
#[test]
fn test_dropindex_dd_deletes_the_documents() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert!(
        !c.cmds(&[
            "FT.CREATE",
            "idx",
            "PREFIX",
            "1",
            "item:",
            "SCHEMA",
            "name",
            "TEXT"
        ])
        .is_error()
    );
    c.cmds(&["HSET", "item:1", "name", "a"]);
    c.cmds(&["HSET", "item:2", "name", "b"]);
    c.cmds(&["SET", "item:3", "a string, not a document"]);
    c.cmds(&["HSET", "other:1", "name", "c"]);
    assert!(c.cmds(&["FT.DROPINDEX", "idx", "BOGUS"]).is_error());
    assert!(matches!(
        c.cmds(&["FT.DROPINDEX", "idx", "DD"]),
        RespValue::SimpleStr(_)
    ));
    assert_eq!(c.cmds(&["EXISTS", "item:1", "item:2"]).as_int(), 0);
    assert_eq!(c.cmds(&["EXISTS", "item:3", "other:1"]).as_int(), 2);
    assert!(c.cmds(&["FT.INFO", "idx"]).is_error());
}

/// A KNN clause in `FT.AGGREGATE` keeps the nearest `k` of what the filter
/// left, with the distance to group, sort or load by; it was dropped, and
/// every document went on (#162).
#[test]
fn test_aggregate_with_knn_keeps_the_nearest() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    let r = c.cmds(&[
        "FT.CREATE",
        "p",
        "PREFIX",
        "1",
        "p:",
        "SCHEMA",
        "name",
        "TEXT",
        "cat",
        "TAG",
        "v",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "2",
        "DISTANCE_METRIC",
        "L2",
    ]);
    assert!(!r.is_error(), "{r:?}");
    for (key, name, cat, v) in [
        ("p:1", "near", "a", [1.0f32, 0.0]),
        ("p:2", "far", "a", [9.0, 9.0]),
        ("p:3", "nearest", "b", [0.5, 0.0]),
    ] {
        let bytes = pack_f32(&v);
        c.cmd(&[
            b"HSET",
            key.as_bytes(),
            b"name",
            name.as_bytes(),
            b"cat",
            cat.as_bytes(),
            b"v",
            &bytes,
        ]);
    }
    let q = pack_f32(&[0.0, 0.0]);
    let r = c.cmd(&[
        b"FT.AGGREGATE",
        b"p",
        b"*=>[KNN 1 @v $q AS d]",
        b"PARAMS",
        b"2",
        b"q",
        &q,
        b"LOAD",
        b"2",
        b"@name",
        b"@d",
        b"DIALECT",
        b"2",
    ]);
    let rows = r.as_array();
    assert_eq!(rows.len(), 2, "{r:?}");
    let row = rows[1].as_array();
    let field = |name: &str| {
        row.chunks(2)
            .find(|p| p[0].as_str() == name)
            .map(|p| p[1].as_str().to_string())
    };
    assert_eq!(field("name").as_deref(), Some("nearest"), "{r:?}");
    assert!(field("d").is_some(), "{r:?}");

    // With a filter: the nearest of those it left.
    let r = c.cmd(&[
        b"FT.AGGREGATE",
        b"p",
        b"@cat:{a}=>[KNN 1 @v $q AS d]",
        b"PARAMS",
        b"2",
        b"q",
        &q,
        b"LOAD",
        b"1",
        b"@name",
        b"DIALECT",
        b"2",
    ]);
    let rows = r.as_array();
    assert_eq!(rows.len(), 2, "{r:?}");
    // The distance first, as in Redis, then what LOAD names.
    let row = rows[1].as_array();
    assert_eq!(row[0].as_str(), "d", "{r:?}");
    assert_eq!(row[2].as_str(), "name", "{r:?}");
    assert_eq!(row[3].as_str(), "near", "{r:?}");
}

// ── A document that leaves its key leaves its indexes (#619) ────────────────

/// The keys of an `FT.SEARCH … NOCONTENT` reply, sorted.
fn found(reply: &RespValue) -> Vec<String> {
    let mut keys: Vec<String> = reply.as_array()[1..]
        .iter()
        .map(|key| key.as_str().to_string())
        .collect();
    keys.sort();
    keys
}

/// A server with three indexes over `doc:`: one of vectors alone and one of
/// words, `ON HASH`, and one of vectors and words `ON JSON`.
fn server_with_indexes_over_doc() -> Conn {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    for create in [
        "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 DIM 2 \
         DISTANCE_METRIC L2",
        "FT.CREATE words ON HASH PREFIX 1 doc: SCHEMA title TEXT kind TAG",
        "FT.CREATE json ON JSON PREFIX 1 doc: SCHEMA $.title AS title TEXT $.vec AS vec VECTOR \
         FLAT 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2",
    ] {
        let create: Vec<&str> = create.split_whitespace().collect();
        assert!(c.cmds(&create).is_ok(), "{create:?}");
    }
    c
}

/// The documents of `doc:` each index finds: the hash indexes by a KNN, by
/// a word and by a tag, the JSON index by a KNN and by a word.
fn indexed(c: &mut Conn) -> [Vec<String>; 5] {
    let query = pack_f32(&[0.0, 0.0]);
    let mut nearest = |index: &str| {
        found(&c.cmd(&[
            b"FT.SEARCH",
            index.as_bytes(),
            b"*=>[KNN 10 @vec $q]",
            b"PARAMS",
            b"2",
            b"q",
            &query,
            b"NOCONTENT",
            b"DIALECT",
            b"2",
        ]))
    };
    let (vectors, json_vectors) = (nearest("vectors"), nearest("json"));
    [
        vectors,
        found(&c.cmds(&["FT.SEARCH", "words", "hello", "NOCONTENT"])),
        found(&c.cmds(&["FT.SEARCH", "words", "@kind:{book}", "NOCONTENT"])),
        json_vectors,
        found(&c.cmds(&["FT.SEARCH", "json", "hello", "NOCONTENT"])),
    ]
}

/// Put a hash document under `key`, over whatever is there.
fn hash_document(c: &mut Conn, key: &str) {
    c.cmds(&["DEL", key]);
    let vec = pack_f32(&[1.0, 1.0]);
    let wrote = c.cmd(&[
        b"HSET",
        key.as_bytes(),
        b"vec",
        &vec,
        b"title",
        b"hello",
        b"kind",
        b"book",
    ]);
    assert_eq!(wrote.as_int(), 3);
}

/// Put a JSON document under `key`, over whatever is there.
fn json_document(c: &mut Conn, key: &str) {
    c.cmds(&["DEL", key]);
    assert!(
        c.cmds(&["JSON.SET", key, "$", r#"{"title":"hello","vec":[1,1]}"#])
            .is_ok()
    );
}

/// What the commands below read from: a string, a list, a set, a sorted
/// set, a set of places, and a JSON document outside the indexes.
fn sources(c: &mut Conn) {
    c.cmds(&["SET", "str", "abc"]);
    c.cmds(&["RPUSH", "list", "3", "1", "2"]);
    c.cmds(&["SADD", "set", "a", "b"]);
    c.cmds(&["ZADD", "zset", "1", "a", "2", "b"]);
    c.cmds(&["GEOADD", "geo", "13.361389", "38.115556", "Palermo"]);
    c.cmds(&["JSON.SET", "other", "$", r#"{"title":"hello","vec":[1,1]}"#]);
}

/// Every command that can put a value of another kind over a document, or
/// delete it: each with a reply that is not an error, so that a case here
/// cannot pass by having done nothing.
const WRITES_OVER_A_DOCUMENT: &[&str] = &[
    "SET doc:1 x",
    "SET doc:1 x EX 100",
    "SETEX doc:1 100 x",
    "PSETEX doc:1 100000 x",
    "MSET doc:1 x other:2 y",
    "MSETEX 1 doc:1 x EX 100",
    "BITOP NOT doc:1 str",
    "SORT list STORE doc:1",
    "SORT nothing STORE doc:1",
    "SUNIONSTORE doc:1 set",
    "SUNIONSTORE doc:1 nothing",
    "SINTERSTORE doc:1 set",
    "SDIFFSTORE doc:1 set",
    "ZUNIONSTORE doc:1 1 zset",
    "ZUNIONSTORE doc:1 1 nothing",
    "ZINTERSTORE doc:1 1 zset",
    "ZDIFFSTORE doc:1 1 zset",
    "ZRANGESTORE doc:1 zset 0 -1",
    "ZRANGESTORE doc:1 nothing 0 -1",
    "GEOSEARCHSTORE doc:1 geo FROMLONLAT 15 37 BYRADIUS 200 km",
    "GEOSEARCHSTORE doc:1 nothing FROMLONLAT 15 37 BYRADIUS 200 km",
    "GEORADIUS geo 15 37 200 km STORE doc:1",
    "GEORADIUS geo 15 37 200 km STOREDIST doc:1",
    "RENAME str doc:1",
    "COPY str doc:1 REPLACE",
    "DEL doc:1",
    "UNLINK doc:1",
    "RENAME doc:1 elsewhere",
    "MOVE doc:1 1",
];

/// A command that puts a string, a list, a set or a sorted set over a hash,
/// or deletes it, takes the document out of every index: of vectors, of
/// words, of tags. A KNN went on returning the key after `SETEX`, `MSET`,
/// `BITOP`, and every command that stores a result (#619).
#[test]
fn a_hash_written_over_by_any_command_leaves_its_indexes() {
    let mut c = server_with_indexes_over_doc();
    let gone: [Vec<String>; 5] = Default::default();
    for command in WRITES_OVER_A_DOCUMENT {
        sources(&mut c);
        hash_document(&mut c, "doc:1");
        let [vectors, words, tags, ..] = indexed(&mut c);
        assert_eq!(
            [vectors, words, tags],
            [["doc:1"], ["doc:1"], ["doc:1"]],
            "before {command}"
        );
        let args: Vec<&str> = command.split_whitespace().collect();
        let reply = c.cmds(&args);
        assert!(!reply.is_error(), "{command}: {reply:?}");
        assert_eq!(indexed(&mut c), gone, "after {command}");
        c.cmds(&["SELECT", "1"]);
        c.cmds(&["DEL", "doc:1"]);
        c.cmds(&["SELECT", "0"]);
    }
}

/// The same of a JSON document.
#[test]
fn a_json_document_written_over_by_any_command_leaves_its_indexes() {
    let mut c = server_with_indexes_over_doc();
    let gone: [Vec<String>; 5] = Default::default();
    for command in WRITES_OVER_A_DOCUMENT {
        sources(&mut c);
        json_document(&mut c, "doc:1");
        let [.., vectors, words] = indexed(&mut c);
        assert_eq!([vectors, words], [["doc:1"], ["doc:1"]], "before {command}");
        let args: Vec<&str> = command.split_whitespace().collect();
        let reply = c.cmds(&args);
        assert!(!reply.is_error(), "{command}: {reply:?}");
        assert_eq!(indexed(&mut c), gone, "after {command}");
        c.cmds(&["SELECT", "1"]);
        c.cmds(&["DEL", "doc:1"]);
        c.cmds(&["SELECT", "0"]);
    }
}

/// A document of one kind put over one of the other leaves the indexes of
/// the kind it was, and is in those of the kind it is.
#[test]
fn a_document_written_over_by_one_of_another_kind_changes_indexes() {
    let mut c = server_with_indexes_over_doc();
    sources(&mut c);
    hash_document(&mut c, "doc:1");
    assert_eq!(c.cmds(&["COPY", "other", "doc:1", "REPLACE"]).as_int(), 1);
    let [vectors, words, tags, json_vectors, json_words] = indexed(&mut c);
    assert!(vectors.is_empty() && words.is_empty() && tags.is_empty());
    assert_eq!([json_vectors, json_words], [["doc:1"], ["doc:1"]]);

    hash_document(&mut c, "doc:2");
    assert!(c.cmds(&["RENAME", "doc:2", "doc:1"]).is_ok());
    let [vectors, words, tags, json_vectors, json_words] = indexed(&mut c);
    assert_eq!([vectors, words, tags], [["doc:1"], ["doc:1"], ["doc:1"]]);
    assert!(json_vectors.is_empty() && json_words.is_empty());
}

/// A command that takes a document out of its key and puts one back, or
/// that leaves it where it is, leaves it in its indexes.
#[test]
fn a_document_that_stays_under_its_key_stays_in_its_indexes() {
    let mut c = server_with_indexes_over_doc();
    sources(&mut c);
    let there = [vec!["doc:1".to_string()], vec!["doc:1".to_string()]];
    let payload = {
        hash_document(&mut c, "doc:1");
        match c.cmds(&["DUMP", "doc:1"]) {
            RespValue::Bulk(payload) => payload,
            other => panic!("DUMP: {other:?}"),
        }
    };
    let steps: &[&[&[u8]]] = &[
        &[b"HSET", b"doc:1", b"more", b"fields"],
        &[b"HDEL", b"doc:1", b"kind"],
        &[b"EXPIRE", b"doc:1", b"1000"],
        &[b"PERSIST", b"doc:1"],
        &[b"RESTORE", b"doc:1", b"0", &payload, b"REPLACE"],
        &[b"COPY", b"doc:1", b"doc:1", b"REPLACE"],
        &[b"SET", b"doc:1", b"x", b"NX"],
        &[b"SETNX", b"doc:1", b"x"],
        &[b"MSETNX", b"doc:1", b"x"],
        &[b"SUNIONSTORE", b"elsewhere", b"set"],
        &[b"MOVE", b"doc:1", b"0"],
    ];
    for step in steps {
        hash_document(&mut c, "doc:1");
        c.cmd(step);
        let [vectors, words, ..] = indexed(&mut c);
        assert_eq!(
            [vectors, words],
            there,
            "after {}",
            String::from_utf8_lossy(&step.concat())
        );
    }

    // To a database that has the key already: it stays where it was.
    hash_document(&mut c, "doc:1");
    c.cmds(&["SELECT", "1"]);
    c.cmds(&["SET", "doc:1", "taken"]);
    c.cmds(&["SELECT", "0"]);
    assert_eq!(c.cmds(&["MOVE", "doc:1", "1"]).as_int(), 0);
    let [vectors, words, ..] = indexed(&mut c);
    assert_eq!([vectors, words], there, "after a MOVE that moved nothing");

    // Out and back in one transaction.
    hash_document(&mut c, "doc:1");
    c.cmds(&["MULTI"]);
    c.cmds(&["RENAME", "doc:1", "away"]);
    c.cmds(&["RENAME", "away", "doc:1"]);
    assert_eq!(c.cmds(&["EXEC"]).as_array().len(), 2);
    let [vectors, words, ..] = indexed(&mut c);
    assert_eq!([vectors, words], there, "after a transaction");

    // Deleted and written again, as a document and then as a string.
    c.cmds(&["MULTI"]);
    c.cmds(&["DEL", "doc:1"]);
    c.cmds(&["HSET", "doc:1", "title", "hello"]);
    c.cmds(&["EXEC"]);
    assert_eq!(indexed(&mut c)[1], ["doc:1"]);
    c.cmds(&["MULTI"]);
    c.cmds(&["DEL", "doc:1"]);
    c.cmds(&["SETEX", "doc:1", "100", "x"]);
    c.cmds(&["EXEC"]);
    assert!(indexed(&mut c)[1].is_empty());
}

#[test]
fn a_document_written_over_leaves_an_index_made_after_the_others_were_dropped() {
    let mut c = server_with_indexes_over_doc();
    for index in ["vectors", "words", "json"] {
        assert!(c.cmds(&["FT.DROPINDEX", index]).is_ok(), "{index}");
    }
    // No index is left: a document written over has none to leave.
    hash_document(&mut c, "doc:1");
    assert!(c.cmds(&["SETEX", "doc:1", "100", "x"]).is_ok());

    let create = "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 \
                  DIM 2 DISTANCE_METRIC L2";
    let create: Vec<&str> = create.split_whitespace().collect();
    assert!(c.cmds(&create).is_ok());
    let query = pack_f32(&[0.0, 0.0]);
    let nearest = |c: &mut Conn| {
        found(&c.cmd(&[
            b"FT.SEARCH",
            b"vectors",
            b"*=>[KNN 10 @vec $q]",
            b"PARAMS",
            b"2",
            b"q",
            &query,
            b"NOCONTENT",
            b"DIALECT",
            b"2",
        ]))
    };
    assert!(nearest(&mut c).is_empty());
    hash_document(&mut c, "doc:1");
    assert_eq!(nearest(&mut c), ["doc:1"]);
    assert!(c.cmds(&["SETEX", "doc:1", "100", "x"]).is_ok());
    assert!(nearest(&mut c).is_empty(), "the index still holds doc:1");
}

/// Wait for every index to have let go of every document: at once for a
/// command that deletes, within a sweep for a time to live.
fn wait_until_none_is_indexed(c: &mut Conn, after: &str) {
    let gone: [Vec<String>; 5] = Default::default();
    let give_up = std::time::Instant::now() + Duration::from_secs(10);
    while indexed(c) != gone {
        assert!(
            std::time::Instant::now() < give_up,
            "after {after}: {:?}",
            indexed(c)
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// A document leaves its indexes too when its time to live ends, when its
/// last field goes, and when its database is swapped for another: none of
/// these says so itself any more, the store does.
#[test]
fn a_document_that_expires_or_is_emptied_leaves_its_indexes() {
    let mut c = server_with_indexes_over_doc();
    for command in [
        "PEXPIRE doc:1 1",
        "EXPIRE doc:1 -1",
        "PEXPIREAT doc:1 1",
        "SET doc:1 x PXAT 1",
        "HDEL doc:1 vec title kind",
        "HPEXPIRE doc:1 1 FIELDS 3 vec title kind",
        "HGETDEL doc:1 FIELDS 3 vec title kind",
        "SWAPDB 0 1",
    ] {
        hash_document(&mut c, "doc:1");
        let [vectors, words, tags, ..] = indexed(&mut c);
        assert_eq!(
            [vectors, words, tags],
            [["doc:1"], ["doc:1"], ["doc:1"]],
            "before {command}"
        );
        let args: Vec<&str> = command.split_whitespace().collect();
        let reply = c.cmds(&args);
        assert!(!reply.is_error(), "{command}: {reply:?}");
        wait_until_none_is_indexed(&mut c, command);
        c.cmds(&["SELECT", "1"]);
        c.cmds(&["DEL", "doc:1"]);
        c.cmds(&["SELECT", "0"]);
    }
    for command in ["PEXPIRE doc:1 1", "JSON.DEL doc:1 $", "JSON.FORGET doc:1"] {
        json_document(&mut c, "doc:1");
        let [.., vectors, words] = indexed(&mut c);
        assert_eq!([vectors, words], [["doc:1"], ["doc:1"]], "before {command}");
        let args: Vec<&str> = command.split_whitespace().collect();
        let reply = c.cmds(&args);
        assert!(!reply.is_error(), "{command}: {reply:?}");
        wait_until_none_is_indexed(&mut c, command);
    }
}

/// `FT.DROPINDEX … DD` deletes the index's documents: they leave the other
/// indexes that cover them.
#[test]
fn a_document_deleted_with_its_index_leaves_the_other_indexes() {
    let mut c = server_with_indexes_over_doc();
    hash_document(&mut c, "doc:1");
    assert!(c.cmds(&["FT.DROPINDEX", "words", "DD"]).is_ok());
    assert_eq!(c.cmds(&["EXISTS", "doc:1"]).as_int(), 0);
    let query = pack_f32(&[0.0, 0.0]);
    let nearest = c.cmd(&[
        b"FT.SEARCH",
        b"vectors",
        b"*=>[KNN 10 @vec $q]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"NOCONTENT",
        b"DIALECT",
        b"2",
    ]);
    assert!(found(&nearest).is_empty(), "{nearest:?}");
}

/// `FLUSHDB` and `FLUSHALL` take the indexes with the documents. An index
/// made afterwards is told of what leaves it, as one made first is.
#[test]
fn a_document_written_over_leaves_an_index_made_after_a_flush() {
    let mut c = server_with_indexes_over_doc();
    for flush in ["FLUSHDB", "FLUSHALL"] {
        hash_document(&mut c, "doc:1");
        assert!(c.cmds(&[flush]).is_ok());
        assert_eq!(c.cmds(&["FT._LIST"]).as_array().len(), 0, "{flush}");

        let create = "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE \
                      FLOAT32 DIM 2 DISTANCE_METRIC L2";
        let create: Vec<&str> = create.split_whitespace().collect();
        assert!(c.cmds(&create).is_ok());
        let query = pack_f32(&[0.0, 0.0]);
        let nearest = |c: &mut Conn| {
            found(&c.cmd(&[
                b"FT.SEARCH",
                b"vectors",
                b"*=>[KNN 10 @vec $q]",
                b"PARAMS",
                b"2",
                b"q",
                &query,
                b"NOCONTENT",
                b"DIALECT",
                b"2",
            ]))
        };
        assert!(nearest(&mut c).is_empty(), "after {flush}");
        hash_document(&mut c, "doc:1");
        assert_eq!(nearest(&mut c), ["doc:1"], "after {flush}");
        assert!(c.cmds(&["SETEX", "doc:1", "100", "x"]).is_ok());
        assert!(nearest(&mut c).is_empty(), "after {flush} and SETEX");
    }
}

/// Searches run while other clients write documents, write over them and
/// delete them. A document nothing touches is in every reply, no reply is
/// an error, and once the writers are done the indexes hold the documents
/// that are left and no others.
#[test]
fn searches_alongside_writes_over_documents_see_what_is_there() {
    const WRITERS: usize = 3;
    const KEYS: usize = 8;
    const ROUNDS: usize = 150;
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    for create in [
        "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 DIM 2 \
         DISTANCE_METRIC L2",
        "FT.CREATE words ON HASH PREFIX 1 doc: SCHEMA title TEXT kind TAG",
    ] {
        let create: Vec<&str> = create.split_whitespace().collect();
        assert!(c.cmds(&create).is_ok(), "{create:?}");
    }
    let steady: Vec<String> = (0..4).map(|i| format!("doc:steady{i}")).collect();
    for key in &steady {
        hash_document(&mut c, key);
    }

    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let searchers: Vec<_> = (0..2)
        .map(|_| {
            let (done, steady) = (std::sync::Arc::clone(&done), steady.clone());
            thread::spawn(move || {
                let mut c = Conn::connect(port);
                let query = pack_f32(&[0.0, 0.0]);
                let mut searches = 0usize;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let nearest = c.cmd(&[
                        b"FT.SEARCH",
                        b"vectors",
                        b"*=>[KNN 100 @vec $q]",
                        b"PARAMS",
                        b"2",
                        b"q",
                        &query,
                        b"NOCONTENT",
                        b"LIMIT",
                        b"0",
                        b"100",
                        b"DIALECT",
                        b"2",
                    ]);
                    let worded = c.cmds(&[
                        "FT.SEARCH",
                        "words",
                        "hello",
                        "NOCONTENT",
                        "LIMIT",
                        "0",
                        "100",
                    ]);
                    let tagged = c.cmds(&[
                        "FT.SEARCH",
                        "words",
                        "@kind:{book}",
                        "NOCONTENT",
                        "LIMIT",
                        "0",
                        "100",
                    ]);
                    for reply in [&nearest, &worded, &tagged] {
                        assert!(!reply.is_error(), "{reply:?}");
                        let keys = found(reply);
                        for key in &steady {
                            assert!(keys.contains(key), "{key} is not in {keys:?}");
                        }
                    }
                    searches += 1;
                }
                searches
            })
        })
        .collect();

    let writers: Vec<_> = (0..WRITERS)
        .map(|writer| {
            thread::spawn(move || {
                let mut c = Conn::connect(port);
                for round in 0..ROUNDS {
                    for key in 0..KEYS {
                        let name = format!("doc:w{writer}k{key}");
                        hash_document(&mut c, &name);
                        // The last round leaves the even keys documents.
                        if round + 1 == ROUNDS && key % 2 == 0 {
                            continue;
                        }
                        let reply = match (round + key) % 4 {
                            0 => c.cmds(&["SET", &name, "x"]),
                            1 => c.cmds(&["DEL", &name]),
                            2 => c.cmds(&["SETEX", &name, "100", "x"]),
                            _ => c.cmds(&["SUNIONSTORE", &name, "nothing"]),
                        };
                        assert!(!reply.is_error(), "{reply:?}");
                    }
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().expect("a writer");
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    for searcher in searchers {
        assert!(searcher.join().expect("a searcher") > 0);
    }

    let mut left = steady;
    for writer in 0..WRITERS {
        for key in (0..KEYS).step_by(2) {
            left.push(format!("doc:w{writer}k{key}"));
        }
    }
    left.sort();
    let query = pack_f32(&[0.0, 0.0]);
    let nearest = found(&c.cmd(&[
        b"FT.SEARCH",
        b"vectors",
        b"*=>[KNN 100 @vec $q]",
        b"PARAMS",
        b"2",
        b"q",
        &query,
        b"NOCONTENT",
        b"LIMIT",
        b"0",
        b"100",
        b"DIALECT",
        b"2",
    ]));
    assert_eq!(nearest, left, "the index of vectors");
    for query in ["hello", "@kind:{book}"] {
        let reply = c.cmds(&[
            "FT.SEARCH",
            "words",
            query,
            "NOCONTENT",
            "LIMIT",
            "0",
            "100",
        ]);
        assert_eq!(found(&reply), left, "{query}");
    }
}

/// `FT.INFO`'s `num_docs` of the three indexes of
/// [`server_with_indexes_over_doc`]: the vectors, the words, the JSON one.
fn num_docs(c: &mut Conn) -> [i64; 3] {
    ["vectors", "words", "json"].map(|index| {
        let info = c.cmds(&["FT.INFO", index]);
        let info = info.as_array();
        let at = info
            .iter()
            .position(|item| matches!(item, RespValue::Bulk(name) if name == b"num_docs"))
            .unwrap_or_else(|| panic!("no num_docs for {index}: {info:?}"));
        info[at + 1].as_int()
    })
}

/// `num_docs` is read off the documents each index holds, an index of
/// vectors alone too, not counted by a walk of the database (#590): it
/// follows every way a document comes under a key of the index or leaves
/// it.
#[test]
fn num_docs_follows_the_documents_of_each_index() {
    let mut c = server_with_indexes_over_doc();
    assert_eq!(num_docs(&mut c), [0, 0, 0]);
    hash_document(&mut c, "doc:1");
    hash_document(&mut c, "doc:2");
    json_document(&mut c, "doc:3");
    hash_document(&mut c, "other:1");
    let step = |c: &mut Conn, commands: &[&str], docs: [i64; 3]| {
        for command in commands {
            let args: Vec<&str> = command.split_whitespace().collect();
            let reply = c.cmds(&args);
            assert!(!reply.is_error(), "{command}: {reply:?}");
        }
        // An expiry takes its key out a moment after its time.
        let give_up = std::time::Instant::now() + Duration::from_secs(10);
        while num_docs(c) != docs {
            assert!(
                std::time::Instant::now() < give_up,
                "after {commands:?}: {:?}, not {docs:?}",
                num_docs(c)
            );
            thread::sleep(Duration::from_millis(20));
        }
    };
    step(&mut c, &[], [2, 2, 1]);
    // Written again, and a field at a time: the same document.
    step(
        &mut c,
        &["HSET doc:1 title again", "HDEL doc:1 kind"],
        [2, 2, 1],
    );
    step(&mut c, &["JSON.SET doc:3 $.title \"again\""], [2, 2, 1]);
    // Written over, and deleted.
    step(&mut c, &["SET doc:2 x"], [1, 1, 1]);
    step(&mut c, &["DEL doc:2"], [1, 1, 1]);
    hash_document(&mut c, "doc:2");
    step(&mut c, &[], [2, 2, 1]);
    step(&mut c, &["UNLINK doc:2 doc:3"], [1, 1, 0]);
    json_document(&mut c, "doc:3");
    step(&mut c, &[], [1, 1, 1]);
    // Renamed out of the index's keys and back, and over another kind.
    step(&mut c, &["RENAME doc:1 away:1"], [0, 0, 1]);
    step(&mut c, &["RENAME away:1 doc:1"], [1, 1, 1]);
    step(&mut c, &["RENAME other:1 doc:3"], [2, 2, 0]);
    step(
        &mut c,
        &["COPY doc:3 doc:4", "COPY doc:3 other:2"],
        [3, 3, 0],
    );
    // To another database, whose keys the indexes do not cover, and back.
    step(&mut c, &["MOVE doc:4 1"], [2, 2, 0]);
    step(&mut c, &["SELECT 1", "MOVE doc:4 0", "SELECT 0"], [3, 3, 0]);
    // The index of vectors alone is given a field that needs ids: it
    // goes on counting the documents it had.
    step(
        &mut c,
        &["FT.ALTER vectors SKIPINITIALSCAN SCHEMA ADD title TEXT"],
        [3, 3, 0],
    );
    // A time to live that ends, of the key and of every field of it.
    step(&mut c, &["PEXPIRE doc:4 1"], [2, 2, 0]);
    step(
        &mut c,
        &["HPEXPIRE doc:3 1 FIELDS 3 vec title kind"],
        [1, 1, 0],
    );
    json_document(&mut c, "doc:5");
    step(&mut c, &["PEXPIRE doc:5 1"], [1, 1, 0]);
    json_document(&mut c, "doc:5");
    step(&mut c, &["JSON.DEL doc:5 $"], [1, 1, 0]);
    // The databases swapped: the indexes hold what theirs holds now.
    step(&mut c, &["SWAPDB 0 1"], [0, 0, 0]);
    hash_document(&mut c, "doc:6");
    step(&mut c, &["SWAPDB 0 1"], [1, 1, 0]);
    step(&mut c, &["SWAPDB 0 1"], [1, 1, 0]);
    // An index made over documents that are there counts them.
    json_document(&mut c, "doc:7");
    for index in ["vectors", "json"] {
        assert!(c.cmds(&["FT.DROPINDEX", index]).is_ok());
    }
    step(
        &mut c,
        &[
            "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 DIM 2 \
             DISTANCE_METRIC L2",
            "FT.CREATE json ON JSON PREFIX 1 doc: SCHEMA $.vec AS vec VECTOR FLAT 6 TYPE FLOAT32 \
             DIM 2 DISTANCE_METRIC L2",
        ],
        [1, 1, 1],
    );
    // A flush takes the indexes with the documents: made again, they hold
    // the documents written since.
    assert!(c.cmds(&["FLUSHDB"]).is_ok());
    hash_document(&mut c, "doc:8");
    step(
        &mut c,
        &[
            "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 DIM 2 \
             DISTANCE_METRIC L2",
            "FT.CREATE words ON HASH PREFIX 1 doc: SCHEMA title TEXT kind TAG",
            "FT.CREATE json ON JSON PREFIX 1 doc: SCHEMA $.vec AS vec VECTOR FLAT 6 TYPE FLOAT32 \
             DIM 2 DISTANCE_METRIC L2",
        ],
        [1, 1, 0],
    );
    // `FLUSHALL` as well.
    assert!(c.cmds(&["FLUSHALL"]).is_ok());
    hash_document(&mut c, "doc:8");
    hash_document(&mut c, "doc:10");
    step(
        &mut c,
        &[
            "FT.CREATE vectors ON HASH PREFIX 1 doc: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 DIM 2 \
             DISTANCE_METRIC L2",
            "FT.CREATE words ON HASH PREFIX 1 doc: SCHEMA title TEXT kind TAG",
            "FT.CREATE json ON JSON PREFIX 1 doc: SCHEMA $.vec AS vec VECTOR FLAT 6 TYPE FLOAT32 \
             DIM 2 DISTANCE_METRIC L2",
        ],
        [2, 2, 0],
    );
    step(&mut c, &["DEL doc:10"], [1, 1, 0]);
    // An index told not to look at the documents that are there counts
    // those written from then on, as RediSearch does.
    for (index, schema) in [
        (
            "late",
            "vec VECTOR FLAT 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2",
        ),
        ("late-words", "title TEXT"),
    ] {
        let create =
            format!("FT.CREATE {index} ON HASH PREFIX 1 doc: SKIPINITIALSCAN SCHEMA {schema}");
        let create: Vec<&str> = create.split_whitespace().collect();
        assert!(c.cmds(&create).is_ok(), "{create:?}");
    }
    let late = |c: &mut Conn| {
        ["late", "late-words"].map(|index| {
            let info = c.cmds(&["FT.INFO", index]);
            let info = info.as_array();
            let at = info
                .iter()
                .position(|item| matches!(item, RespValue::Bulk(name) if name == b"num_docs"))
                .unwrap();
            info[at + 1].as_int()
        })
    };
    assert_eq!(late(&mut c), [0, 0]);
    hash_document(&mut c, "doc:9");
    assert_eq!(late(&mut c), [1, 1]);
    step(&mut c, &[], [2, 2, 0]);
    // A vector field added walks the documents, and the index counts each
    // one it meets.
    let alter = "FT.ALTER late SCHEMA ADD other VECTOR FLAT 6 TYPE FLOAT32 DIM 2 \
                 DISTANCE_METRIC L2";
    let alter: Vec<&str> = alter.split_whitespace().collect();
    assert!(c.cmds(&alter).is_ok(), "{alter:?}");
    assert_eq!(late(&mut c), [2, 1]);
}

/// Most of an HNSW index expires by active expiry, with no `DEL`: the graph
/// is compacted all the same (the compaction worker finds it past the
/// threshold), and a KNN finds the documents left before and after.
#[test]
fn expiry_of_most_of_an_index_compacts_its_graph() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    assert!(
        c.cmds(&[
            "FT.CREATE",
            "exp",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "e:",
            "SCHEMA",
            "v",
            "VECTOR",
            "HNSW",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "4",
            "DISTANCE_METRIC",
            "L2",
        ])
        .is_ok()
    );
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut kept: Vec<Vec<f32>> = Vec::new();
    for i in 0..3000 {
        let v: Vec<f32> = (0..4).map(|_| next()).collect();
        if i % 5 == 0 {
            let key = format!("e:keep:{i}");
            c.cmd(&[b"HSET", key.as_bytes(), b"v", &pack_f32(&v)]);
            kept.push(v);
        } else {
            let key = format!("e:tmp:{i}");
            c.cmd(&[b"HSET", key.as_bytes(), b"v", &pack_f32(&v)]);
            assert_eq!(c.cmds(&["PEXPIRE", &key, "1500"]).as_int(), 1);
        }
    }
    // Each kept document is its own nearest.
    let own_found = |c: &mut Conn, kept: &[Vec<f32>]| {
        for (n, v) in kept.iter().enumerate().step_by(30) {
            let q = pack_f32(v);
            let r = c.cmd(&[
                b"FT.SEARCH",
                b"exp",
                b"*=>[KNN 10 @v $q EF_RUNTIME 2000]",
                b"PARAMS",
                b"2",
                b"q",
                &q,
                b"NOCONTENT",
                b"DIALECT",
                b"2",
            ]);
            let arr = r.as_array();
            assert_eq!(arr[0].as_int(), 10, "{arr:?}");
            let own = format!("e:keep:{}", n * 5);
            assert!(
                arr[1..].iter().any(|k| k.as_str() == own),
                "{own} not among {arr:?}"
            );
        }
    };
    own_found(&mut c, &kept);

    let info = |c: &mut Conn| -> (i64, i64) {
        let r = c.cmds(&["FT.INFO", "exp"]);
        let arr = r.as_array();
        let field = |name: &str| -> i64 {
            let at = arr
                .iter()
                .position(|x| matches!(x, RespValue::Bulk(b) if b == name.as_bytes()))
                .unwrap_or_else(|| panic!("{name} not in FT.INFO"));
            arr[at + 1].as_str().parse().unwrap()
        };
        (field("hnsw_live_count"), field("hnsw_tombstone_count"))
    };
    // The 2,400 expire, and the graph is compacted: at most a fifth of its
    // slots are deleted ones (a compaction may begin before the last of
    // them expire, and leave those for the next). The loop ends as soon as
    // that holds; the deadline only bounds a slow machine.
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let (live, tombstones) = loop {
        let left = c.cmds(&["DBSIZE"]).as_int();
        let (live, tombstones) = info(&mut c);
        if left == 600 && live == 600 && tombstones * 5 < live + tombstones {
            break (live, tombstones);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "keys {left}, live {live}, deleted {tombstones}"
        );
        thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(live, 600);
    assert!(tombstones < 2400);
    own_found(&mut c, &kept);
    let r = c.cmd(&[
        b"FT.SEARCH",
        b"exp",
        b"*=>[KNN 10 @v $q]",
        b"PARAMS",
        b"2",
        b"q",
        &pack_f32(&kept[0]),
        b"NOCONTENT",
        b"DIALECT",
        b"2",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_int(), 10);
    assert!(arr[1..].iter().all(|k| k.as_str().starts_with("e:keep:")));
}
