#![allow(clippy::disallowed_methods)]
//! Integration tests for all TS.* (Time Series) commands.
//!
//! Each test spins up an isolated server on a random port.
//! Tests can run in parallel safely — no shared state.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

mod common;

// ── RESP client ───────────────────────────────────────────────────────────────

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        for _ in 0..100 {
            if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(100)));
                if s.write_all(b"*1\r\n$4\r\nPING\r\n").is_ok() {
                    let mut reader = BufReader::new(s.try_clone().unwrap());
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() && line.starts_with("+PONG") {
                        let _ = s.set_read_timeout(None);
                        return Conn { stream: s, reader };
                    }
                }
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("server on port {port} did not start in time");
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
                use std::io::Read;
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
    /// Whether it is this text, as a simple string or a bulk one.
    fn is_named(&self, name: impl AsRef<[u8]>) -> bool {
        match self {
            RespValue::SimpleStr(s) => s.as_bytes() == name.as_ref(),
            RespValue::Bulk(b) => b == name.as_ref(),
            _ => false,
        }
    }
    fn as_str(&self) -> &str {
        match self {
            RespValue::SimpleStr(s) => s,
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap(),
            _ => panic!("expected string, got: {:?}", self),
        }
    }
    fn as_int(&self) -> i64 {
        match self {
            RespValue::Int(n) => *n,
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap().parse().unwrap(),
            _ => panic!("expected int, got: {:?}", self),
        }
    }
    fn as_f64(&self) -> f64 {
        self.as_str().parse().unwrap()
    }
    fn as_array(&self) -> &[RespValue] {
        match self {
            RespValue::Array(v) => v,
            _ => panic!("expected array, got: {:?}", self),
        }
    }
    fn is_ok(&self) -> bool {
        matches!(self, RespValue::SimpleStr(s) if s == "OK")
    }
    fn is_error(&self) -> bool {
        matches!(self, RespValue::Error(_))
    }
    fn is_nil(&self) -> bool {
        matches!(self, RespValue::Nil)
    }
}

// ── Server fixture ────────────────────────────────────────────────────────────

/// Start a server on a port of its own and return the port. A port was free
/// when it was picked; another test process can take it before the server
/// binds, and the server (which panics on a failed bind) then does not run.
/// A client that only connected would talk to that other process's server. So
/// the start is accepted only when the server answering on the port reports
/// this process's id (these servers run on threads of the test process), and if
/// the thread ended or another process answers, the server is started again
/// on another port.
fn start_server() -> u16 {
    for _ in 0..10 {
        let port = common::free_port();
        let handle = thread::spawn(move || {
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
                enable_debug_command: kividb::config::DebugCommand::Yes,
                ..Default::default()
            };
            kividb::run_for_test(config);
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            if handle.is_finished() {
                eprintln!("the server could not take port {port}");
                break;
            }
            match common::answer(port) {
                common::Answer::Pid(pid) if pid == std::process::id() => return port,
                common::Answer::Pid(pid) => {
                    eprintln!("port {port} is answered by process {pid}, not by this one");
                    // The server started here cannot listen: let its thread end.
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !handle.is_finished() && std::time::Instant::now() < until {
                        thread::sleep(std::time::Duration::from_millis(20));
                    }
                    break;
                }
                _ => {}
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no server came up on {port}"
            );
            thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    panic!("no port could be had for the server");
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

// ── TS.CREATE ─────────────────────────────────────────────────────────────────

/// TS.CREATE basic — key created, TS.INFO returns correct metadata
#[test]
fn test_ts_create_basic() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.CREATE", "ts:basic"]).is_ok());

    let info = c.cmds(&["TS.INFO", "ts:basic"]);
    let arr = info.as_array();
    // Find totalSamples field
    let pos = arr
        .iter()
        .position(|v| v.is_named(b"totalSamples"))
        .unwrap();
    assert_eq!(arr[pos + 1].as_int(), 0);
}

/// TS.CREATE with all options
#[test]
fn test_ts_create_with_options() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&[
            "TS.CREATE",
            "ts:opts",
            "RETENTION",
            "86400000",
            "CHUNK",
            "SIZE",
            "2048",
            "DUPLICATE_POLICY",
            "LAST",
            "LABELS",
            "region",
            "us-east",
            "sensor",
            "temp"
        ])
        .is_ok()
    );

    let info = c.cmds(&["TS.INFO", "ts:opts"]);
    let arr = info.as_array();

    let ret_pos = arr
        .iter()
        .position(|v| v.is_named(b"retentionTime"))
        .unwrap();
    assert_eq!(arr[ret_pos + 1].as_int(), 86400000);

    let dup_pos = arr
        .iter()
        .position(|v| v.is_named(b"duplicatePolicy"))
        .unwrap();
    assert_eq!(arr[dup_pos + 1].as_str(), "last");
}

/// TS.CREATE on existing key returns error
#[test]
fn test_ts_create_duplicate_key() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.CREATE", "ts:dup"]).is_ok());
    assert!(c.cmds(&["TS.CREATE", "ts:dup"]).is_error());
}

/// TS.CREATE WRONGTYPE — key exists as string
#[test]
fn test_ts_create_wrongtype() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["SET", "ts:str", "hello"]);
    // SET creates a string key; TS.INFO on it should WRONGTYPE
    assert!(c.cmds(&["TS.INFO", "ts:str"]).is_error());
}

// ── TS.ALTER ─────────────────────────────────────────────────────────────────

/// TS.ALTER updates retention and duplicate policy
#[test]
fn test_ts_alter_retention_and_policy() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:alter"]);
    assert!(
        c.cmds(&[
            "TS.ALTER",
            "ts:alter",
            "RETENTION",
            "7200000",
            "DUPLICATE_POLICY",
            "MIN"
        ])
        .is_ok()
    );

    let info = c.cmds(&["TS.INFO", "ts:alter"]);
    let arr = info.as_array();
    let pos = arr
        .iter()
        .position(|v| v.is_named(b"retentionTime"))
        .unwrap();
    assert_eq!(arr[pos + 1].as_int(), 7200000);

    let dp = arr
        .iter()
        .position(|v| v.is_named(b"duplicatePolicy"))
        .unwrap();
    assert_eq!(arr[dp + 1].as_str(), "min");
}

/// TS.ALTER updates labels — old label removed from index, new one added
#[test]
fn test_ts_alter_labels() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:alter:labels", "LABELS", "env", "prod"]);

    // Query should find it
    let r = c.cmds(&["TS.QUERYINDEX", "env=prod"]);
    assert!(r.as_array().iter().any(|v| v.as_str() == "ts:alter:labels"));

    // Alter the labels
    assert!(
        c.cmds(&["TS.ALTER", "ts:alter:labels", "LABELS", "env", "staging"])
            .is_ok()
    );

    // Old label no longer matches
    let r2 = c.cmds(&["TS.QUERYINDEX", "env=prod"]);
    assert!(
        !r2.as_array()
            .iter()
            .any(|v| v.as_str() == "ts:alter:labels")
    );

    // New label matches
    let r3 = c.cmds(&["TS.QUERYINDEX", "env=staging"]);
    assert!(
        r3.as_array()
            .iter()
            .any(|v| v.as_str() == "ts:alter:labels")
    );
}

/// TS.ALTER on non-existent key
#[test]
fn test_ts_alter_missing_key() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&["TS.ALTER", "ts:nosuchkey", "RETENTION", "1000"])
            .is_error()
    );
}

// ── TS.ADD ────────────────────────────────────────────────────────────────────

/// TS.ADD basic — returns stored timestamp, TS.GET returns it
#[test]
fn test_ts_add_basic() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:add"]);
    let ts = 1000u64;
    let r = c.cmds(&["TS.ADD", "ts:add", "1000", "42.5"]);
    assert_eq!(r.as_int(), 1000);

    let g = c.cmds(&["TS.GET", "ts:add"]);
    let arr = g.as_array();
    assert_eq!(arr[0].as_int(), 1000);
    assert_eq!(arr[1].as_f64(), 42.5);
    let _ = ts;
}

/// TS.ADD auto-creates the key if it doesn't exist
#[test]
fn test_ts_add_auto_create() {
    let port = start_server();
    let mut c = Conn::connect(port);

    // Key doesn't exist yet — ADD should create it
    let r = c.cmds(&["TS.ADD", "ts:autocreate", "2000", "99.0"]);
    assert_eq!(r.as_int(), 2000);

    let g = c.cmds(&["TS.GET", "ts:autocreate"]);
    assert_eq!(g.as_array()[1].as_f64(), 99.0);
}

/// TS.ADD with * timestamp (auto current time)
#[test]
fn test_ts_add_auto_timestamp() {
    let port = start_server();
    let mut c = Conn::connect(port);

    let before = now_ms();
    let r = c.cmds(&["TS.ADD", "ts:autotime", "*", "1.0"]);
    let after = now_ms();

    let stored_ts = r.as_int() as u64;
    assert!(
        stored_ts >= before,
        "stored_ts {stored_ts} < before {before}"
    );
    assert!(stored_ts <= after, "stored_ts {stored_ts} > after {after}");
}

/// TS.ADD duplicate policy: BLOCK
#[test]
fn test_ts_add_dup_block() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dup:block", "DUPLICATE_POLICY", "BLOCK"]);
    c.cmds(&["TS.ADD", "ts:dup:block", "1000", "10.0"]);
    // Second add at same timestamp should error
    assert!(
        c.cmds(&["TS.ADD", "ts:dup:block", "1000", "20.0"])
            .is_error()
    );
}

/// TS.ADD duplicate policy: FIRST — keeps original value
#[test]
fn test_ts_add_dup_first() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dup:first", "DUPLICATE_POLICY", "FIRST"]);
    c.cmds(&["TS.ADD", "ts:dup:first", "1000", "10.0"]);
    c.cmds(&["TS.ADD", "ts:dup:first", "1000", "99.0"]); // should be ignored
    let g = c.cmds(&["TS.GET", "ts:dup:first"]);
    assert_eq!(g.as_array()[1].as_f64(), 10.0);
}

/// TS.ADD duplicate policy: LAST — keeps latest value
#[test]
fn test_ts_add_dup_last() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dup:last", "DUPLICATE_POLICY", "LAST"]);
    c.cmds(&["TS.ADD", "ts:dup:last", "1000", "10.0"]);
    c.cmds(&["TS.ADD", "ts:dup:last", "1000", "99.0"]);
    let g = c.cmds(&["TS.GET", "ts:dup:last"]);
    assert_eq!(g.as_array()[1].as_f64(), 99.0);
}

/// TS.ADD duplicate policy: MIN — keeps smaller value
#[test]
fn test_ts_add_dup_min() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dup:min", "DUPLICATE_POLICY", "MIN"]);
    c.cmds(&["TS.ADD", "ts:dup:min", "1000", "50.0"]);
    c.cmds(&["TS.ADD", "ts:dup:min", "1000", "30.0"]);
    c.cmds(&["TS.ADD", "ts:dup:min", "1000", "80.0"]);
    let g = c.cmds(&["TS.GET", "ts:dup:min"]);
    assert_eq!(g.as_array()[1].as_f64(), 30.0);
}

/// TS.ADD duplicate policy: MAX — keeps larger value
#[test]
fn test_ts_add_dup_max() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dup:max", "DUPLICATE_POLICY", "MAX"]);
    c.cmds(&["TS.ADD", "ts:dup:max", "1000", "50.0"]);
    c.cmds(&["TS.ADD", "ts:dup:max", "1000", "30.0"]);
    c.cmds(&["TS.ADD", "ts:dup:max", "1000", "80.0"]);
    let g = c.cmds(&["TS.GET", "ts:dup:max"]);
    assert_eq!(g.as_array()[1].as_f64(), 80.0);
}

/// TS.ADD duplicate policy: SUM — accumulates values
#[test]
fn test_ts_add_dup_sum() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dup:sum", "DUPLICATE_POLICY", "SUM"]);
    c.cmds(&["TS.ADD", "ts:dup:sum", "1000", "10.0"]);
    c.cmds(&["TS.ADD", "ts:dup:sum", "1000", "20.0"]);
    c.cmds(&["TS.ADD", "ts:dup:sum", "1000", "5.0"]);
    let g = c.cmds(&["TS.GET", "ts:dup:sum"]);
    assert_eq!(g.as_array()[1].as_f64(), 35.0);
}

// ── TS.MADD ───────────────────────────────────────────────────────────────────

/// TS.MADD adds to multiple series in one call
#[test]
fn test_ts_madd_basic() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:madd:a"]);
    c.cmds(&["TS.CREATE", "ts:madd:b"]);

    let r = c.cmds(&[
        "TS.MADD",
        "ts:madd:a",
        "1000",
        "1.0",
        "ts:madd:b",
        "2000",
        "2.0",
        "ts:madd:a",
        "3000",
        "3.0",
    ]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0].as_int(), 1000);
    assert_eq!(arr[1].as_int(), 2000);
    assert_eq!(arr[2].as_int(), 3000);

    // Verify via GET (returns last sample)
    let ga = c.cmds(&["TS.GET", "ts:madd:a"]);
    assert_eq!(ga.as_array()[0].as_int(), 3000);
    assert_eq!(ga.as_array()[1].as_f64(), 3.0);
}

/// TS.MADD adds to series that exist: a sample for a missing key is an error
/// for that sample, and the others are added.
#[test]
fn test_ts_madd_does_not_create_series() {
    let port = start_server();
    let mut c = Conn::connect(port);
    c.cmds(&["TS.CREATE", "ts:madd:there"]);

    let r = c.cmds(&[
        "TS.MADD",
        "ts:madd:missing",
        "100",
        "5.5",
        "ts:madd:there",
        "200",
        "6.6",
    ]);
    let replies = r.as_array();
    assert_eq!(replies.len(), 2);
    assert!(replies[0].is_error(), "{:?}", replies[0]);
    assert_eq!(replies[1].as_int(), 200);

    assert_eq!(c.cmds(&["EXISTS", "ts:madd:missing"]).as_int(), 0);
    assert_eq!(
        c.cmds(&["TS.GET", "ts:madd:there"]).as_array()[1].as_f64(),
        6.6
    );
}

// ── TS.INCRBY / TS.DECRBY ────────────────────────────────────────────────────

/// TS.INCRBY creates series, increments from 0
#[test]
fn test_ts_incrby_from_zero() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.INCRBY", "ts:inc", "5.0", "TIMESTAMP", "1000"]);
    c.cmds(&["TS.INCRBY", "ts:inc", "3.0", "TIMESTAMP", "2000"]);
    c.cmds(&["TS.INCRBY", "ts:inc", "2.0", "TIMESTAMP", "3000"]);

    let g = c.cmds(&["TS.GET", "ts:inc"]);
    // Last value should be 0 + 5 + 3 + 2 = 10
    assert_eq!(g.as_array()[1].as_f64(), 10.0);
}

