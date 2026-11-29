#![allow(clippy::disallowed_methods)]
// Server-level tests for GEOSHAPE fields (#1096): FT.CREATE, HSET, JSON,
// FT.SEARCH (WITHIN, CONTAINS, INTERSECTS, DISJOINT), FT.INFO refusals,
// FT.ALTER backfill, snapshot persistence, and AOF replay.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let stream = (0..40)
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

    fn cmds(&mut self, args: &[&str]) -> RespValue {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.cmd(&args)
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
            _ => panic!("unexpected RESP line: {line:?}"),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug)]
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
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap_or(""),
            _ => "",
        }
    }

    fn as_int(&self) -> i64 {
        match self {
            RespValue::Int(n) => *n,
            RespValue::Bulk(b) => std::str::from_utf8(b).unwrap_or("0").parse().unwrap_or(0),
            _ => 0,
        }
    }

    fn as_array(&self) -> &[RespValue] {
        match self {
            RespValue::Array(v) => v,
            _ => &[],
        }
    }
}

struct Server {
    child: Child,
    port: u16,
    _owned_dir: Option<TempDir>,
}

impl Server {
    fn start(dir: Option<&str>, aof: bool) -> Self {
        let owned_dir = dir.is_none().then(|| TempDir::new("srv"));
        let work_dir = dir
            .unwrap_or_else(|| owned_dir.as_ref().unwrap().str())
            .to_string();
        let conf_path = PathBuf::from(&work_dir).join("kividb.conf");
        if !conf_path.exists() {
            std::fs::write(&conf_path, "").unwrap();
        }
        let port = common::free_port();
        let (child, port, _) = common::restart_verified(
            |p| {
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_kividb"));
                cmd.current_dir(&work_dir).args([
                    "--port",
                    &p.to_string(),
                    "--bind",
                    "127.0.0.1",
                    "--threads",
                    "2",
                    "--loglevel",
                    "error",
                    "--configfile",
                    "kividb.conf",
                ]);
                if aof {
                    cmd.args(["--aof"]);
                }
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            },
            port,
        );
        Self {
            child,
            port,
            _owned_dir: owned_dir,
        }
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn shutdown(mut self, mut c: Conn) {
        let _ = c.stream.write_all(b"*1\r\n$8\r\nSHUTDOWN\r\n");
        let _ = self.child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn keys(r: &RespValue) -> Vec<String> {
    let arr = r.as_array();
    assert!(!arr.is_empty(), "not a search reply: {r:?}");
    let mut keys: Vec<String> = arr[1..].iter().map(|k| k.as_str().to_string()).collect();
    keys.sort();
    assert_eq!(arr[0].as_int(), keys.len() as i64, "{r:?}");
    keys
}

fn search(c: &mut Conn, index: &str, query: &str, extra: &[&str]) -> Vec<String> {
    let mut args = vec!["FT.SEARCH", index, query];
    args.extend_from_slice(extra);
    args.extend(["NOCONTENT", "DIALECT", "3", "LIMIT", "0", "10000"]);
    keys(&c.cmds(&args))
}

fn info_failures(c: &mut Conn, index: &str) -> (i64, i64) {
    let r = c.cmds(&["FT.INFO", index]);
    let arr = r.as_array();
    let get = |name: &str| {
        arr.chunks(2)
            .find(|pair| pair[0].as_str() == name)
            .map(|pair| pair[1].as_int())
            .unwrap_or(0)
    };
    (get("num_docs"), get("hash_indexing_failures"))
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("kividb-geoshape-{tag}-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn str(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn geoshape_hash_predicates_refusals_and_alter() {
    let srv = Server::start(None, false);
    let mut c = srv.conn();

    // FT.CREATE with GEOSHAPE FLAT followed by another field (verifies FLAT is not read as field name).
    assert_eq!(
        c.cmds(&[
            "FT.CREATE",
            "i",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "d:",
            "SCHEMA",
            "g",
            "GEOSHAPE",
            "FLAT",
            "n",
            "TEXT",
        ])
        .as_str(),
        "OK"
    );

    assert_eq!(
        c.cmds(&["HSET", "d:1", "g", "POINT(5 5)", "n", "inside"])
            .as_int(),
        2
    );
    assert_eq!(
        c.cmds(&["HSET", "d:2", "g", "POINT(15 5)", "n", "outside"])
            .as_int(),
        2
    );
    assert_eq!(
        c.cmds(&[
            "HSET",
            "d:3",
            "g",
            "POLYGON((2 2, 8 2, 8 8, 2 8, 2 2))",
            "n",
            "box"
        ])
        .as_int(),
        2
    );
    assert_eq!(
        c.cmds(&["HSET", "d:4", "g", "POINT(1 0)", "n", "onmls"])
            .as_int(),
        2
    );
    // Invalid WKT: refused and counted in FT.INFO.
    assert_eq!(
        c.cmds(&["HSET", "d:bad", "g", "NOT_WKT", "n", "bad"])
            .as_int(),
        2
    );
    assert_eq!(info_failures(&mut c, "i"), (4, 1));

    // Re-admit d:bad by writing a valid shape.
    assert_eq!(c.cmds(&["HSET", "d:bad", "g", "POINT(50 50)"]).as_int(), 0);
    assert_eq!(info_failures(&mut c, "i"), (5, 1));

    // WITHIN (PARAMS and inline).
    assert_eq!(
        search(
            &mut c,
            "i",
            "@g:[WITHIN $s]",
            &["PARAMS", "2", "s", "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))"],
        ),
        vec!["d:1", "d:3", "d:4"]
    );
    assert_eq!(
        search(
            &mut c,
            "i",
            "@g:[WITHIN POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))]",
            &[],
        ),
        vec!["d:1", "d:3", "d:4"]
    );

    // CONTAINS.
    assert_eq!(
        search(
            &mut c,
            "i",
            "@g:[CONTAINS $s]",
            &["PARAMS", "2", "s", "POINT(5 5)"]
        ),
        vec!["d:1", "d:3"]
    );

    // INTERSECTS against MULTILINESTRING.
    assert_eq!(
        search(
            &mut c,
            "i",
            "@g:[INTERSECTS $s]",
            &["PARAMS", "2", "s", "MULTILINESTRING((0 0, 2 0))"],
        ),
        vec!["d:4"]
    );

    // DISJOINT.
    assert_eq!(
        search(
            &mut c,
            "i",
            "@g:[DISJOINT $s]",
            &["PARAMS", "2", "s", "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))"],
        ),
        vec!["d:2", "d:bad"]
    );

    // Hole check: polygon covering half of a hole is NOT WITHIN.
    assert_eq!(
        c.cmds(&["HSET", "d:hole", "g", "POLYGON((0.5 5, 19 5, 5 6, 0.5 5))"])
            .as_int(),
        1
    );
    assert_eq!(
        search(
            &mut c,
            "i",
            "@g:[WITHIN $s]",
            &[
                "PARAMS",
                "2",
                "s",
                "POLYGON((0 0, 20 0, 20 20, 0 20, 0 0), (4 5, 5 6, 6 5, 5 4, 4 5))",
            ],
        ),
        vec!["d:2", "d:4"]
    );

    // SORTBY on GEOSHAPE returns an error.
    let sort_err = c.cmds(&["FT.SEARCH", "i", "*", "SORTBY", "g"]);
    assert!(matches!(sort_err, RespValue::Error(_)), "{sort_err:?}");

    // Query exceeding vertex limit returns an error.
    let mut big = String::from("LINESTRING(");
    for idx in 0..=kividb::geoshape::MAX_VERTICES {
        if idx > 0 {
            big.push(',');
        }
        big.push_str(&format!("{idx} 0"));
    }
    big.push(')');
    let big_err = c.cmds(&["FT.SEARCH", "i", "@g:[WITHIN $s]", "PARAMS", "2", "s", &big]);
    assert!(matches!(big_err, RespValue::Error(_)), "{big_err:?}");

    // FT.ALTER adds a second GEOSHAPE SPHERICAL field and backfills existing docs.
    assert_eq!(
        c.cmds(&["HSET", "d:1", "s2", "POINT(2.35 48.85)"]).as_int(),
        1
    );
    assert_eq!(c.cmds(&["HSET", "d:2", "s2", "POINT(200 10)"]).as_int(), 1);
    assert_eq!(
        c.cmds(&[
            "FT.ALTER",
            "i",
            "SCHEMA",
            "ADD",
            "s2",
            "GEOSHAPE",
            "SPHERICAL"
        ])
        .as_str(),
        "OK"
    );
    assert_eq!(
        search(
            &mut c,
            "i",
            "@s2:[WITHIN $s]",
            &[
                "PARAMS",
                "2",
                "s",
                "POLYGON((2 48, 3 48, 3 49, 2 49, 2 48))"
            ],
        ),
        vec!["d:1"]
    );
    // d:2 was refused during FT.ALTER backfill due to spherical out-of-range.
    assert_eq!(info_failures(&mut c, "i").1, 2);
}

#[test]
fn geoshape_json_single_and_array() {
    let srv = Server::start(None, false);
    let mut c = srv.conn();

    assert_eq!(
        c.cmds(&[
            "FT.CREATE",
            "j",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "doc:",
            "SCHEMA",
            "$.area",
            "AS",
            "area",
            "GEOSHAPE",
            "FLAT",
        ])
        .as_str(),
        "OK"
    );

    assert_eq!(
        c.cmds(&["JSON.SET", "doc:1", "$", r#"{"area":"POINT(5 5)"}"#])
            .as_str(),
        "OK"
    );
    assert_eq!(
        c.cmds(&[
            "JSON.SET",
            "doc:2",
            "$",
            r#"{"area":["POINT(20 20)","POINT(3 3)"]}"#,
        ])
        .as_str(),
        "OK"
    );
    assert_eq!(
        c.cmds(&["JSON.SET", "doc:bad", "$", r#"{"area":"BAD_WKT"}"#])
            .as_str(),
        "OK"
    );
    assert_eq!(info_failures(&mut c, "j"), (2, 1));

    assert_eq!(
        search(
            &mut c,
            "j",
            "@area:[WITHIN $s]",
            &["PARAMS", "2", "s", "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))"],
        ),
        vec!["doc:1", "doc:2"]
    );
}

#[test]
fn geoshape_snapshot_save_load_and_aof_replay() {
    // 1. Snapshot save and load.
    let snap_dir = TempDir::new("snap");
    let srv1 = Server::start(Some(snap_dir.str()), false);
    {
        let mut c = srv1.conn();
        assert_eq!(
            c.cmds(&[
                "FT.CREATE",
                "sidx",
                "ON",
                "HASH",
                "PREFIX",
                "1",
                "s:",
                "SCHEMA",
                "g",
                "GEOSHAPE",
                "FLAT",
            ])
            .as_str(),
            "OK"
        );
        assert_eq!(c.cmds(&["HSET", "s:1", "g", "POINT(4 4)"]).as_int(), 1);
        assert_eq!(c.cmds(&["SAVE"]).as_str(), "OK");
    }
    srv1.stop();

    let srv2 = Server::start(Some(snap_dir.str()), false);
    {
        let mut c = srv2.conn();
        assert_eq!(
            search(
                &mut c,
                "sidx",
                "@g:[WITHIN $s]",
                &["PARAMS", "2", "s", "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))"],
            ),
            vec!["s:1"]
        );
    }
    srv2.stop();

    // 2. AOF replay of FT.CREATE + HSET.
    let aof_dir = TempDir::new("aof");
    let srv3 = Server::start(Some(aof_dir.str()), true);
    let mut c3 = srv3.conn();
    assert_eq!(
        c3.cmds(&[
            "FT.CREATE",
            "aidx",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "a:",
            "SCHEMA",
            "g",
            "GEOSHAPE",
            "FLAT",
        ])
        .as_str(),
        "OK"
    );
    assert_eq!(c3.cmds(&["HSET", "a:1", "g", "POINT(6 6)"]).as_int(), 1);
    srv3.shutdown(c3);

    let srv4 = Server::start(Some(aof_dir.str()), true);
    {
        let mut c = srv4.conn();
        assert_eq!(
            search(
                &mut c,
                "aidx",
                "@g:[WITHIN $s]",
                &["PARAMS", "2", "s", "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))"],
            ),
            vec!["a:1"]
        );
    }
    srv4.stop();
}