/// TS.DECRBY decrements the running value
#[test]
fn test_ts_decrby() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.INCRBY", "ts:dec", "100.0", "TIMESTAMP", "1000"]);
    c.cmds(&["TS.DECRBY", "ts:dec", "30.0", "TIMESTAMP", "2000"]);
    c.cmds(&["TS.DECRBY", "ts:dec", "20.0", "TIMESTAMP", "3000"]);

    let g = c.cmds(&["TS.GET", "ts:dec"]);
    assert_eq!(g.as_array()[1].as_f64(), 50.0);
}

// ── TS.DEL ────────────────────────────────────────────────────────────────────

/// TS.DEL removes samples in range, returns count
#[test]
fn test_ts_del_range() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:del"]);
    for ts in [1000, 2000, 3000, 4000, 5000] {
        c.cmds(&["TS.ADD", "ts:del", &ts.to_string(), "1.0"]);
    }

    // Delete 2000..=4000 (3 samples)
    let r = c.cmds(&["TS.DEL", "ts:del", "2000", "4000"]);
    assert_eq!(r.as_int(), 3);

    // Range query should return only 1000 and 5000
    let range = c.cmds(&["TS.RANGE", "ts:del", "0", "9999"]);
    let arr = range.as_array();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0].as_array()[0].as_int(), 1000);
    assert_eq!(arr[1].as_array()[0].as_int(), 5000);
}

/// TS.DEL on non-existent key returns error
#[test]
fn test_ts_del_missing_key() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.DEL", "ts:nokey", "0", "9999"]).is_error());
}

// ── TS.GET ────────────────────────────────────────────────────────────────────

/// TS.GET on empty series returns empty array
#[test]
fn test_ts_get_empty_series() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:empty"]);
    let r = c.cmds(&["TS.GET", "ts:empty"]);
    assert_eq!(r.as_array().len(), 0);
}

/// TS.GET returns the latest sample even with many samples
#[test]
fn test_ts_get_returns_latest() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:getlatest"]);
    for (ts, val) in [(1000, 1.0), (2000, 2.0), (3000, 3.0), (500, 0.5)] {
        c.cmds(&["TS.ADD", "ts:getlatest", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&["TS.GET", "ts:getlatest"]);
    let arr = r.as_array();
    // 3000 is the highest timestamp
    assert_eq!(arr[0].as_int(), 3000);
    assert_eq!(arr[1].as_f64(), 3.0);
}

/// TS.GET of a key that is not there is an error, as in Redis 8.12
#[test]
fn test_ts_get_missing_key() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.GET", "ts:nokey"]).is_error());
}

// ── TS.RANGE / TS.REVRANGE ───────────────────────────────────────────────────

/// TS.RANGE returns samples in forward order
#[test]
fn test_ts_range_forward() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:range"]);
    for (ts, val) in [
        (1000, 10.0),
        (2000, 20.0),
        (3000, 30.0),
        (4000, 40.0),
        (5000, 50.0),
    ] {
        c.cmds(&["TS.ADD", "ts:range", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&["TS.RANGE", "ts:range", "2000", "4000"]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0].as_array()[0].as_int(), 2000);
    assert_eq!(arr[1].as_array()[0].as_int(), 3000);
    assert_eq!(arr[2].as_array()[0].as_int(), 4000);
}

/// TS.REVRANGE returns samples in reverse order
#[test]
fn test_ts_revrange() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:revrange"]);
    for (ts, val) in [(1000, 10.0), (2000, 20.0), (3000, 30.0)] {
        c.cmds(&["TS.ADD", "ts:revrange", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&["TS.REVRANGE", "ts:revrange", "0", "9999"]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 3);
    // Reversed: 3000, 2000, 1000
    assert_eq!(arr[0].as_array()[0].as_int(), 3000);
    assert_eq!(arr[1].as_array()[0].as_int(), 2000);
    assert_eq!(arr[2].as_array()[0].as_int(), 1000);
}

/// TS.RANGE with COUNT limits results
#[test]
fn test_ts_range_count() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:count"]);
    for ts in [1000, 2000, 3000, 4000, 5000] {
        c.cmds(&["TS.ADD", "ts:count", &ts.to_string(), "1.0"]);
    }

    let r = c.cmds(&["TS.RANGE", "ts:count", "0", "9999", "COUNT", "3"]);
    assert_eq!(r.as_array().len(), 3);
}

/// TS.RANGE with FILTER_BY_VALUE
#[test]
fn test_ts_range_filter_by_value() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:filtval"]);
    for (ts, val) in [(1000, 5.0), (2000, 15.0), (3000, 25.0), (4000, 8.0)] {
        c.cmds(&["TS.ADD", "ts:filtval", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&[
        "TS.RANGE",
        "ts:filtval",
        "0",
        "9999",
        "FILTER_BY_VALUE",
        "10",
        "20",
    ]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0].as_array()[1].as_f64(), 15.0);
}

/// TS.RANGE with AGGREGATION AVG
#[test]
fn test_ts_range_aggregation_avg() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:agg"]);
    // Two samples per 1000ms bucket
    for (ts, val) in [(100, 10.0), (200, 20.0), (1100, 30.0), (1200, 40.0)] {
        c.cmds(&["TS.ADD", "ts:agg", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&[
        "TS.RANGE",
        "ts:agg",
        "0",
        "9999",
        "AGGREGATION",
        "AVG",
        "1000",
    ]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 2);
    // Bucket 0: avg(10, 20) = 15
    assert_eq!(arr[0].as_array()[1].as_f64(), 15.0);
    // Bucket 1000: avg(30, 40) = 35
    assert_eq!(arr[1].as_array()[1].as_f64(), 35.0);
}

/// TS.RANGE with AGGREGATION SUM
#[test]
fn test_ts_range_aggregation_sum() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:agg:sum"]);
    for (ts, val) in [(100, 10.0), (200, 20.0), (1100, 5.0), (1200, 5.0)] {
        c.cmds(&["TS.ADD", "ts:agg:sum", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&[
        "TS.RANGE",
        "ts:agg:sum",
        "0",
        "9999",
        "AGGREGATION",
        "SUM",
        "1000",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_array()[1].as_f64(), 30.0);
    assert_eq!(arr[1].as_array()[1].as_f64(), 10.0);
}

/// TS.RANGE with AGGREGATION COUNT
#[test]
fn test_ts_range_aggregation_count() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:agg:count"]);
    for ts in [100, 200, 300, 1100, 1200] {
        c.cmds(&["TS.ADD", "ts:agg:count", &ts.to_string(), "1.0"]);
    }

    let r = c.cmds(&[
        "TS.RANGE",
        "ts:agg:count",
        "0",
        "9999",
        "AGGREGATION",
        "COUNT",
        "1000",
    ]);
    let arr = r.as_array();
    assert_eq!(arr[0].as_array()[1].as_f64(), 3.0); // 100, 200, 300
    assert_eq!(arr[1].as_array()[1].as_f64(), 2.0); // 1100, 1200
}

/// TS.RANGE with AGGREGATION MIN and MAX
#[test]
fn test_ts_range_aggregation_min_max() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:agg:minmax"]);
    for (ts, val) in [(100, 5.0), (200, 15.0), (300, 10.0)] {
        c.cmds(&["TS.ADD", "ts:agg:minmax", &ts.to_string(), &val.to_string()]);
    }

    let min_r = c.cmds(&[
        "TS.RANGE",
        "ts:agg:minmax",
        "0",
        "9999",
        "AGGREGATION",
        "MIN",
        "1000",
    ]);
    assert_eq!(min_r.as_array()[0].as_array()[1].as_f64(), 5.0);

    let max_r = c.cmds(&[
        "TS.RANGE",
        "ts:agg:minmax",
        "0",
        "9999",
        "AGGREGATION",
        "MAX",
        "1000",
    ]);
    assert_eq!(max_r.as_array()[0].as_array()[1].as_f64(), 15.0);
}

/// TS.RANGE on non-existent key returns error
#[test]
fn test_ts_range_missing_key() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&["TS.RANGE", "ts:nosuchkey", "0", "9999"])
            .is_error()
    );
}

// ── TS.MGET ───────────────────────────────────────────────────────────────────

/// TS.MGET returns latest sample from each matching series
#[test]
fn test_ts_mget_basic() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:mget:a", "LABELS", "type", "sensor"]);
    c.cmds(&["TS.CREATE", "ts:mget:b", "LABELS", "type", "sensor"]);
    c.cmds(&["TS.CREATE", "ts:mget:c", "LABELS", "type", "other"]);

    c.cmds(&["TS.ADD", "ts:mget:a", "1000", "10.0"]);
    c.cmds(&["TS.ADD", "ts:mget:b", "2000", "20.0"]);
    c.cmds(&["TS.ADD", "ts:mget:c", "3000", "30.0"]);

    let r = c.cmds(&["TS.MGET", "FILTER", "type=sensor"]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 2);

    // Each entry: [key, labels, [ts, val]]
    let keys: Vec<&str> = arr.iter().map(|e| e.as_array()[0].as_str()).collect();
    assert!(keys.contains(&"ts:mget:a"));
    assert!(keys.contains(&"ts:mget:b"));
    assert!(!keys.contains(&"ts:mget:c"));
}

/// TS.MGET WITHLABELS includes label pairs
#[test]
fn test_ts_mget_withlabels() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:mget:wl", "LABELS", "region", "eu"]);
    c.cmds(&["TS.ADD", "ts:mget:wl", "1000", "5.0"]);

    let r = c.cmds(&["TS.MGET", "WITHLABELS", "FILTER", "region=eu"]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 1);
    // labels array should not be empty
    let labels = arr[0].as_array()[1].as_array();
    assert!(!labels.is_empty());
    // find region=eu label pair
    let found = labels.iter().any(|pair| {
        let p = pair.as_array();
        p[0].as_str() == "region" && p[1].as_str() == "eu"
    });
    assert!(found);
}

/// TS.MGET without FILTER returns error
#[test]
fn test_ts_mget_no_filter() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.MGET"]).is_error());
}

// ── TS.MRANGE / TS.MREVRANGE ─────────────────────────────────────────────────

/// TS.MRANGE queries range across multiple series
#[test]
fn test_ts_mrange_basic() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:mr:a", "LABELS", "group", "x"]);
    c.cmds(&["TS.CREATE", "ts:mr:b", "LABELS", "group", "x"]);
    c.cmds(&["TS.CREATE", "ts:mr:c", "LABELS", "group", "y"]);

    for ts in [1000u64, 2000, 3000] {
        c.cmds(&["TS.ADD", "ts:mr:a", &ts.to_string(), "1.0"]);
        c.cmds(&["TS.ADD", "ts:mr:b", &ts.to_string(), "2.0"]);
        c.cmds(&["TS.ADD", "ts:mr:c", &ts.to_string(), "3.0"]);
    }

    let r = c.cmds(&["TS.MRANGE", "0", "9999", "FILTER", "group=x"]);
    let arr = r.as_array();
    assert_eq!(arr.len(), 2);

    for entry in arr {
        let ea = entry.as_array();
        let key = ea[0].as_str();
        assert!(key == "ts:mr:a" || key == "ts:mr:b");
        // Each series should have 3 samples
        assert_eq!(ea[2].as_array().len(), 3);
    }
}

/// TS.MREVRANGE returns data in reverse order per series
#[test]
fn test_ts_mrevrange() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:mrr:a", "LABELS", "cat", "rev"]);
    for ts in [1000u64, 2000, 3000] {
        c.cmds(&["TS.ADD", "ts:mrr:a", &ts.to_string(), "1.0"]);
    }

    let r = c.cmds(&["TS.MREVRANGE", "0", "9999", "FILTER", "cat=rev"]);
    let arr = r.as_array();
    let samples = arr[0].as_array()[2].as_array();
    // Should be in reverse: 3000, 2000, 1000
    assert_eq!(samples[0].as_array()[0].as_int(), 3000);
    assert_eq!(samples[2].as_array()[0].as_int(), 1000);
}

/// TS.MRANGE with COUNT limits per-series results
#[test]
fn test_ts_mrange_count() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:mrc", "LABELS", "lim", "yes"]);
    for ts in [1000u64, 2000, 3000, 4000, 5000] {
        c.cmds(&["TS.ADD", "ts:mrc", &ts.to_string(), "1.0"]);
    }

    let r = c.cmds(&["TS.MRANGE", "0", "9999", "COUNT", "2", "FILTER", "lim=yes"]);
    let samples = r.as_array()[0].as_array()[2].as_array();
    assert_eq!(samples.len(), 2);
}

/// TS.MRANGE GROUPBY aggregates across series sharing a label value
#[test]
fn test_ts_mrange_groupby() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:gb:1", "LABELS", "zone", "east"]);
    c.cmds(&["TS.CREATE", "ts:gb:2", "LABELS", "zone", "east"]);
    c.cmds(&["TS.CREATE", "ts:gb:3", "LABELS", "zone", "west"]);

    c.cmds(&["TS.ADD", "ts:gb:1", "1000", "10.0"]);
    c.cmds(&["TS.ADD", "ts:gb:2", "1000", "20.0"]);
    c.cmds(&["TS.ADD", "ts:gb:3", "1000", "50.0"]);

    let r = c.cmds(&[
        "TS.MRANGE",
        "0",
        "9999",
        "FILTER",
        "zone=(east,west)",
        "GROUPBY",
        "zone",
        "REDUCE",
        "SUM",
    ]);
    let arr = r.as_array();

    // Should return 2 groups: east (10+20=30) and west (50)
    assert_eq!(arr.len(), 2);
    let east = arr
        .iter()
        .find(|e| e.as_array()[0].as_str().contains("east"))
        .unwrap();
    let samples = east.as_array()[2].as_array();
    assert_eq!(samples[0].as_array()[1].as_f64(), 30.0);
}

// ── TS.INFO ───────────────────────────────────────────────────────────────────

/// TS.INFO returns all expected fields
#[test]
fn test_ts_info_full() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&[
        "TS.CREATE",
        "ts:info",
        "RETENTION",
        "5000",
        "LABELS",
        "host",
        "srv1",
    ]);
    c.cmds(&["TS.ADD", "ts:info", "1000", "1.0"]);
    c.cmds(&["TS.ADD", "ts:info", "2000", "2.0"]);

    let info = c.cmds(&["TS.INFO", "ts:info"]);
    let arr = info.as_array();

    // Helper: find a field by name, skipping non-string values safely
    let find_field = |name: &str| -> Option<usize> {
        arr.iter().position(|v| match v {
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap_or("") == name,
            RespValue::SimpleStr(s) => s.as_str() == name,
            _ => false,
        })
    };

    let expected_fields = [
        "totalSamples",
        "firstTimestamp",
        "lastTimestamp",
        "retentionTime",
        "chunkSize",
        "duplicatePolicy",
        "labels",
        "rules",
    ];
    for field in expected_fields {
        assert!(find_field(field).is_some(), "missing field: {field}");
    }

    let samples_pos = find_field("totalSamples").unwrap();
    assert_eq!(arr[samples_pos + 1].as_int(), 2);

    let first_pos = find_field("firstTimestamp").unwrap();
    assert_eq!(arr[first_pos + 1].as_int(), 1000);

    let last_pos = find_field("lastTimestamp").unwrap();
    assert_eq!(arr[last_pos + 1].as_int(), 2000);
}

/// TS.INFO on missing key returns error
#[test]
fn test_ts_info_missing() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.INFO", "ts:no"]).is_error());
}

// ── TS.QUERYINDEX ─────────────────────────────────────────────────────────────

/// TS.QUERYINDEX finds keys by label equality
#[test]
fn test_ts_queryindex_eq() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:qi:1", "LABELS", "env", "prod", "dc", "us1"]);
    c.cmds(&["TS.CREATE", "ts:qi:2", "LABELS", "env", "prod", "dc", "us2"]);
    c.cmds(&["TS.CREATE", "ts:qi:3", "LABELS", "env", "dev", "dc", "us1"]);

    let r = c.cmds(&["TS.QUERYINDEX", "env=prod"]);
    let keys: Vec<&str> = r.as_array().iter().map(|v| v.as_str()).collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.contains(&"ts:qi:1"));
    assert!(keys.contains(&"ts:qi:2"));
    assert!(!keys.contains(&"ts:qi:3"));
}

/// TS.QUERYINDEX with inequality filter
#[test]
fn test_ts_queryindex_ne() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:qi:ne:1", "LABELS", "env", "prod"]);
    c.cmds(&["TS.CREATE", "ts:qi:ne:2", "LABELS", "env", "dev"]);
    c.cmds(&["TS.CREATE", "ts:qi:ne:3", "LABELS", "env", "staging"]);

    let r = c.cmds(&["TS.QUERYINDEX", "env!=prod"]);
    let keys: Vec<&str> = r.as_array().iter().map(|v| v.as_str()).collect();
    // dev and staging should be returned, prod should not
    assert!(!keys.contains(&"ts:qi:ne:1"));
    assert!(keys.contains(&"ts:qi:ne:2"));
    assert!(keys.contains(&"ts:qi:ne:3"));
}

/// TS.QUERYINDEX with set filter l=(v1,v2)
#[test]
fn test_ts_queryindex_in_set() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:qi:set:a", "LABELS", "dc", "us1"]);
    c.cmds(&["TS.CREATE", "ts:qi:set:b", "LABELS", "dc", "us2"]);
    c.cmds(&["TS.CREATE", "ts:qi:set:c", "LABELS", "dc", "eu1"]);

    let r = c.cmds(&["TS.QUERYINDEX", "dc=(us1,us2)"]);
    let keys: Vec<&str> = r.as_array().iter().map(|v| v.as_str()).collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.contains(&"ts:qi:set:a"));
    assert!(keys.contains(&"ts:qi:set:b"));
    assert!(!keys.contains(&"ts:qi:set:c"));
}

/// TS.QUERYINDEX without filter returns error
#[test]
fn test_ts_queryindex_no_filter() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.QUERYINDEX"]).is_error());
}

// ── TS.CREATERULE / TS.DELETERULE ────────────────────────────────────────────

/// TS.CREATERULE creates a compaction rule; TS.DELETERULE removes it
#[test]
fn test_ts_createrule_deleterule() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:src"]);
    c.cmds(&["TS.CREATE", "ts:dst"]);

    assert!(
        c.cmds(&[
            "TS.CREATERULE",
            "ts:src",
            "ts:dst",
            "AGGREGATION",
            "AVG",
            "1000"
        ])
        .is_ok()
    );

    let find_field = |arr: &[RespValue], name: &str| -> Option<usize> {
        arr.iter().position(|v| match v {
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap_or("") == name,
            RespValue::SimpleStr(s) => s.as_str() == name,
            _ => false,
        })
    };

    let info = c.cmds(&["TS.INFO", "ts:src"]);
    let arr = info.as_array();
    let rules_pos = find_field(arr, "rules").expect("rules field not found");
    assert!(
        !arr[rules_pos + 1].as_array().is_empty(),
        "rules should be non-empty after CREATERULE"
    );

    assert!(c.cmds(&["TS.DELETERULE", "ts:src", "ts:dst"]).is_ok());

    let info2 = c.cmds(&["TS.INFO", "ts:src"]);
    let arr2 = info2.as_array();
    let rules_pos2 = find_field(arr2, "rules").expect("rules field not found after delete");
    assert!(
        arr2[rules_pos2 + 1].as_array().is_empty(),
        "rules should be empty after DELETERULE"
    );
}

/// As RedisTimeSeries: a compaction gets a bucket once it has closed, and
/// the bucket still open is reported only with `LATEST`. It was written as
/// samples came, and `LATEST` changed nothing (#128). The compaction knows
/// its source (`sourceKey`), across a `DUMP` and `RESTORE` too.
#[test]
fn test_ts_compaction_writes_closed_buckets_and_latest_adds_the_open_one() {
    let port = start_server();
    let mut c = Conn::connect(port);
    c.cmds(&["TS.CREATE", "ob:src"]);
    c.cmds(&["TS.CREATE", "ob:dst"]);
    assert!(
        c.cmds(&[
            "TS.CREATERULE",
            "ob:src",
            "ob:dst",
            "AGGREGATION",
            "sum",
            "10000"
        ])
        .is_ok()
    );
    c.cmds(&["TS.ADD", "ob:src", "1000", "1"]);
    c.cmds(&["TS.ADD", "ob:src", "2000", "1"]);

    let range = |c: &mut Conn, extra: &[&str]| -> Vec<(i64, String)> {
        let mut args = vec!["TS.RANGE", "ob:dst", "-", "+"];
        args.extend_from_slice(extra);
        c.cmds(&args)
            .as_array()
            .iter()
            .map(|row| {
                let row = row.as_array();
                (row[0].as_int(), row[1].as_str().to_string())
            })
            .collect()
    };
    assert!(range(&mut c, &[]).is_empty(), "the open bucket was written");
    assert_eq!(range(&mut c, &["LATEST"]), [(0, "2".to_string())]);
    let got = c.cmds(&["TS.GET", "ob:dst", "LATEST"]);
    assert_eq!(got.as_array()[1].as_str(), "2");
    assert!(c.cmds(&["TS.GET", "ob:dst"]).as_array().is_empty());

    // The first sample of the next bucket closes this one.
    c.cmds(&["TS.ADD", "ob:src", "12000", "5"]);
    assert_eq!(range(&mut c, &[]), [(0, "2".to_string())]);
    assert_eq!(
        range(&mut c, &["LATEST"]),
        [(0, "2".to_string()), (10000, "5".to_string())]
    );
    // A sample added to a closed bucket updates it.
    c.cmds(&["TS.ADD", "ob:src", "3000", "1"]);
    assert_eq!(range(&mut c, &[]), [(0, "3".to_string())]);

    let source_key = |c: &mut Conn, key: &str| {
        let info = c.cmds(&["TS.INFO", key]);
        let arr = info.as_array();
        let at = arr
            .iter()
            .position(|v| v.is_named(b"sourceKey"))
            .expect("sourceKey");
        match &arr[at + 1] {
            RespValue::Bulk(b) => Some(String::from_utf8(b.clone()).unwrap()),
            _ => None,
        }
    };
    assert_eq!(source_key(&mut c, "ob:dst").as_deref(), Some("ob:src"));
    assert_eq!(source_key(&mut c, "ob:src"), None);
    // One source to a compaction.
    c.cmds(&["TS.CREATE", "ob:other"]);
    assert!(
        c.cmds(&[
            "TS.CREATERULE",
            "ob:other",
            "ob:dst",
            "AGGREGATION",
            "sum",
            "10000"
        ])
        .is_error()
    );

    // Not carried by DUMP, as in RedisTimeSeries: a payload has no links to
    // other keys (#593). The snapshot keeps it (see tests/backup.rs).
    let dump = c.cmd(&[b"DUMP", b"ob:dst"]);
    let RespValue::Bulk(payload) = dump else {
        panic!("{dump:?}")
    };
    assert!(c.cmd(&[b"RESTORE", b"ob:copy", b"0", &payload]).is_ok());
    assert_eq!(source_key(&mut c, "ob:copy"), None);

    assert!(c.cmds(&["TS.DELETERULE", "ob:src", "ob:dst"]).is_ok());
    assert_eq!(source_key(&mut c, "ob:dst"), None);
}

/// The series `key` as `TS.RANGE` gives it, `extra` added to the command.
fn samples_of(c: &mut Conn, key: &str, extra: &[&str]) -> Vec<(i64, String)> {
    let mut args = vec!["TS.RANGE", key, "-", "+"];
    args.extend_from_slice(extra);
    c.cmds(&args)
        .as_array()
        .iter()
        .map(|row| {
            let row = row.as_array();
            (row[0].as_int(), row[1].as_str().to_string())
        })
        .collect()
}

/// `raw` with a `sum` compaction `sum` and a `count` one `count`, of 10 ms,
/// and seven samples in four buckets, the last one open.
fn compacted(c: &mut Conn, options: &[&str]) {
    c.cmds(&["FLUSHALL"]);
    let mut create = vec!["TS.CREATE", "raw"];
    create.extend_from_slice(options);
    assert!(c.cmds(&create).is_ok());
    for agg in ["sum", "count"] {
        c.cmds(&["TS.CREATE", agg]);
        assert!(
            c.cmds(&["TS.CREATERULE", "raw", agg, "AGGREGATION", agg, "10"])
                .is_ok()
        );
    }
    for (at, value) in [
        ("1", "100"),
        ("5", "9"),
        ("12", "4"),
        ("15", "6"),
        ("23", "7"),
        ("27", "1"),
        ("34", "8"),
    ] {
        c.cmds(&["TS.ADD", "raw", at, value]);
    }
}

/// `TS.DEL` brings the compactions up to date (#1249). Every expected value
/// here is what Redis 8.12.2 answers.
#[test]
fn test_ts_del_updates_compactions() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let own = |rows: &[(i64, &str)]| -> Vec<(i64, String)> {
        rows.iter().map(|(t, v)| (*t, v.to_string())).collect()
    };

    // from, to, deleted, then `sum`, `count` and `sum` with `LATEST`.
    type Rows = &'static [(i64, &'static str)];
    let cases: &[(&str, &str, i64, Rows, Rows, Rows)] = &[
        // Part of a closed bucket.
        (
            "1",
            "1",
            1,
            &[(0, "9"), (10, "10"), (20, "8")],
            &[(0, "1"), (10, "2"), (20, "2")],
            &[(0, "9"), (10, "10"), (20, "8"), (30, "8")],
        ),
        // All of one.
        (
            "12",
            "15",
            2,
            &[(0, "109"), (20, "8")],
            &[(0, "2"), (20, "2")],
            &[(0, "109"), (20, "8"), (30, "8")],
        ),
        // Several, with samples left in the first and the last.
        (
            "5",
            "23",
            4,
            &[(0, "100"), (20, "1")],
            &[(0, "1"), (20, "1")],
            &[(0, "100"), (20, "1"), (30, "8")],
        ),
        // The open bucket: the one before it is open again.
        (
            "34",
            "34",
            1,
            &[(0, "109"), (10, "10")],
            &[(0, "2"), (10, "2")],
            &[(0, "109"), (10, "10"), (20, "8")],
        ),
        // Into a closed bucket, which is open again with what it has left.
        (
            "27",
            "40",
            2,
            &[(0, "109"), (10, "10")],
            &[(0, "2"), (10, "2")],
            &[(0, "109"), (10, "10"), (20, "7")],
        ),
        ("0", "100", 7, &[], &[], &[]),
        // Nothing there, and a range that ends before it starts.
        (
            "16",
            "20",
            0,
            &[(0, "109"), (10, "10"), (20, "8")],
            &[(0, "2"), (10, "2"), (20, "2")],
            &[(0, "109"), (10, "10"), (20, "8"), (30, "8")],
        ),
        (
            "20",
            "10",
            0,
            &[(0, "109"), (10, "10"), (20, "8")],
            &[(0, "2"), (10, "2"), (20, "2")],
            &[(0, "109"), (10, "10"), (20, "8"), (30, "8")],
        ),
    ];
    for (from, to, deleted, sum, count, latest) in cases {
        compacted(&mut c, &[]);
        let what = format!("TS.DEL raw {from} {to}");
        assert_eq!(
            c.cmds(&["TS.DEL", "raw", from, to]).as_int(),
            *deleted,
            "{what}"
        );
        assert_eq!(samples_of(&mut c, "sum", &[]), own(sum), "{what}");
        assert_eq!(samples_of(&mut c, "count", &[]), own(count), "{what}");
        assert_eq!(
            samples_of(&mut c, "sum", &["LATEST"]),
            own(latest),
            "{what}"
        );
        // The newest bucket the compaction has left.
        let newest = c.cmds(&["TS.GET", "sum"]);
        assert_eq!(
            newest.as_array().first().map(|at| at.as_int()),
            sum.last().map(|row| row.0),
            "{what}"
        );
    }

    // One that deletes nothing is no write: it does not stop a transaction.
    c.cmds(&["WATCH", "raw"]);
    c.cmds(&["TS.DEL", "raw", "20", "10"]);
    c.cmds(&["MULTI"]);
    c.cmds(&["PING"]);
    assert_eq!(c.cmds(&["EXEC"]).as_array().len(), 1);

    // A bucket open again is written once it closes, with what it holds then.
    compacted(&mut c, &[]);
    c.cmds(&["TS.DEL", "raw", "27", "40"]);
    c.cmds(&["TS.ADD", "raw", "28", "5"]);
    c.cmds(&["TS.ADD", "raw", "41", "5"]);
    assert_eq!(
        samples_of(&mut c, "sum", &[]),
        own(&[(0, "109"), (10, "10"), (20, "12")])
    );
}

/// A bucket that reaches back past the retention has lost samples its
/// compaction counts, and is not aggregated again: `TS.DEL` there is
/// refused, as by Redis 8.12.2, and changes nothing (#1249).
#[test]
fn test_ts_del_past_the_retention_of_a_compacted_series_is_refused() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let whole = [(0, "109"), (10, "10"), (20, "8")].map(|(t, v)| (t, v.to_string()));

    compacted(&mut c, &["RETENTION", "15"]);
    let reply = c.cmds(&["TS.DEL", "raw", "12", "15"]);
    assert!(reply.is_error(), "{reply:?}");
    assert_eq!(samples_of(&mut c, "sum", &[]), whole);
    assert_eq!(c.cmds(&["TS.DEL", "raw", "23", "23"]).as_int(), 1);
    assert_eq!(
        samples_of(&mut c, "sum", &[]),
        [(0, "109"), (10, "10"), (20, "1")].map(|(t, v)| (t, v.to_string()))
    );

    // The sample is kept, and the start of its bucket is not.
    compacted(&mut c, &[]);
    assert!(c.cmds(&["TS.ALTER", "raw", "RETENTION", "9"]).is_ok());
    let raw = samples_of(&mut c, "raw", &[]);
    assert!(c.cmds(&["TS.DEL", "raw", "27", "27"]).is_error());
    assert_eq!(samples_of(&mut c, "raw", &[]), raw);
    assert_eq!(samples_of(&mut c, "sum", &[]), whole);

    // Without a compaction there is nothing to refuse for.
    for dest in ["sum", "count"] {
        assert!(c.cmds(&["TS.DELETERULE", "raw", dest]).is_ok());
    }
    assert!(!c.cmds(&["TS.DEL", "raw", "0", "27"]).is_error());
    assert_eq!(samples_of(&mut c, "raw", &[]), [(34, "8".to_string())]);
}

/// The retention trims the sample at `newest - retention` too, so a bucket
/// that starts there is past it. Nor is a bucket past it opened again by the
/// newest samples going (#1249).
#[test]
fn test_ts_del_that_needs_a_trimmed_sample_is_refused() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let series = |c: &mut Conn, retention: &str, samples: &[(&str, &str)]| {
        c.cmds(&["FLUSHALL"]);
        c.cmds(&["TS.CREATE", "raw", "RETENTION", retention]);
        c.cmds(&["TS.CREATE", "sum"]);
        c.cmds(&["TS.CREATERULE", "raw", "sum", "AGGREGATION", "sum", "10"]);
        for (at, value) in samples {
            c.cmds(&["TS.ADD", "raw", at, value]);
        }
    };
    let own = |rows: &[(i64, &str)]| -> Vec<(i64, String)> {
        rows.iter().map(|(t, v)| (*t, v.to_string())).collect()
    };

    let edge = [
        ("10", "100"),
        ("15", "1"),
        ("17", "2"),
        ("20", "1"),
        ("30", "1"),
    ];
    series(&mut c, "20", &edge);
    assert!(c.cmds(&["TS.DEL", "raw", "17", "17"]).is_error());
    assert_eq!(
        samples_of(&mut c, "sum", &[]),
        own(&[(10, "103"), (20, "1")])
    );
    series(&mut c, "21", &edge);
    assert_eq!(c.cmds(&["TS.DEL", "raw", "17", "17"]).as_int(), 1);
    assert_eq!(
        samples_of(&mut c, "sum", &[]),
        own(&[(10, "101"), (20, "1")])
    );

    let trimmed = [
        ("12", "4"),
        ("15", "6"),
        ("17", "1"),
        ("23", "7"),
        ("31", "8"),
    ];
    // A bucket that overlaps the retention's window is held whole, so it is
    // opened again with all its samples.
    series(&mut c, "15", &trimmed);
    assert_eq!(samples_of(&mut c, "raw", &[]).len(), 3);
    assert_eq!(c.cmds(&["TS.DEL", "raw", "23", "31"]).as_int(), 2);
    assert_eq!(samples_of(&mut c, "raw", &[]).len(), 3);
    assert!(samples_of(&mut c, "sum", &[]).is_empty());
    assert_eq!(samples_of(&mut c, "sum", &["LATEST"]), own(&[(10, "11")]));
    c.cmds(&["TS.ADD", "raw", "33", "1"]);
    assert_eq!(samples_of(&mut c, "sum", &[]), own(&[(10, "11")]));

    // With the window moved back, a bucket it reaches can be deleted from,
    // and is aggregated from all it has left.
    series(&mut c, "15", &trimmed);
    assert!(c.cmds(&["TS.DEL", "raw", "17", "17"]).is_error());
    assert_eq!(c.cmds(&["TS.DEL", "raw", "31", "31"]).as_int(), 1);
    assert_eq!(c.cmds(&["TS.DEL", "raw", "17", "17"]).as_int(), 1);
    assert_eq!(samples_of(&mut c, "sum", &[]), own(&[(10, "10")]));
    // One whose samples were trimmed cannot, with a longer retention either.
    for retention in ["1000", "0"] {
        series(&mut c, "15", &trimmed);
        c.cmds(&["TS.ADD", "raw", "39", "1"]);
        c.cmds(&["TS.ADD", "raw", "41", "1"]);
        assert!(c.cmds(&["TS.ALTER", "raw", "RETENTION", retention]).is_ok());
        assert!(c.cmds(&["TS.DEL", "raw", "17", "17"]).is_error());
        assert_eq!(c.cmds(&["TS.DEL", "raw", "23", "23"]).as_int(), 1);
        assert_eq!(
            samples_of(&mut c, "sum", &[]),
            own(&[(10, "11"), (30, "9")])
        );
    }

    // A sample with a time far ahead trims all the others. Once it is
    // deleted, buckets filled after it have all their samples.
    series(&mut c, "15", &[("12", "4"), ("17", "1"), ("1000000", "1")]);
    assert_eq!(c.cmds(&["TS.DEL", "raw", "1000000", "1000000"]).as_int(), 1);
    for (at, value) in [("23", "7"), ("25", "1"), ("31", "8")] {
        c.cmds(&["TS.ADD", "raw", at, value]);
    }
    assert_eq!(c.cmds(&["TS.DEL", "raw", "25", "25"]).as_int(), 1);
    assert_eq!(samples_of(&mut c, "sum", &[]), own(&[(10, "5"), (20, "7")]));
}

/// A compaction's bucket has all the samples of its bucket, whatever the
/// series' retention: shorter than the bucket, or than the time the series
/// was quiet for. Every expected value here is what Redis 8.12.2 answers,
/// but for the late sample: Redis aggregates that bucket from the samples
/// its retention keeps.
#[test]
fn test_ts_compaction_buckets_are_whole_with_any_retention() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let own = |rows: &[(i64, &str)]| -> Vec<(i64, String)> {
        rows.iter().map(|(t, v)| (*t, v.to_string())).collect()
    };
    for retention in ["1", "5", "9", "10", "15", "25", "0"] {
        compacted(&mut c, &["RETENTION", retention]);
        let what = format!("RETENTION {retention}");
        assert_eq!(
            samples_of(&mut c, "sum", &[]),
            own(&[(0, "109"), (10, "10"), (20, "8")]),
            "{what}"
        );
        assert_eq!(
            samples_of(&mut c, "count", &[]),
            own(&[(0, "2"), (10, "2"), (20, "2")]),
            "{what}"
        );
        // The open bucket too.
        c.cmds(&["TS.ADD", "raw", "39", "1"]);
        assert_eq!(
            samples_of(&mut c, "sum", &["LATEST"]).pop(),
            Some((30, "9".to_string())),
            "{what}"
        );
    }

    // Quiet for longer than the retention.
    compacted(&mut c, &["RETENTION", "100"]);
    c.cmds(&["TS.ADD", "raw", "5000", "3"]);
    assert_eq!(
        samples_of(&mut c, "sum", &[]),
        own(&[(0, "109"), (10, "10"), (20, "8"), (30, "8")])
    );
    assert_eq!(samples_of(&mut c, "raw", &[]), own(&[(5000, "3")]));

    // A late sample, in a bucket that starts before the retention's window.
    compacted(&mut c, &["RETENTION", "9"]);
    c.cmds(&["TS.ADD", "raw", "29", "5"]);
    assert_eq!(
        samples_of(&mut c, "sum", &[]),
        own(&[(0, "109"), (10, "10"), (20, "13")])
    );
}

/// A write that replaces the only sample of the open bucket closes nothing:
/// the closed buckets, some of whose samples are trimmed, keep their values.
#[test]
fn test_ts_replacing_the_open_sample_leaves_closed_buckets() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let own = |rows: &[(i64, &str)]| -> Vec<(i64, String)> {
        rows.iter().map(|(t, v)| (*t, v.to_string())).collect()
    };
    for write in [
        vec!["TS.ADD", "raw", "77", "9"],
        vec!["TS.MADD", "raw", "77", "9"],
        vec!["TS.INCRBY", "raw", "1", "TIMESTAMP", "77"],
    ] {
        c.cmds(&["FLUSHALL"]);
        c.cmds(&["TS.CREATE", "raw", "RETENTION", "1"]);
        for (dest, agg, bucket) in [("a", "sum", "10"), ("b", "sum", "25"), ("w", "twa", "10")] {
            c.cmds(&["TS.CREATE", dest]);
            c.cmds(&["TS.CREATERULE", "raw", dest, "AGGREGATION", agg, bucket]);
        }
        for (at, value) in [("60", "1"), ("72", "2"), ("77", "3"), ("81", "4")] {
            c.cmds(&["TS.ADD", "raw", at, value]);
        }
        assert_eq!(samples_of(&mut c, "a", &[]), own(&[(60, "1"), (70, "5")]));
        assert_eq!(samples_of(&mut c, "b", &[]), own(&[(50, "3")]));
        let weighted = samples_of(&mut c, "w", &[]);
        let mut again = write.clone();
        for arg in &mut again {
            if *arg == "77" {
                *arg = "81";
            }
        }
        assert!(!c.cmds(&again).is_error(), "{again:?}");
        assert_eq!(samples_of(&mut c, "a", &[]), own(&[(60, "1"), (70, "5")]));
        assert_eq!(samples_of(&mut c, "b", &[]), own(&[(50, "3")]), "{again:?}");
        assert_eq!(samples_of(&mut c, "w", &[]), weighted, "{again:?}");

        // Without the `twa` rule, 60 is trimmed and 72 held when 77 is
        // written again: the bucket at 50 has a part of its samples.
        c.cmds(&["FLUSHALL"]);
        c.cmds(&["TS.CREATE", "raw", "RETENTION", "1"]);
        for (dest, bucket) in [("a", "10"), ("b", "25")] {
            c.cmds(&["TS.CREATE", dest]);
            c.cmds(&["TS.CREATERULE", "raw", dest, "AGGREGATION", "sum", bucket]);
        }
        for (at, value) in [("60", "1"), ("72", "2"), ("77", "3")] {
            c.cmds(&["TS.ADD", "raw", at, value]);
        }
        assert!(!c.cmds(&write).is_error(), "{write:?}");
        assert_eq!(samples_of(&mut c, "b", &[]), own(&[(50, "3")]), "{write:?}");
    }
}

/// A `twa` rule needs the sample before its bucket, and no more of what is
/// past the retention: not the `nan` samples after it.
#[test]
fn test_ts_twa_holds_one_sample_before_its_bucket() {
    let port = start_server();
    let mut c = Conn::connect(port);
    c.cmds(&["TS.CREATE", "raw", "RETENTION", "20"]);
    c.cmds(&["TS.CREATE", "w"]);
    c.cmds(&["TS.CREATERULE", "raw", "w", "AGGREGATION", "twa", "10"]);
    c.cmds(&["TS.ADD", "raw", "1", "5"]);
    for at in 2..2000 {
        c.cmds(&["TS.ADD", "raw", &at.to_string(), "nan"]);
    }
    // 16 bytes a sample, 200 for the series and the key's: at most the
    // retention, a bucket and one.
    let held: i64 = info_field(&mut c, "raw", "memoryUsage").parse().unwrap();
    assert!(held <= 31 * 16 + 203, "{held} bytes");
}

/// The samples a series holds past its retention for its compactions are
/// not given to a reader, and go when its last compaction does.
#[test]
fn test_ts_samples_held_for_a_compaction_are_not_read() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let kept = [(27, "1".to_string()), (34, "8".to_string())];
    // The bucket at 20 is held whole, 23 with it.
    compacted(&mut c, &["RETENTION", "9"]);
    assert_eq!(samples_of(&mut c, "raw", &[]), kept);
    assert_eq!(info_field(&mut c, "raw", "totalSamples"), "2");
    assert_eq!(info_field(&mut c, "raw", "firstTimestamp"), "27");
    assert_eq!(
        samples_of(&mut c, "raw", &["AGGREGATION", "count", "100"]),
        [(0, "2".to_string())]
    );
    assert_eq!(c.cmds(&["TS.READ", "raw", "-"]).as_array().len(), 2);

    // A copy and a dump have no compactions.
    c.cmds(&["COPY", "raw", "copy"]);
    let RespValue::Bulk(payload) = c.cmd(&[b"DUMP", b"raw"]) else {
        panic!("DUMP")
    };
    assert!(c.cmd(&[b"RESTORE", b"restored", b"0", &payload]).is_ok());
    for key in ["copy", "restored"] {
        assert_eq!(samples_of(&mut c, key, &[]), kept, "{key}");
        assert_eq!(info_field(&mut c, key, "totalSamples"), "2", "{key}");
    }

    for dest in ["sum", "count"] {
        assert_eq!(samples_of(&mut c, "raw", &[]), kept);
        assert!(c.cmds(&["TS.DELETERULE", "raw", dest]).is_ok());
    }
    assert_eq!(samples_of(&mut c, "raw", &[]), kept);
    // They do not come back with a longer retention: they are gone.
    c.cmds(&["TS.ALTER", "raw", "RETENTION", "0"]);
    assert_eq!(samples_of(&mut c, "raw", &[]), kept);
}

/// A transaction that watches a compaction does not run once a write to its
/// source has changed it, and does when none has.
#[test]
fn test_ts_a_compaction_that_changes_is_seen_by_watch() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let mut other = Conn::connect(port);
    for (write, runs) in [
        (vec!["TS.ADD", "raw", "36", "1"], true),
        (vec!["TS.ADD", "raw", "41", "1"], false),
        (vec!["TS.ADD", "raw", "3", "1"], false),
        (vec!["TS.MADD", "raw", "41", "1"], false),
        (vec!["TS.INCRBY", "raw", "1", "TIMESTAMP", "41"], false),
        (vec!["TS.DEL", "raw", "1", "1"], false),
        (vec!["TS.DEL", "raw", "12", "15"], false),
        (vec!["TS.DEL", "raw", "34", "34"], false),
        (vec!["TS.DEL", "raw", "16", "20"], true),
    ] {
        compacted(&mut c, &[]);
        c.cmds(&["WATCH", "sum"]);
        assert!(!other.cmds(&write).is_error(), "{write:?}");
        c.cmds(&["MULTI"]);
        c.cmds(&["PING"]);
        let ran = matches!(c.cmds(&["EXEC"]), RespValue::Array(_));
        assert_eq!(ran, runs, "{write:?}");
    }
}

/// `TS.DEL` and `TS.ADD` on one series from several clients: afterwards each
/// closed bucket of the compaction holds what the series holds.
#[test]
fn test_ts_del_and_add_together_leave_the_compaction_right() {
    let port = start_server();
    let mut c = Conn::connect(port);
    c.cmds(&["TS.CREATE", "raw", "DUPLICATE_POLICY", "LAST"]);
    c.cmds(&["TS.CREATE", "count"]);
    c.cmds(&[
        "TS.CREATERULE",
        "raw",
        "count",
        "AGGREGATION",
        "count",
        "10",
    ]);
    // The open bucket, so that every other one is closed.
    c.cmds(&["TS.ADD", "raw", "1000", "1"]);
    let clients: Vec<_> = (0..4u64)
        .map(|client| {
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                for n in 0..1500u64 {
                    let at = ((n * 7 + client * 3) % 30).to_string();
                    if client % 2 == 0 {
                        c.cmds(&["TS.ADD", "raw", &at, "1"]);
                    } else {
                        c.cmds(&["TS.DEL", "raw", &at, &at]);
                    }
                }
            })
        })
        .collect();
    for client in clients {
        client.join().unwrap();
    }
    let mut expected: std::collections::BTreeMap<i64, i64> = Default::default();
    for (at, _) in samples_of(&mut c, "raw", &[]) {
        if at < 1000 {
            *expected.entry(at / 10 * 10).or_default() += 1;
        }
    }
    let expected: Vec<(i64, String)> = expected
        .into_iter()
        .map(|(at, n)| (at, n.to_string()))
        .collect();
    assert_eq!(samples_of(&mut c, "count", &[]), expected);
}

/// TS.CREATERULE duplicate rule rejected
#[test]
fn test_ts_createrule_duplicate() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:cr:src"]);
    c.cmds(&["TS.CREATE", "ts:cr:dst"]);
    c.cmds(&[
        "TS.CREATERULE",
        "ts:cr:src",
        "ts:cr:dst",
        "AGGREGATION",
        "SUM",
        "1000",
    ]);
    assert!(
        c.cmds(&[
            "TS.CREATERULE",
            "ts:cr:src",
            "ts:cr:dst",
            "AGGREGATION",
            "AVG",
            "1000"
        ])
        .is_error()
    );
}

/// TS.CREATERULE propagates samples to destination on TS.ADD
#[test]
fn test_ts_createrule_propagation() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:prop:src"]);
    c.cmds(&["TS.CREATE", "ts:prop:dst"]);
    c.cmds(&[
        "TS.CREATERULE",
        "ts:prop:src",
        "ts:prop:dst",
        "AGGREGATION",
        "SUM",
        "1000",
    ]);

    // Add samples to source
    c.cmds(&["TS.ADD", "ts:prop:src", "100", "10.0"]);
    c.cmds(&["TS.ADD", "ts:prop:src", "200", "20.0"]);
    c.cmds(&["TS.ADD", "ts:prop:src", "1100", "5.0"]);

    // Destination should have compacted values
    let dst_range = c.cmds(&["TS.RANGE", "ts:prop:dst", "0", "9999"]);
    let arr = dst_range.as_array();
    assert!(!arr.is_empty(), "destination should have compacted samples");
}

/// TS.DELETERULE on missing rule returns error
#[test]
fn test_ts_deleterule_missing() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:dr:src"]);
    c.cmds(&["TS.CREATE", "ts:dr:dst"]);
    assert!(
        c.cmds(&["TS.DELETERULE", "ts:dr:src", "ts:dr:dst"])
            .is_error()
    );
}

// ── Retention ─────────────────────────────────────────────────────────────────

/// Retention trims old samples — after retention period they should not be returned
#[test]
fn test_ts_retention_trims_old_samples() {
    let port = start_server();
    let mut c = Conn::connect(port);

    // Retention = 1000ms
    c.cmds(&["TS.CREATE", "ts:ret", "RETENTION", "1000"]);

    // Add a sample at ts=1000
    c.cmds(&["TS.ADD", "ts:ret", "1000", "old"]);

    // Add a sample at ts=3000 — this should cause ts=1000 to fall outside retention
    // (3000 - 1000 = 2000 > 1000ms retention, so ts=1000 should be trimmed)
    c.cmds(&["TS.ADD", "ts:ret", "3000", "new"]);

    let range = c.cmds(&["TS.RANGE", "ts:ret", "0", "9999"]);
    let arr = range.as_array();

    // ts=1000 should be gone (outside 1000ms retention window from ts=3000)
    assert!(
        !arr.iter().any(|s| s.as_array()[0].as_int() == 1000),
        "old sample at ts=1000 should have been trimmed by retention"
    );
}

// ── Multiple aggregation functions ───────────────────────────────────────────

/// RANGE — FIRST aggregation returns first sample in each bucket
#[test]
fn test_ts_range_agg_first_last() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:fl"]);
    for (ts, val) in [(100, 1.0f64), (200, 2.0), (300, 3.0)] {
        c.cmds(&["TS.ADD", "ts:fl", &ts.to_string(), &val.to_string()]);
    }

    let first_r = c.cmds(&[
        "TS.RANGE",
        "ts:fl",
        "0",
        "9999",
        "AGGREGATION",
        "FIRST",
        "1000",
    ]);
    assert_eq!(first_r.as_array()[0].as_array()[1].as_f64(), 1.0);

    let last_r = c.cmds(&[
        "TS.RANGE",
        "ts:fl",
        "0",
        "9999",
        "AGGREGATION",
        "LAST",
        "1000",
    ]);
    assert_eq!(last_r.as_array()[0].as_array()[1].as_f64(), 3.0);
}

/// RANGE — RANGE aggregation returns max - min in each bucket
#[test]
fn test_ts_range_agg_range() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:rng"]);
    for (ts, val) in [(100, 5.0f64), (200, 15.0), (300, 8.0)] {
        c.cmds(&["TS.ADD", "ts:rng", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&[
        "TS.RANGE",
        "ts:rng",
        "0",
        "9999",
        "AGGREGATION",
        "RANGE",
        "1000",
    ]);
    // max=15, min=5, range=10
    assert_eq!(r.as_array()[0].as_array()[1].as_f64(), 10.0);
}

/// RANGE — STD.P aggregation (population std dev)
#[test]
fn test_ts_range_agg_std() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "ts:std"]);
    // Values 2, 4, 4, 4, 5, 5, 7, 9 — known std.p = 2
    for (ts, val) in [
        (100, 2.0f64),
        (200, 4.0),
        (300, 4.0),
        (400, 4.0),
        (500, 5.0),
        (600, 5.0),
        (700, 7.0),
        (800, 9.0),
    ] {
        c.cmds(&["TS.ADD", "ts:std", &ts.to_string(), &val.to_string()]);
    }

    let r = c.cmds(&[
        "TS.RANGE",
        "ts:std",
        "0",
        "9999",
        "AGGREGATION",
        "STD.P",
        "10000",
    ]);
    let std_val = r.as_array()[0].as_array()[1].as_f64();
    // Should be 2.0 exactly for this dataset
    assert!(
        (std_val - 2.0).abs() < 0.01,
        "expected std.p ≈ 2.0, got {std_val}"
    );
}

// ── Options (#555, #565) ─────────────────────────────────────────────────────

/// The value of `name` in `TS.INFO key`, as text.
fn info_field(c: &mut Conn, key: &str, name: &str) -> String {
    let info = c.cmds(&["TS.INFO", key]);
    let arr = info.as_array();
    let at = arr
        .iter()
        .position(|v| v.is_named(name.as_bytes()))
        .unwrap_or_else(|| panic!("no {name} in {info:?}"));
    match &arr[at + 1] {
        RespValue::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
        RespValue::SimpleStr(s) => s.clone(),
        RespValue::Int(n) => n.to_string(),
        other => format!("{other:?}"),
    }
}

/// `TS.QUERYINDEX filter`, as key names.
fn query_index(c: &mut Conn, filter: &str) -> Vec<String> {
    c.cmds(&["TS.QUERYINDEX", filter])
        .as_array()
        .iter()
        .map(|k| k.as_str().to_string())
        .collect()
}

/// A series `TS.INCRBY` or `TS.DECRBY` makes has the options given: they
/// were passed over, and the series made with the defaults (#555).
#[test]
fn test_ts_incrby_creates_the_series_with_its_options() {
    let port = start_server();
    let mut c = Conn::connect(port);

    let r = c.cmds(&[
        "TS.INCRBY",
        "opt:inc",
        "5",
        "TIMESTAMP",
        "1000",
        "RETENTION",
        "60000",
        "CHUNK_SIZE",
        "128",
        "DUPLICATE_POLICY",
        "MAX",
        "LABELS",
        "kind",
        "counter",
    ]);
    assert_eq!(r.as_int(), 1000);
    assert_eq!(info_field(&mut c, "opt:inc", "retentionTime"), "60000");
    assert_eq!(info_field(&mut c, "opt:inc", "chunkSize"), "128");
    assert_eq!(info_field(&mut c, "opt:inc", "duplicatePolicy"), "max");
    assert_eq!(query_index(&mut c, "kind=counter"), ["opt:inc"]);

    // KiviDB's own spelling, `CHUNK SIZE`, still works.
    c.cmds(&[
        "TS.DECRBY",
        "opt:dec",
        "2",
        "CHUNK",
        "SIZE",
        "256",
        "LABELS",
        "kind",
        "gauge",
    ]);
    assert_eq!(info_field(&mut c, "opt:dec", "chunkSize"), "256");
    assert_eq!(query_index(&mut c, "kind=gauge"), ["opt:dec"]);

    // An existing series keeps its own settings.
    c.cmds(&["TS.INCRBY", "opt:inc", "1", "RETENTION", "5"]);
    assert_eq!(info_field(&mut c, "opt:inc", "retentionTime"), "60000");
}

/// `TS.INCRBY` trims the series to its retention, as `TS.ADD` does (#555).
#[test]
fn test_ts_incrby_trims_to_the_retention() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&["TS.CREATE", "opt:ret", "RETENTION", "1000"])
            .is_ok()
    );
    c.cmds(&["TS.INCRBY", "opt:ret", "1", "TIMESTAMP", "1000"]);
    c.cmds(&["TS.INCRBY", "opt:ret", "1", "TIMESTAMP", "5000"]);
    let range = c.cmds(&["TS.RANGE", "opt:ret", "-", "+"]);
    let samples: Vec<(i64, f64)> = range
        .as_array()
        .iter()
        .map(|s| (s.as_array()[0].as_int(), s.as_array()[1].as_f64()))
        .collect();
    assert_eq!(samples, [(5000, 2.0)]);
}

/// `CHUNK_SIZE`, RedisTimeSeries's spelling, is read, and the options after
/// it too: it used to end the parse, silently (#565).
#[test]
fn test_ts_chunk_size_keyword() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&[
            "TS.CREATE",
            "opt:k",
            "CHUNK_SIZE",
            "128",
            "LABELS",
            "a",
            "b"
        ])
        .is_ok()
    );
    assert_eq!(info_field(&mut c, "opt:k", "chunkSize"), "128");
    assert_eq!(query_index(&mut c, "a=b"), ["opt:k"]);

    assert!(c.cmds(&["TS.ALTER", "opt:k", "CHUNK_SIZE", "256"]).is_ok());
    assert_eq!(info_field(&mut c, "opt:k", "chunkSize"), "256");
    assert!(
        c.cmds(&["TS.ALTER", "opt:k", "CHUNK", "SIZE", "512"])
            .is_ok()
    );
    assert_eq!(info_field(&mut c, "opt:k", "chunkSize"), "512");

    // TS.ADD creating a series.
    c.cmds(&[
        "TS.ADD",
        "opt:add",
        "1",
        "1",
        "CHUNK_SIZE",
        "64",
        "ENCODING",
        "COMPRESSED",
        "LABELS",
        "c",
        "d",
    ]);
    assert_eq!(info_field(&mut c, "opt:add", "chunkSize"), "64");
    assert_eq!(query_index(&mut c, "c=d"), ["opt:add"]);

    // RedisTimeSeries's bounds: a multiple of 8, from 48 to 1048576.
    for bad in ["100", "40", "1048584"] {
        let r = c.cmds(&["TS.ALTER", "opt:k", "CHUNK_SIZE", bad]);
        assert_eq!(
            r,
            RespValue::Error(
                "ERR TSDB: CHUNK_SIZE value must be a multiple of 8 in the range [48 .. 1048576]"
                    .to_string()
            ),
            "CHUNK_SIZE {bad}"
        );
    }
    assert_eq!(info_field(&mut c, "opt:k", "chunkSize"), "512");
}

/// A word that is no option is passed over, and the options after it are
/// read, as RedisTimeSeries does. It used to end the parse, with `OK`, and
/// the options after it were dropped (#565).
#[test]
fn test_ts_unknown_option_is_passed_over() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(
        c.cmds(&["TS.CREATE", "opt:u", "FOO", "RETENTION", "10"])
            .is_ok()
    );
    assert_eq!(info_field(&mut c, "opt:u", "retentionTime"), "10");
    for cmd in [
        &["TS.ALTER", "opt:u", "FOO", "1"][..],
        &["TS.ALTER", "opt:u", "CHUNK", "FOO", "128"],
        &["TS.ALTER", "opt:u", "ON", "FOO", "SUM"],
        &["TS.ALTER", "opt:u", "TIMESTAMP", "5"],
        &["TS.ALTER", "opt:u", "ON_DUPLICATE", "SUM"],
    ] {
        assert!(c.cmds(cmd).is_ok(), "{cmd:?}");
    }
    assert_eq!(info_field(&mut c, "opt:u", "retentionTime"), "10");
    assert_eq!(info_field(&mut c, "opt:u", "chunkSize"), "4096");
    assert_eq!(info_field(&mut c, "opt:u", "duplicatePolicy"), "last");

    // A label with no value is passed over too.
    assert!(
        c.cmds(&["TS.ALTER", "opt:u", "LABELS", "a", "b", "c"])
            .is_ok()
    );
    assert_eq!(query_index(&mut c, "a=b"), ["opt:u"]);

    assert_eq!(
        c.cmds(&["TS.ADD", "opt:add", "1", "1", "BOGUS", "LABELS", "e", "f"])
            .as_int(),
        1
    );
    assert_eq!(query_index(&mut c, "e=f"), ["opt:add"]);
    assert_eq!(
        c.cmds(&["TS.INCRBY", "opt:inc", "1", "BOGUS", "TIMESTAMP", "7"])
            .as_int(),
        7
    );

    // What is refused, with nothing done: an option with no value, an
    // ENCODING that is neither, and IGNORE, which KiviDB does not support.
    let refused: &[&[&str]] = &[
        &["TS.ALTER", "opt:u", "RETENTION"],
        &["TS.ALTER", "opt:u", "RETENTION", "0", "ENCODING", "FOO"],
        &["TS.CREATE", "opt:new", "IGNORE", "5"],
        &["TS.DECRBY", "opt:new", "1", "TIMESTAMP"],
    ];
    for cmd in refused {
        assert!(c.cmds(cmd).is_error(), "{cmd:?} was accepted");
    }
    assert_eq!(info_field(&mut c, "opt:u", "retentionTime"), "10");
    assert_eq!(c.cmds(&["EXISTS", "opt:new"]).as_int(), 0);
}

/// `TS.ALTER` changes what it is given, a default value too: `RETENTION 0`,
/// `CHUNK_SIZE 4096`, and `LABELS` with no pairs (#565).
#[test]
fn test_ts_alter_sets_default_values() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&[
        "TS.CREATE",
        "opt:a",
        "RETENTION",
        "5000",
        "CHUNK_SIZE",
        "128",
        "LABELS",
        "room",
        "kitchen",
    ]);
    assert!(c.cmds(&["TS.ALTER", "opt:a", "RETENTION", "0"]).is_ok());
    assert_eq!(info_field(&mut c, "opt:a", "retentionTime"), "0");
    assert!(c.cmds(&["TS.ALTER", "opt:a", "CHUNK_SIZE", "4096"]).is_ok());
    assert_eq!(info_field(&mut c, "opt:a", "chunkSize"), "4096");
    // Options left out are kept.
    assert_eq!(query_index(&mut c, "room=kitchen"), ["opt:a"]);
    assert!(c.cmds(&["TS.ALTER", "opt:a", "LABELS"]).is_ok());
    assert!(query_index(&mut c, "room=kitchen").is_empty());
    let info = c.cmds(&["TS.INFO", "opt:a"]);
    let info = info.as_array();
    let at = info.iter().position(|v| v.is_named("labels")).unwrap();
    assert_eq!(info[at + 1], RespValue::Array(vec![]));
}

/// `TS.ADD … ON_DUPLICATE policy` is the policy for that sample; the series
/// keeps its own, as in RedisTimeSeries. It used to be passed over.
#[test]
fn test_ts_add_on_duplicate_is_for_the_sample() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "opt:d", "DUPLICATE_POLICY", "BLOCK"]);
    assert_eq!(c.cmds(&["TS.ADD", "opt:d", "1", "1"]).as_int(), 1);
    assert_eq!(
        c.cmds(&["TS.ADD", "opt:d", "1", "5", "ON_DUPLICATE", "SUM"])
            .as_int(),
        1
    );
    assert_eq!(c.cmds(&["TS.GET", "opt:d"]).as_array()[1].as_f64(), 6.0);
    assert!(c.cmds(&["TS.ADD", "opt:d", "1", "2"]).is_error());
    assert_eq!(info_field(&mut c, "opt:d", "duplicatePolicy"), "block");
}

/// A `TS.ADD` the duplicate policy refuses changes nothing: not the
/// retention or the policy it gives, and the retention does not trim. A
/// failed command is not sent to replicas or the AOF, so a change left
/// behind was the master's alone.
#[test]
fn test_ts_add_refused_changes_nothing() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&["TS.CREATE", "opt:b", "DUPLICATE_POLICY", "BLOCK"]);
    c.cmds(&["TS.ADD", "opt:b", "1", "1"]);
    c.cmds(&["TS.ADD", "opt:b", "100", "1"]);
    assert!(c.cmds(&["TS.ALTER", "opt:b", "RETENTION", "10"]).is_ok());
    // Its trim would take the sample at 1.
    assert!(c.cmds(&["TS.ADD", "opt:b", "100", "5"]).is_error());
    assert!(
        c.cmds(&["TS.ADD", "opt:b", "100", "5", "RETENTION", "50"])
            .is_error()
    );
    assert!(
        c.cmds(&["TS.ADD", "opt:b", "100", "5", "ON", "DUPLICATE", "BLOCK"])
            .is_error()
    );
    assert_eq!(c.cmds(&["TS.RANGE", "opt:b", "-", "+"]).as_array().len(), 2);
    assert_eq!(info_field(&mut c, "opt:b", "retentionTime"), "10");

    // A policy given that takes the sample: added, and the series' own
    // from now on, as in 1.2.0.
    assert_eq!(
        c.cmds(&["TS.ADD", "opt:b", "100", "5", "DUPLICATE_POLICY", "SUM"])
            .as_int(),
        100
    );
    assert_eq!(info_field(&mut c, "opt:b", "duplicatePolicy"), "sum");
}

/// `ON`, `CHUNK` and `DUPLICATE` end a `LABELS` list only when the word
/// after them makes the option; otherwise they are labels.
#[test]
fn test_ts_labels_end_at_a_two_word_option_only() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&[
        "TS.CREATE",
        "opt:l",
        "LABELS",
        "on",
        "x",
        "chunk",
        "y",
        "duplicate",
        "z",
    ]);
    assert_eq!(query_index(&mut c, "on=x"), ["opt:l"]);
    assert_eq!(query_index(&mut c, "chunk=y"), ["opt:l"]);
    assert_eq!(query_index(&mut c, "duplicate=z"), ["opt:l"]);

    c.cmds(&[
        "TS.CREATE",
        "opt:m",
        "LABELS",
        "a",
        "b",
        "CHUNK",
        "SIZE",
        "128",
        "ON",
        "DUPLICATE",
        "MAX",
    ]);
    assert_eq!(query_index(&mut c, "a=b"), ["opt:m"]);
    assert_eq!(info_field(&mut c, "opt:m", "chunkSize"), "128");
    assert_eq!(info_field(&mut c, "opt:m", "duplicatePolicy"), "max");
}

/// A sample's time from a client is `0` to `i64::MAX`, as in
/// RedisTimeSeries. One above was taken, then replied, sent to replicas and
/// logged as a negative number, which they refused (#592).
#[test]
fn test_ts_time_above_i64_max_is_refused() {
    let port = start_server();
    let mut c = Conn::connect(port);

    let max = i64::MAX.to_string();
    let over = (i64::MAX as u64 + 1).to_string();
    assert!(c.cmds(&["TS.ADD", "big", &over, "1"]).is_error());
    assert!(c.cmds(&["TS.ADD", "big", "-1", "1"]).is_error());
    assert_eq!(c.cmds(&["TS.ADD", "big", &max, "1"]).as_int(), i64::MAX);
    let replies = c.cmds(&[
        "TS.MADD", "big", "1", "1", "big", &over, "2", "big", "2", "3",
    ]);
    let replies = replies.as_array();
    assert_eq!(replies[0].as_int(), 1);
    assert!(replies[1].is_error(), "{replies:?}");
    assert_eq!(replies[2].as_int(), 2);
    assert!(
        c.cmds(&["TS.INCRBY", "big2", "1", "TIMESTAMP", &over])
            .is_error()
    );
    assert_eq!(c.cmds(&["EXISTS", "big2"]).as_int(), 0);
    assert_eq!(c.cmds(&["TS.RANGE", "big", "-", "+"]).as_array().len(), 3);
}

/// A time of `-0` is refused, as RedisTimeSeries refuses it, by every
/// command that takes a sample's time; nothing is made.
#[test]
fn test_ts_time_minus_zero_is_refused() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert!(c.cmds(&["TS.ADD", "z", "-0", "1"]).is_error());
    assert!(
        c.cmds(&["TS.INCRBY", "z", "1", "TIMESTAMP", "-0"])
            .is_error()
    );
    assert!(
        c.cmds(&["TS.DECRBY", "z", "1", "TIMESTAMP", "-0"])
            .is_error()
    );
    assert_eq!(c.cmds(&["EXISTS", "z"]).as_int(), 0);
    assert!(c.cmds(&["TS.CREATE", "m"]).is_ok());
    let replies = c.cmds(&["TS.MADD", "m", "-0", "1", "m", "0", "2"]);
    let replies = replies.as_array();
    assert!(replies[0].is_error(), "{replies:?}");
    assert_eq!(replies[1].as_int(), 0);
    assert_eq!(c.cmds(&["TS.RANGE", "m", "-", "+"]).as_array().len(), 1);
}

/// `DUMP` and `RESTORE` carry a series: its samples, retention, chunk size,
/// duplicate policy and labels, and the label index finds the restored key.
/// Not its compaction rules, nor the series it is a compaction of: as in
/// RedisTimeSeries, a payload is without links to other keys (#593).
#[test]
fn test_ts_dump_restore() {
    let port = start_server();
    let mut c = Conn::connect(port);

    c.cmds(&[
        "TS.CREATE",
        "dr:src",
        "RETENTION",
        "100000",
        "CHUNK_SIZE",
        "128",
        "DUPLICATE_POLICY",
        "MAX",
        "LABELS",
        "room",
        "kitchen",
    ]);
    c.cmds(&["TS.CREATE", "dr:avg"]);
    assert!(
        c.cmds(&[
            "TS.CREATERULE",
            "dr:src",
            "dr:avg",
            "AGGREGATION",
            "avg",
            "10"
        ])
        .is_ok()
    );
    for (at, value) in [("1", "1"), ("5", "3"), ("12", "4"), ("25", "5")] {
        c.cmds(&["TS.ADD", "dr:src", at, value]);
    }

    for (from, to) in [("dr:src", "dr:copy"), ("dr:avg", "dr:avg2")] {
        let RespValue::Bulk(payload) = c.cmds(&["DUMP", from]) else {
            panic!("DUMP {from}");
        };
        let reply = c.cmd(&[b"RESTORE", to.as_bytes(), b"0", &payload]);
        assert!(reply.is_ok(), "RESTORE {to}: {reply:?}");
        assert_eq!(
            c.cmds(&["TS.RANGE", to, "-", "+"]),
            c.cmds(&["TS.RANGE", from, "-", "+"]),
            "{to}"
        );
        for field in ["retentionTime", "chunkSize", "duplicatePolicy", "labels"] {
            assert_eq!(
                info_field(&mut c, to, field),
                info_field(&mut c, from, field),
                "{to} {field}"
            );
        }
        let info = c.cmds(&["TS.INFO", to]);
        let arr = info.as_array();
        let at = |name: &str| {
            arr.iter()
                .position(|v| v.is_named(name.as_bytes()))
                .unwrap()
                + 1
        };
        assert_eq!(arr[at("rules")], RespValue::Array(vec![]), "{to}");
        assert_eq!(arr[at("sourceKey")], RespValue::Nil, "{to}");
    }
    assert_eq!(info_field(&mut c, "dr:copy", "retentionTime"), "100000");
    let mut found = query_index(&mut c, "room=kitchen");
    found.sort();
    assert_eq!(found, ["dr:copy", "dr:src"]);
    // The copy does not feed the original's compaction (#593); the
    // original does: its sample at 40 closes the bucket [20, 30).
    let avg_before = c.cmds(&["TS.RANGE", "dr:avg", "-", "+"]);
    assert_eq!(avg_before.as_array().len(), 2, "{avg_before:?}");
    c.cmds(&["TS.ADD", "dr:copy", "40", "100"]);
    assert_eq!(c.cmds(&["TS.RANGE", "dr:avg", "-", "+"]), avg_before);
    c.cmds(&["TS.ADD", "dr:src", "40", "6"]);
    let avg = c.cmds(&["TS.RANGE", "dr:avg", "-", "+"]);
    let avg = avg.as_array();
    assert_eq!(avg.len(), 3, "{avg:?}");
    assert_eq!(avg[2].as_array()[0].as_int(), 20);
    assert_eq!(avg[2].as_array()[1].as_f64(), 5.0);
    // The source's own rule still feeds its compaction.
    let info = c.cmds(&["TS.INFO", "dr:avg"]);
    assert!(
        info.as_array()
            .contains(&RespValue::Bulk(b"dr:src".to_vec()))
    );

    // RESTORE REPLACE over a series with other labels: found by the new ones.
    c.cmds(&["TS.CREATE", "dr:old", "LABELS", "room", "attic"]);
    let RespValue::Bulk(payload) = c.cmds(&["DUMP", "dr:src"]) else {
        panic!("DUMP");
    };
    assert!(
        c.cmd(&[b"RESTORE", b"dr:old", b"0", &payload, b"REPLACE"])
            .is_ok()
    );
    assert!(query_index(&mut c, "room=attic").is_empty());
    assert!(query_index(&mut c, "room=kitchen").contains(&"dr:old".to_string()));
}

/// `TS.INFO … sourceKey`, as a name.
fn ts_source(c: &mut Conn, key: &str) -> Option<String> {
    let info = c.cmds(&["TS.INFO", key]);
    let arr = info.as_array();
    let at = arr.iter().position(|v| v.is_named(b"sourceKey")).unwrap();
    match &arr[at + 1] {
        RespValue::Bulk(b) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

/// A compaction link left behind by `RESTORE … REPLACE` or `DEL` of one of
/// its series is dead, as RedisTimeSeries checks it where it is used: a
/// source does not feed a destination that names another (or none), and a
/// destination whose source is gone, or has no rule to it, takes another
/// (#593).
#[test]
fn test_ts_links_left_behind_are_dead() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let rule = |c: &mut Conn, s: &str, d: &str| {
        c.cmds(&["TS.CREATERULE", s, d, "AGGREGATION", "sum", "10"])
    };
    let dump = |c: &mut Conn, key: &str| -> Vec<u8> {
        match c.cmds(&["DUMP", key]) {
            RespValue::Bulk(payload) => payload,
            other => panic!("DUMP {key}: {other:?}"),
        }
    };

    // The destination replaced, and given another source before the old
    // one closes a bucket: the old one does not feed it, and its rule is
    // dead (hidden, and DELETERULE refuses it).
    for key in ["la:s", "la:d", "la:s2"] {
        c.cmds(&["TS.CREATE", key]);
    }
    assert!(rule(&mut c, "la:s", "la:d").is_ok());
    c.cmds(&["TS.ADD", "la:s", "1", "1"]);
    let payload = dump(&mut c, "la:d");
    assert!(
        c.cmd(&[b"RESTORE", b"la:d", b"0", &payload, b"REPLACE"])
            .is_ok()
    );
    assert!(rule(&mut c, "la:s2", "la:d").is_ok());
    assert_eq!(ts_source(&mut c, "la:d").as_deref(), Some("la:s2"));
    c.cmds(&["TS.ADD", "la:s", "15", "1"]);
    assert!(
        c.cmds(&["TS.RANGE", "la:d", "-", "+"])
            .as_array()
            .is_empty()
    );
    let info = c.cmds(&["TS.INFO", "la:s"]);
    assert!(
        !info.as_array().contains(&RespValue::Bulk(b"la:d".to_vec())),
        "{info:?}"
    );
    assert!(c.cmds(&["TS.DELETERULE", "la:s", "la:d"]).is_error());
    assert!(rule(&mut c, "la:s", "la:d").is_error());
    c.cmds(&["TS.ADD", "la:s2", "1", "4"]);
    c.cmds(&["TS.ADD", "la:s2", "15", "4"]);
    c.cmds(&["TS.ADD", "la:s", "25", "1"]);
    let d = c.cmds(&["TS.RANGE", "la:d", "-", "+"]);
    let d = d.as_array();
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].as_array()[1].as_f64(), 4.0);

    // A rule made again over a dead one: the destination was replaced, and
    // its old source takes it back.
    for key in ["ld:s", "ld:d"] {
        c.cmds(&["TS.CREATE", key]);
    }
    assert!(rule(&mut c, "ld:s", "ld:d").is_ok());
    let payload = dump(&mut c, "ld:d");
    assert!(
        c.cmd(&[b"RESTORE", b"ld:d", b"0", &payload, b"REPLACE"])
            .is_ok()
    );
    assert!(rule(&mut c, "ld:s", "ld:d").is_ok());
    assert_eq!(ts_source(&mut c, "ld:d").as_deref(), Some("ld:s"));
    c.cmds(&["TS.ADD", "ld:s", "1", "2"]);
    c.cmds(&["TS.ADD", "ld:s", "15", "2"]);
    assert_eq!(c.cmds(&["TS.RANGE", "ld:d", "-", "+"]).as_array().len(), 1);

    // The source replaced: the destination has none, and takes another.
    for key in ["lb:s", "lb:d", "lb:x"] {
        c.cmds(&["TS.CREATE", key]);
    }
    assert!(rule(&mut c, "lb:s", "lb:d").is_ok());
    let payload = dump(&mut c, "lb:s");
    assert!(
        c.cmd(&[b"RESTORE", b"lb:s", b"0", &payload, b"REPLACE"])
            .is_ok()
    );
    assert_eq!(ts_source(&mut c, "lb:d"), None);
    assert!(c.cmds(&["TS.DELETERULE", "lb:s", "lb:d"]).is_error());
    assert!(rule(&mut c, "lb:x", "lb:d").is_ok());
    assert_eq!(ts_source(&mut c, "lb:d").as_deref(), Some("lb:x"));

    // The source deleted.
    for key in ["lc:s", "lc:d", "lc:x"] {
        c.cmds(&["TS.CREATE", key]);
    }
    assert!(rule(&mut c, "lc:s", "lc:d").is_ok());
    assert_eq!(c.cmds(&["DEL", "lc:s"]).as_int(), 1);
    assert_eq!(ts_source(&mut c, "lc:d"), None);
    assert!(rule(&mut c, "lc:x", "lc:d").is_ok());
}

/// Inside `MULTI`, a time above `i64::MAX` is refused too (#592).
#[test]
fn test_ts_time_above_i64_max_is_refused_in_multi() {
    let port = start_server();
    let mut c = Conn::connect(port);

    let over = (i64::MAX as u64 + 1).to_string();
    assert!(c.cmds(&["MULTI"]).is_ok());
    c.cmds(&["TS.ADD", "mt", "1", "1"]);
    c.cmds(&["TS.ADD", "mt", &over, "2"]);
    c.cmds(&["TS.INCRBY", "mt", "1", "TIMESTAMP", &over]);
    let results = c.cmds(&["EXEC"]);
    let results = results.as_array();
    assert_eq!(results[0].as_int(), 1);
    assert!(results[1].is_error(), "{results:?}");
    assert!(results[2].is_error(), "{results:?}");
    assert_eq!(c.cmds(&["TS.RANGE", "mt", "-", "+"]).as_array().len(), 1);
}

/// `RENAME` and `RENAMENX` of a series take its links along, as in
/// RedisTimeSeries: a source renamed still feeds its compaction, and a
/// compaction renamed is still fed; both are found by their labels under
/// the new name. `COPY` makes a series without links (#593).
#[test]
fn test_ts_rename_and_copy_keep_compactions_right() {
    let port = start_server();
    let mut c = Conn::connect(port);
    let range_len = |c: &mut Conn, key: &str| c.cmds(&["TS.RANGE", key, "-", "+"]).as_array().len();

    c.cmds(&["TS.CREATE", "rn:s", "LABELS", "kind", "raw"]);
    c.cmds(&["TS.CREATE", "rn:d", "LABELS", "kind", "sum"]);
    assert!(
        c.cmds(&["TS.CREATERULE", "rn:s", "rn:d", "AGGREGATION", "sum", "10"])
            .is_ok()
    );
    c.cmds(&["TS.ADD", "rn:s", "1", "1"]);

    // The source renamed.
    assert!(c.cmds(&["RENAME", "rn:s", "rn:s2"]).is_ok());
    assert_eq!(ts_source(&mut c, "rn:d").as_deref(), Some("rn:s2"));
    assert_eq!(query_index(&mut c, "kind=raw"), ["rn:s2"]);
    c.cmds(&["TS.ADD", "rn:s2", "15", "1"]);
    assert_eq!(range_len(&mut c, "rn:d"), 1);

    // The destination renamed.
    assert!(c.cmds(&["RENAME", "rn:d", "rn:d2"]).is_ok());
    assert_eq!(ts_source(&mut c, "rn:d2").as_deref(), Some("rn:s2"));
    assert_eq!(query_index(&mut c, "kind=sum"), ["rn:d2"]);
    c.cmds(&["TS.ADD", "rn:s2", "25", "1"]);
    assert_eq!(range_len(&mut c, "rn:d2"), 2);
    assert!(c.cmds(&["TS.DELETERULE", "rn:s2", "rn:d"]).is_error());

    // RENAMENX, both ways.
    assert_eq!(c.cmds(&["RENAMENX", "rn:s2", "rn:s3"]).as_int(), 1);
    assert_eq!(c.cmds(&["RENAMENX", "rn:d2", "rn:d3"]).as_int(), 1);
    assert_eq!(ts_source(&mut c, "rn:d3").as_deref(), Some("rn:s3"));
    c.cmds(&["TS.ADD", "rn:s3", "35", "1"]);
    assert_eq!(range_len(&mut c, "rn:d3"), 3);
    assert!(c.cmds(&["TS.DELETERULE", "rn:s3", "rn:d3"]).is_ok());

    // A destination renamed onto another of its source's destinations: the
    // source has one rule to it, not two.
    for key in ["rn:w", "rn:a", "rn:b"] {
        c.cmds(&["TS.CREATE", key]);
    }
    for dest in ["rn:a", "rn:b"] {
        assert!(
            c.cmds(&["TS.CREATERULE", "rn:w", dest, "AGGREGATION", "sum", "10"])
                .is_ok()
        );
    }
    assert!(c.cmds(&["RENAME", "rn:a", "rn:b"]).is_ok());
    let info = c.cmds(&["TS.INFO", "rn:w"]);
    let arr = info.as_array();
    let at = arr.iter().position(|v| v.is_named(b"rules")).unwrap();
    assert_eq!(arr[at + 1].as_array().len(), 1, "{info:?}");
    assert_eq!(ts_source(&mut c, "rn:b").as_deref(), Some("rn:w"));
    c.cmds(&["TS.ADD", "rn:w", "1", "2"]);
    c.cmds(&["TS.ADD", "rn:w", "15", "2"]);
    let b = c.cmds(&["TS.RANGE", "rn:b", "-", "+"]);
    assert_eq!(b.as_array().len(), 1, "{b:?}");
    assert_eq!(b.as_array()[0].as_array()[1].as_f64(), 2.0);

    // COPY: no links, found by its labels.
    c.cmds(&["TS.CREATE", "cp:s"]);
    c.cmds(&["TS.CREATE", "cp:d", "LABELS", "kind", "copied"]);
    assert!(
        c.cmds(&["TS.CREATERULE", "cp:s", "cp:d", "AGGREGATION", "sum", "10"])
            .is_ok()
    );
    assert_eq!(c.cmds(&["COPY", "cp:s", "cp:s2"]).as_int(), 1);
    assert_eq!(c.cmds(&["COPY", "cp:d", "cp:d2"]).as_int(), 1);
    assert_eq!(ts_source(&mut c, "cp:d2"), None);
    let mut found = query_index(&mut c, "kind=copied");
    found.sort();
    assert_eq!(found, ["cp:d", "cp:d2"]);
    c.cmds(&["TS.ADD", "cp:s2", "1", "1"]);
    c.cmds(&["TS.ADD", "cp:s2", "15", "1"]);
    assert_eq!(range_len(&mut c, "cp:d"), 0);
    // COPY … REPLACE over the source: the copy at its name has no rule, and
    // the destination's source is dead.
    assert_eq!(c.cmds(&["COPY", "cp:s2", "cp:s", "REPLACE"]).as_int(), 1);
    assert_eq!(ts_source(&mut c, "cp:d"), None);
    c.cmds(&["TS.ADD", "cp:s", "25", "1"]);
    assert_eq!(range_len(&mut c, "cp:d"), 0);
}

/// A payload made by 1.2.0, which carried a series' compaction rules and
/// source, is restored without them (#593). `LINKED_PAYLOAD`: a series
/// with one sample (1, 2.5), the label `k=v`, a rule to `lp:d` and the
/// source `lp:s`, as 1.2.0's `DUMP` wrote it.
#[test]
fn test_ts_restore_of_a_payload_with_links_leaves_them_out() {
    let port = start_server();
    let mut c = Conn::connect(port);
    for key in ["lp:s", "lp:d"] {
        c.cmds(&["TS.CREATE", key]);
    }
    let payload = hex(LINKED_PAYLOAD);
    assert!(c.cmd(&[b"RESTORE", b"lp:x", b"0", &payload]).is_ok());
    let info = c.cmds(&["TS.INFO", "lp:x"]);
    let arr = info.as_array();
    let at = |name: &str| {
        arr.iter()
            .position(|v| v.is_named(name.as_bytes()))
            .unwrap()
            + 1
    };
    assert_eq!(arr[at("rules")], RespValue::Array(vec![]));
    assert_eq!(arr[at("sourceKey")], RespValue::Nil);
    assert_eq!(query_index(&mut c, "k=v"), ["lp:x"]);
    // Nothing of it is alive: lp:d takes a source, and lp:x feeds nothing.
    assert!(
        c.cmds(&["TS.CREATERULE", "lp:s", "lp:d", "AGGREGATION", "sum", "10"])
            .is_ok()
    );
    c.cmds(&["TS.ADD", "lp:x", "15", "1"]);
    assert!(
        c.cmds(&["TS.RANGE", "lp:d", "-", "+"])
            .as_array()
            .is_empty()
    );
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

const LINKED_PAYLOAD: &str = "4b495649444230310100000001000000760f01000000010000000000000000000000000004400000000000000000001000000000000001000000010000006b0100000076040000004c41535401000000040000006c703a640300000073756d0a000000000000000000000000000000040000006c703a73000000000a0036e9b62d4fa3a05d";

// ── Label order (#612) ───────────────────────────────────────────────────────

/// The label names of the tests below: neither sorted nor in the order of
/// any hash, so a series that holds them in a hash map shows another order
/// as soon as a map is made again (a restore, a load, a replica).
const ORDER_NAMES: [&str; 8] = ["zeta", "alpha", "mid", "beta", "omega", "delta", "c", "b"];

/// `LABELS` words for the names above, from the `at`th one on.
fn order_given(at: usize) -> Vec<String> {
    let mut given: Vec<String> = ORDER_NAMES
        .iter()
        .enumerate()
        .flat_map(|(i, n)| [n.to_string(), format!("v{i}")])
        .collect();
    given.rotate_left(2 * at);
    given
}

/// `TS.INFO key`'s labels as flat text, in the order it gives them.
fn info_labels(c: &mut Conn, key: &str) -> Vec<String> {
    let info = c.cmds(&["TS.INFO", key]);
    let arr = info.as_array();
    let at = arr.iter().position(|v| v.is_named(b"labels")).unwrap();
    arr[at + 1]
        .as_array()
        .iter()
        .flat_map(|pair| pair.as_array().iter().map(|v| v.as_str().to_string()))
        .collect()
}

fn digest_of(c: &mut Conn, key: &str) -> String {
    c.cmds(&["DEBUG", "DIGEST-VALUE", key]).as_array()[0]
        .as_str()
        .to_string()
}

/// A series' labels come back in the order they were given, as in
/// RedisTimeSeries: in `TS.INFO`, `TS.MGET`, `TS.MRANGE` with `WITHLABELS`
/// (it sorted them) and after `TS.ALTER`; and a `DUMP` restored makes a
/// series with the same labels in the same order, so the same
/// `DEBUG DIGEST-VALUE`.
#[test]
fn test_ts_labels_keep_the_order_given() {
    let port = start_server();
    let mut c = Conn::connect(port);

    for round in 0..10 {
        let key = format!("lo:{round}");
        let given = order_given(round % ORDER_NAMES.len());
        let mut create = vec!["TS.CREATE", key.as_str(), "LABELS"];
        create.extend(given.iter().map(String::as_str));
        assert!(c.cmds(&create).is_ok());
        assert_eq!(info_labels(&mut c, &key), given, "{key}");
        c.cmds(&["TS.ADD", &key, "1000", "5"]);

        // TS.MGET and TS.MRANGE, WITHLABELS.
        let want = |pairs: &RespValue| -> Vec<String> {
            pairs
                .as_array()
                .iter()
                .flat_map(|p| p.as_array().iter().map(|v| v.as_str().to_string()))
                .collect()
        };
        let filter = format!("{}=v{}", ORDER_NAMES[0], 0);
        let r = c.cmds(&["TS.MGET", "WITHLABELS", "FILTER", &filter]);
        let row = r
            .as_array()
            .iter()
            .find(|row| row.as_array()[0].as_str() == key)
            .unwrap_or_else(|| panic!("{key} not in {r:?}"));
        assert_eq!(want(&row.as_array()[1]), given, "MGET {key}");
        let r = c.cmds(&["TS.MRANGE", "-", "+", "WITHLABELS", "FILTER", &filter]);
        let row = r
            .as_array()
            .iter()
            .find(|row| row.as_array()[0].as_str() == key)
            .unwrap_or_else(|| panic!("{key} not in {r:?}"));
        assert_eq!(want(&row.as_array()[1]), given, "MRANGE {key}");

        // TS.ALTER: replaces them, in the order given.
        let altered = order_given((round + 3) % ORDER_NAMES.len());
        let mut alter = vec!["TS.ALTER", key.as_str(), "LABELS"];
        alter.extend(altered.iter().map(String::as_str));
        assert!(c.cmds(&alter).is_ok());
        assert_eq!(info_labels(&mut c, &key), altered, "ALTER {key}");

        // DUMP and RESTORE: the same order, the same digest.
        let RespValue::Bulk(payload) = c.cmds(&["DUMP", &key]) else {
            panic!("DUMP {key}");
        };
        let copy = format!("{key}:copy");
        assert!(
            c.cmd(&[b"RESTORE", copy.as_bytes(), b"0", &payload])
                .is_ok()
        );
        assert_eq!(info_labels(&mut c, &copy), altered, "RESTORE {copy}");
        assert_eq!(digest_of(&mut c, &copy), digest_of(&mut c, &key), "{key}");
    }

    // The label index finds them: the series with alpha=v1 (the second name).
    let r = c.cmds(&["TS.QUERYINDEX", "alpha=v1"]);
    assert!(!r.as_array().is_empty());
}

// ── IGNORE option tests ──────────────────────────────────────────────────────

#[test]
fn test_ts_create_and_alter_ignore() {
    let port = start_server();
    let mut c = Conn::connect(port);

    // TS.CREATE with IGNORE
    assert!(
        c.cmds(&["TS.CREATE", "ts:ign:create", "IGNORE", "5000", "0.5",])
            .is_ok()
    );

    let info = c.cmds(&["TS.INFO", "ts:ign:create"]);
    let arr = info.as_array();
    let find_field = |name: &str| -> Option<usize> {
        arr.iter().position(|v| match v {
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap_or("") == name,
            RespValue::SimpleStr(s) => s.as_str() == name,
            _ => false,
        })
    };
    let time_pos = find_field("ignoreMaxTimeDiff").unwrap();
    assert_eq!(arr[time_pos + 1].as_int(), 5000);
    let val_pos = find_field("ignoreMaxValDiff").unwrap();
    assert_eq!(arr[val_pos + 1].as_str(), "0.5");

    // TS.ALTER with IGNORE
    assert!(
        c.cmds(&["TS.ALTER", "ts:ign:create", "IGNORE", "10000", "1.25",])
            .is_ok()
    );
    let info = c.cmds(&["TS.INFO", "ts:ign:create"]);
    let arr = info.as_array();
    let time_pos = find_field("ignoreMaxTimeDiff").unwrap();
    assert_eq!(arr[time_pos + 1].as_int(), 10000);
    let val_pos = find_field("ignoreMaxValDiff").unwrap();
    assert_eq!(arr[val_pos + 1].as_str(), "1.25");
}

#[test]
fn test_ts_add_ignore_suppression() {
    let port = start_server();
    let mut c = Conn::connect(port);

    // Create series with IGNORE 5000 (ms) and 0.5 (val delta)
    assert!(
        c.cmds(&[
            "TS.CREATE",
            "ts:filter",
            "DUPLICATE_POLICY",
            "LAST",
            "IGNORE",
            "5000",
            "0.5",
        ])
        .is_ok()
    );

    // First sample is always stored
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:filter", "1000", "10.0"]).as_int(),
        1000
    );

    // Delta t = 1000 (<= 5000), Delta v = 0.2 (<= 0.5) -> IGNORED, returns last stored ts (1000)
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:filter", "2000", "10.2"]).as_int(),
        1000
    );

    // Verify it was NOT stored in the series
    let range = c.cmds(&["TS.RANGE", "ts:filter", "-", "+"]);
    let samples = range.as_array();
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].as_array()[0].as_int(), 1000);
    assert_eq!(samples[0].as_array()[1].as_f64(), 10.0);

    // Delta t = 1000 (<= 5000), Delta v = 0.6 (> 0.5) -> NOT ignored, stored
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:filter", "2000", "10.6"]).as_int(),
        2000
    );
    let range = c.cmds(&["TS.RANGE", "ts:filter", "-", "+"]);
    assert_eq!(range.as_array().len(), 2);

    // Delta t = 6000 (> 5000), Delta v = 0.1 (<= 0.5) -> NOT ignored, stored
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:filter", "8000", "10.7"]).as_int(),
        8000
    );
    let range = c.cmds(&["TS.RANGE", "ts:filter", "-", "+"]);
    assert_eq!(range.as_array().len(), 3);
}

#[test]
fn test_ts_add_auto_create_with_ignore_and_override() {
    let port = start_server();
    let mut c = Conn::connect(port);

    // Auto-create with IGNORE
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:auto", "1000", "20.0", "IGNORE", "3000", "1.0"])
            .as_int(),
        1000
    );

    // Within threshold -> ignored, returns 1000
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:auto", "2500", "20.8"]).as_int(),
        1000
    );

    // IGNORE on TS.ADD to an existing series is not a per-sample override.
    // The series keeps its configured thresholds (3000, 1.0), so delta_t=2000 <= 3000 and delta_v=0.5 <= 1.0 is ignored -> returns 1000!
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:auto", "3000", "20.5", "IGNORE", "500", "0.1"])
            .as_int(),
        1000
    );
}

#[test]
fn test_ts_ignore_malformed_syntax() {
    let port = start_server();
    let mut c = Conn::connect(port);

    let err_msg = "ERR TSDB: Couldn't parse IGNORE";
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bad", "IGNORE"]),
        RespValue::Error(err_msg.to_string())
    );
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bad", "IGNORE", "5000"]),
        RespValue::Error(err_msg.to_string())
    );
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bad", "IGNORE", "abc", "0.5"]),
        RespValue::Error(err_msg.to_string())
    );
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bad", "IGNORE", "5000", "xyz"]),
        RespValue::Error(err_msg.to_string())
    );
    let neg_msg = "ERR TSDB: IGNORE arguments cannot be negative";
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bad", "IGNORE", "5000", "-0.5"]),
        RespValue::Error(neg_msg.to_string())
    );
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bad", "IGNORE", "-5000", "0.5"]),
        RespValue::Error(neg_msg.to_string())
    );
}

#[test]
fn test_ts_ignore_exact_boundaries() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:bound", "IGNORE", "100", "2.0"])
            .as_str(),
        "OK"
    );
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:bound", "1000", "10.0"]).as_int(),
        1000
    );

    // Exact limits (delta_t == 100, delta_v == 2.0) -> IGNORED
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:bound", "1100", "12.0"]).as_int(),
        1000
    );

    // delta_t == 101 > 100 -> ADDED
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:bound", "1101", "12.0"]).as_int(),
        1101
    );

    // Now last sample is 1101: 12.0.
    // delta_v == 2.001 > 2.0 -> ADDED
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:bound", "1201", "14.001"]).as_int(),
        1201
    );
}

#[test]
fn test_ts_ignore_timestamp_before_last_never_ignored() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:ooo", "IGNORE", "1000", "5.0"])
            .as_str(),
        "OK"
    );
    assert_eq!(c.cmds(&["TS.ADD", "ts:ooo", "2000", "10.0"]).as_int(), 2000);

    // Timestamp before last (1999 < 2000) is never ignored even if within threshold
    assert_eq!(c.cmds(&["TS.ADD", "ts:ooo", "1999", "10.0"]).as_int(), 1999);
}

#[test]
fn test_ts_ignore_duplicate_policy_handling() {
    let port = start_server();
    let mut c = Conn::connect(port);

    // Series whose policy is SUM is never ignored
    assert_eq!(
        c.cmds(&[
            "TS.CREATE",
            "ts:sum",
            "DUPLICATE_POLICY",
            "SUM",
            "IGNORE",
            "1000",
            "5.0"
        ])
        .as_str(),
        "OK"
    );
    assert_eq!(c.cmds(&["TS.ADD", "ts:sum", "1000", "10.0"]).as_int(), 1000);
    // Duplicate at same timestamp with policy SUM -> not ignored, sums value
    assert_eq!(c.cmds(&["TS.ADD", "ts:sum", "1000", "5.0"]).as_int(), 1000);
    let get = c.cmds(&["TS.GET", "ts:sum"]);
    assert_eq!(get.as_array()[1].as_str(), "15");

    // ON_DUPLICATE LAST turns ignore filter on for this sample
    assert_eq!(
        c.cmds(&[
            "TS.CREATE",
            "ts:on_dup",
            "DUPLICATE_POLICY",
            "BLOCK",
            "IGNORE",
            "1000",
            "5.0"
        ])
        .as_str(),
        "OK"
    );
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:on_dup", "1000", "10.0"]).as_int(),
        1000
    );
    // With ON_DUPLICATE LAST, ignore check runs and suppresses the duplicate
    assert_eq!(
        c.cmds(&[
            "TS.ADD",
            "ts:on_dup",
            "1000",
            "10.0",
            "ON_DUPLICATE",
            "LAST"
        ])
        .as_int(),
        1000
    );
}

#[test]
fn test_ts_madd_with_ignore() {
    let port = start_server();
    let mut c = Conn::connect(port);

    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:m1", "IGNORE", "1000", "1.0"])
            .as_str(),
        "OK"
    );
    assert_eq!(c.cmds(&["TS.CREATE", "ts:m2"]).as_str(), "OK");

    assert_eq!(c.cmds(&["TS.ADD", "ts:m1", "1000", "10.0"]).as_int(), 1000);
    assert_eq!(c.cmds(&["TS.ADD", "ts:m2", "1000", "10.0"]).as_int(), 1000);

    // TS.MADD: ts:m1 within ignore limits (delta_t=500, delta_v=0.5) -> ignored, replies 1000
    // ts:m2 has no ignore -> added, replies 1500
    let res = c.cmds(&["TS.MADD", "ts:m1", "1500", "10.5", "ts:m2", "1500", "10.5"]);
    assert_eq!(res.as_array()[0].as_int(), 1000);
    assert_eq!(res.as_array()[1].as_int(), 1500);

    // Check sample counts via TS.RANGE
    let r1 = c.cmds(&["TS.RANGE", "ts:m1", "-", "+"]);
    assert_eq!(r1.as_array().len(), 1);
    let r2 = c.cmds(&["TS.RANGE", "ts:m2", "-", "+"]);
    assert_eq!(r2.as_array().len(), 2);
}

#[test]
fn test_ts_ignore_persistence_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let spawn = |port: u16| {
        std::process::Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(dir.path())
            .args([
                "--port",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
                "--dir",
                dir.path().to_str().unwrap(),
            ])
            .spawn()
            .unwrap()
    };
    let (mut child, port) = common::start_verified(&spawn);

    let mut c = Conn::connect(port);
    assert_eq!(
        c.cmds(&["TS.CREATE", "ts:restart", "IGNORE", "5000", "2.5"])
            .as_str(),
        "OK"
    );
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:restart", "1000", "10.0"]).as_int(),
        1000
    );
    assert_eq!(c.cmds(&["SAVE"]).as_str(), "OK");
    drop(c);
    let _ = child.kill();
    let _ = child.wait();

    let (mut child, port, _) = common::restart_verified(&spawn, port);

    let mut c = Conn::connect(port);
    let info = c.cmds(&["TS.INFO", "ts:restart"]);
    let arr = info.as_array();
    let time_diff_idx = arr
        .iter()
        .position(|item| item.is_named(b"ignoreMaxTimeDiff"))
        .unwrap();
    assert_eq!(arr[time_diff_idx + 1].as_int(), 5000);
    let val_diff_idx = arr
        .iter()
        .position(|item| item.is_named(b"ignoreMaxValDiff"))
        .unwrap();
    assert_eq!(arr[val_diff_idx + 1].as_f64(), 2.5);

    // Ignored sample after restart
    assert_eq!(
        c.cmds(&["TS.ADD", "ts:restart", "2000", "11.0"]).as_int(),
        1000
    );
    let _ = child.kill();
    let _ = child.wait();
}

/// Through the AOF: a sample `IGNORE` left out is not logged, a write after
/// it (on the same thread: one worker) is, and the settings come back from
/// the log and from a rewrite of it. The server's own I/O loop, so io_uring
/// on Linux.
#[test]
fn test_ts_ignore_through_the_aof_and_its_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let start = |port: u16| {
        std::process::Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(dir.path())
            .args([
                "--port",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
                "--dir",
                dir.path().to_str().unwrap(),
                "--threads",
                "1",
                "--appendonly",
                "yes",
                "--appendfsync",
                "always",
            ])
            .spawn()
            .unwrap()
    };
    let ignore_settings = |c: &mut Conn| {
        let info = c.cmds(&["TS.INFO", "s"]);
        let arr = info.as_array();
        let at = |name: &[u8]| arr.iter().position(|item| item.is_named(name)).unwrap();
        (
            arr[at(b"ignoreMaxTimeDiff") + 1].as_int(),
            arr[at(b"ignoreMaxValDiff") + 1].as_f64(),
        )
    };

    let (mut child, port) = common::start_verified(&start);
    let mut c = Conn::connect(port);
    assert_eq!(
        c.cmds(&["TS.CREATE", "s", "IGNORE", "1000", "1.0"])
            .as_str(),
        "OK"
    );
    assert_eq!(c.cmds(&["TS.ADD", "s", "1000", "10"]).as_int(), 1000);
    assert_eq!(c.cmds(&["TS.ADD", "s", "1500", "10.5"]).as_int(), 1000);
    assert_eq!(c.cmds(&["SET", "after", "v"]).as_str(), "OK");
    let _ = child.kill();
    let _ = child.wait();

    let (mut child, port, _) = common::restart_verified(&start, port);
    let mut c = Conn::connect(port);
    assert_eq!(c.cmds(&["GET", "after"]).as_str(), "v");
    let range = c.cmds(&["TS.RANGE", "s", "-", "+"]);
    assert_eq!(range.as_array().len(), 1, "{range:?}");
    assert_eq!(ignore_settings(&mut c), (1000, 1.0));

    // A rewrite writes the series whole, with its settings.
    assert_eq!(
        c.cmds(&["TS.ALTER", "s", "IGNORE", "2000", "2.5"]).as_str(),
        "OK"
    );
    c.cmds(&["BGREWRITEAOF"]);
    for _ in 0..200 {
        let info = c.cmds(&["INFO", "persistence"]);
        if info.as_str().contains("aof_rewrite_in_progress:0")
            && !info.as_str().contains("aof_rewrite_scheduled:1")
        {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();

    let (mut child, port, _) = common::restart_verified(&start, port);
    let mut c = Conn::connect(port);
    assert_eq!(ignore_settings(&mut c), (2000, 2.5));
    assert_eq!(c.cmds(&["TS.ADD", "s", "2500", "12"]).as_int(), 1000);
    assert_eq!(c.cmds(&["GET", "after"]).as_str(), "v");
    let _ = child.kill();
    let _ = child.wait();
}
