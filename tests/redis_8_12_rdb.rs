#![allow(clippy::disallowed_methods)]
// What Redis 8.12 writes that no earlier Redis does, read whole: from a file,
// a `DUMP` payload and a full sync, and followed in a master's stream.
//
// `fixtures/redis-8.12.2.rdb` was saved by redis:8.12.2 with
// `scripts/checks/rdb_812/make_fixture.py`, which wrote beside it what the
// server answered for each key (`fixtures/redis-8.12.2.json`): every bitmap's
// length, its count of set bits and an FNV-1a hash of its bytes (`DEBUG
// BITMAP-RAW`), the hashes and arrays as Redis reads them back, `DUMP`
// payloads, and Redis's replies to GETBIT, BITCOUNT, BITPOS and
// BITRANGEINTARRAY on each bitmap. It holds:
//
// - bitmaps kept as roaring containers (RDB type 33): sparse, in runs (with
//   and without the offset table), a bit container, values over many
//   containers, empty with a length, a string made one by `SETBIT`, others
//   made by `BITFIELD` and `BITOP`, one with a TTL, one 12.5 MB long;
// - hashes in template form: two by `HIMPORT` (a listpack, type 30), one by
//   `hash-min-template-entries` with long values (type 32), and the
//   templates (opcode 0xF2);
// - arrays (type 28): numbers, floats, strings, a far index, an insert
//   position, a ring;
// - a key blessed `NO-EVICT` (opcode 0xF1).

mod common;

use kividb::snapshot::{load_redis_rdb_from, load_redis_rdb_marked};
use kividb::types::KiviDBValue;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const FILE: &[u8] = include_bytes!("fixtures/redis-8.12.2.rdb");

fn expected() -> Value {
    serde_json::from_str(include_str!("fixtures/redis-8.12.2.json")).unwrap()
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn fnv1a64(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// A bitmap's bytes are what Redis had: its length, the bits set, their
/// hash, and the first runs of them.
fn assert_bitmap(key: &str, bytes: &[u8], want: &Value) {
    assert_eq!(bytes.len() as u64, want["len"].as_u64().unwrap(), "{key}");
    let count: u64 = bytes.iter().map(|b| u64::from(b.count_ones())).sum();
    assert_eq!(count, want["count"].as_u64().unwrap(), "{key}");
    assert_eq!(fnv1a64(bytes), want["fnv1a64"].as_str().unwrap(), "{key}");
    for run in want["runs"].as_array().unwrap() {
        let (from, to) = (run[0].as_u64().unwrap(), run[1].as_u64().unwrap());
        for bit in [from, to] {
            let byte = bytes[(bit / 8) as usize];
            assert_ne!(byte & (0x80 >> (bit % 8)), 0, "{key}: bit {bit}");
        }
    }
}

fn texted(
    map: std::collections::HashMap<kividb::store::Key, KiviDBValue>,
) -> std::collections::HashMap<String, KiviDBValue> {
    map.into_iter()
        .map(|(key, value)| (String::from_utf8(key.to_vec()).unwrap(), value))
        .collect()
}

#[test]
fn a_redis_8_12_2_file_loads_whole() {
    let want = expected();
    let (dbs, expiries, _) = load_redis_rdb_from(FILE).unwrap();
    let mut dbs = dbs.into_iter();
    let db = texted(dbs.next().unwrap());
    assert!(dbs.all(|db| db.is_empty()));
    let mut keys: Vec<&str> = db.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut all: Vec<String> = ["plain", "blessed", "hash:plain"]
        .iter()
        .map(|k| k.to_string())
        .collect();
    for kind in ["bitmaps", "hashes", "arrays"] {
        all.extend(want[kind].as_object().unwrap().keys().cloned());
    }
    all.sort_unstable();
    assert_eq!(keys, all);

    for (key, bitmap) in want["bitmaps"].as_object().unwrap() {
        let KiviDBValue::String(bytes) = &db[key] else {
            panic!("{key} is not a string");
        };
        assert_bitmap(key, bytes, bitmap);
        let at = expiries[0]
            .get(&kividb::store::Key::from(key.as_bytes().to_vec()))
            .map(|&at| at as i64)
            .unwrap_or(-1);
        assert_eq!(at, bitmap["pexpiretime"].as_i64().unwrap(), "{key}");
    }
    for (key, fields) in want["hashes"].as_object().unwrap() {
        let KiviDBValue::Hash(hash) = &db[key] else {
            panic!("{key} is not a hash");
        };
        let hash = hash.read();
        assert_eq!(hash.len(), fields.as_object().unwrap().len(), "{key}");
        for (field, value) in fields.as_object().unwrap() {
            assert_eq!(
                hash.get_bytes(field.as_bytes()),
                Some(value.as_str().unwrap().as_bytes()),
                "{key} {field}"
            );
        }
    }
    for (key, array) in want["arrays"].as_object().unwrap() {
        let KiviDBValue::Array(got) = &db[key] else {
            panic!("{key} is not an array");
        };
        let got = got.read();
        let items: Vec<(u64, String)> = got
            .entries
            .iter()
            .map(|(&i, v)| (i, String::from_utf8(v.to_vec()).unwrap()))
            .collect();
        let want_items: Vec<(u64, String)> = array["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| (i[0].as_u64().unwrap(), i[1].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(items, want_items, "{key}");
        assert_eq!(got.next_insert, array["next"].as_u64().unwrap(), "{key}");
    }
    assert!(matches!(&db["blessed"], KiviDBValue::String(v) if &v[..] == b"v"));
    // Kept out of eviction (0xF1): the mark is on that key alone.
    let (_, blessed) = load_redis_rdb_marked(FILE).unwrap();
    let marked: Vec<&[u8]> = blessed.iter().flatten().map(|k| k.as_ref()).collect();
    assert_eq!(marked, [&b"blessed"[..]]);
}

// A file cut short anywhere is refused, and a `DUMP` payload with any byte
// changed (and no checksum, which Redis allows) is refused or read, never a
// panic or an allocation the bytes do not justify.
#[test]
fn cut_or_altered_8_12_data_is_refused_and_nothing_panics() {
    for cut in (0..FILE.len() - 1).step_by(11) {
        assert!(load_redis_rdb_from(&FILE[..cut]).is_err(), "cut at {cut}");
    }
    let want = expected();
    for (key, hex) in want["dumps"].as_object().unwrap() {
        let payload = from_hex(hex.as_str().unwrap());
        let body = &payload[..payload.len() - 8];
        assert!(
            kividb::snapshot::restore_payload_checked(&payload).is_ok(),
            "{key}"
        );
        for at in 0..body.len() - 2 {
            for flip in [0x01u8, 0x40, 0xFF] {
                let mut bad = body.to_vec();
                bad[at] ^= flip;
                bad.extend_from_slice(&[0; 8]);
                let _ = kividb::snapshot::restore_payload_checked(&bad);
            }
        }
        for cut in 1..body.len() - 2 {
            let mut short = body[..cut].to_vec();
            short.extend_from_slice(&body[body.len() - 2..]);
            short.extend_from_slice(&[0; 8]);
            assert!(
                kividb::snapshot::restore_payload_checked(&short).is_err(),
                "{key} cut at {cut}"
            );
        }
    }
}

// ── Servers ──────────────────────────────────────────────────────────────────

fn kividb(dir: &Path, port: u16) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kividb"));
    cmd.current_dir(dir)
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--dir",
            dir.to_str().unwrap(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

struct Server(std::process::Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug, PartialEq)]
enum Reply {
    Int(i64),
    Bulk(Vec<u8>),
    Nil,
    Line(String),
    Error(String),
    Array(Vec<Reply>),
}

impl Reply {
    fn text(&self) -> String {
        match self {
            Reply::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
            Reply::Line(s) | Reply::Error(s) => s.clone(),
            Reply::Int(n) => n.to_string(),
            other => format!("{other:?}"),
        }
    }

    /// As the fixture writes Redis's reply: an integer, an array of them,
    /// or an error.
    fn matches(&self, want: &Value) -> bool {
        match (self, want) {
            (Reply::Int(n), Value::Number(w)) => w.as_i64() == Some(*n),
            (Reply::Array(items), Value::Array(w)) => {
                items.len() == w.len() && items.iter().zip(w).all(|(i, w)| i.matches(w))
            }
            (Reply::Error(e), Value::Object(w)) => w["error"].as_str() == Some(e.as_str()),
            _ => false,
        }
    }
}

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Conn {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let reader = BufReader::new(stream.try_clone().unwrap());
                return Conn { stream, reader };
            }
            assert!(Instant::now() < deadline, "no server on {port}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn cmd(&mut self, args: &[&[u8]]) -> Reply {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut out = format!("*{}\r\n", args.len()).into_bytes();
            for arg in args {
                out.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
                out.extend_from_slice(arg);
                out.extend_from_slice(b"\r\n");
            }
            self.stream.write_all(&out).unwrap();
            let reply = self.read();
            if !matches!(&reply, Reply::Error(e) if e.starts_with("LOADING"))
                || Instant::now() >= deadline
            {
                return reply;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn cmds(&mut self, args: &[&str]) -> Reply {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.cmd(&args)
    }

    fn read(&mut self) -> Reply {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end();
        let rest = &line[1..];
        match line.as_bytes()[0] {
            b'+' => Reply::Line(rest.to_string()),
            b'-' => Reply::Error(rest.to_string()),
            b':' => Reply::Int(rest.parse().unwrap()),
            b'$' if rest == "-1" => Reply::Nil,
            b'$' => {
                let len: usize = rest.parse().unwrap();
                let mut data = vec![0u8; len + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len);
                Reply::Bulk(data)
            }
            b'*' if rest == "-1" => Reply::Nil,
            b'*' => {
                let n: usize = rest.parse().unwrap();
                Reply::Array((0..n).map(|_| self.read()).collect())
            }
            other => panic!("unexpected reply {}: {line}", other as char),
        }
    }
}

/// A server holding the fixture, loaded at startup from `dump.rdb`.
fn server_with_the_file() -> (Server, Conn, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("dump.rdb"), FILE).unwrap();
    let path = dir.path().to_path_buf();
    let (child, port) = common::start_verified(|port| kividb(&path, port).spawn().unwrap());
    (Server(child), Conn::connect(port), dir)
}

// Each bitmap answers GETBIT, BITCOUNT, BITPOS and BITRANGEINTARRAY as Redis
// 8.12.2 answered them on the same key, and reads back as its bytes.
#[test]
fn bit_commands_answer_on_loaded_8_12_bitmaps_as_redis_does() {
    let want = expected();
    let (_server, mut c, _dir) = server_with_the_file();
    for check in want["commands"].as_array().unwrap() {
        let args: Vec<&str> = check[0]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let reply = c.cmds(&args);
        assert!(
            reply.matches(&check[1]),
            "{args:?}: {reply:?}, Redis {}",
            check[1]
        );
    }
    for (key, bitmap) in want["bitmaps"].as_object().unwrap() {
        let Reply::Bulk(bytes) = c.cmds(&["GET", key]) else {
            panic!("{key}: no string");
        };
        assert_bitmap(key, &bytes, bitmap);
        // One encoding here: a bitmap is a string (see docs/COMPATIBILITY.md).
        assert_eq!(c.cmds(&["TYPE", key]).text(), "string", "{key}");
    }
    assert_eq!(
        c.cmds(&["PEXPIRETIME", "bm:ttl"]),
        Reply::Int(4_102_444_800_000)
    );
    for (key, fields) in want["hashes"].as_object().unwrap() {
        for (field, value) in fields.as_object().unwrap() {
            assert_eq!(
                c.cmds(&["HGET", key, field]).text(),
                value.as_str().unwrap(),
                "{key} {field}"
            );
        }
    }
    for (key, array) in want["arrays"].as_object().unwrap() {
        for item in array["items"].as_array().unwrap() {
            let index = item[0].as_u64().unwrap().to_string();
            assert_eq!(
                c.cmds(&["ARGET", key, &index]).text(),
                item[1].as_str().unwrap(),
                "{key} {index}"
            );
        }
        assert_eq!(
            c.cmds(&["ARNEXT", key]),
            Reply::Int(array["next"].as_i64().unwrap()),
            "{key}"
        );
    }
    assert_eq!(c.cmds(&["GET", "blessed"]).text(), "v");
    assert_blessed(&mut c);
}

/// The fixture's key `blessed` (opcode 0xF1) is kept out of eviction, and
/// no other key is.
fn assert_blessed(c: &mut Conn) {
    assert_eq!(
        c.cmds(&["BLESS", "GET", "blessed"]),
        Reply::Array(vec![Reply::Bulk(b"NO-EVICT".to_vec())])
    );
    assert_eq!(
        c.cmds(&["BLESS", "GET", "plain"]),
        Reply::Array(Vec::new())
    );
}

// `RESTORE` of what Redis 8.12.2 `DUMP`ed: each value as the file has it.
// A hash in template form travels so in a `DUMP` payload with its names
// (types 29 and 31); `HIMPORT` reaches a replica as such a `RESTORE`.
#[test]
fn restore_reads_8_12_payloads() {
    let want = expected();
    let (_server, mut c, _dir) = server_with_the_file();
    for (key, hex) in want["dumps"].as_object().unwrap() {
        let payload = from_hex(hex.as_str().unwrap());
        let copy = format!("copy:{key}");
        let reply = c.cmd(&[b"RESTORE", copy.as_bytes(), b"0", &payload]);
        assert_eq!(reply, Reply::Line("OK".into()), "{key}");
        // A hash's `DUMP` lists its fields in the order the hash keeps
        // them, which two equal hashes need not share: compare the fields.
        let read = if c.cmds(&["TYPE", key]).text() == "hash" {
            "HGETALL"
        } else {
            "DUMP"
        };
        let mut loaded = c.cmds(&[read, key]);
        let mut copied = c.cmds(&[read, &copy]);
        for reply in [&mut loaded, &mut copied] {
            if let Reply::Array(items) = reply {
                let mut pairs: Vec<_> = items.chunks(2).map(|p| format!("{p:?}")).collect();
                pairs.sort();
                *reply = Reply::Line(pairs.join(","));
            }
        }
        assert_eq!(loaded, copied, "{key}: not the value the file loaded");
    }
}

// A replica of a Redis 8.12 master: the full sync holds every kind above,
// and then comes the stream a redis:8.12.2 master sent a replica, as it
// came (`make_fixture.py` takes it): `BITCONVERT` in a `MULTI` before the
// `SETBIT` or `BITFIELD` that makes a bitmap of a string or a new key,
// `BITROAROP` for a `BITOP` over plain strings, `BITOP` over bitmaps, and
// `HIMPORT` as `RESTORE`s of template hashes, one then given a field TTL.
// Each key ends as it ended on the master, and the link stays up, with
// either I/O model.
#[test]
fn a_replica_follows_an_8_12_master_through_its_bitmap_commands() {
    replica_follows_an_8_12_master("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_replica_follows_an_8_12_master_through_its_bitmap_commands_uring() {
    replica_follows_an_8_12_master("uring");
}

const STREAM: &[u8] = include_bytes!("fixtures/redis-8.12.2-stream.resp");

fn replica_follows_an_8_12_master(io_model: &str) {
    let want = expected();
    let listener = std::net::TcpListener::bind(("127.0.0.1", common::free_port())).unwrap();
    let master_port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(5) {
            let Ok(stream) = stream else { continue };
            std::thread::spawn(move || fake_master(stream, FILE, STREAM));
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let (child, port) = common::start_verified(|port| {
        kividb(&path, port)
            .args(["--io-model", io_model])
            .spawn()
            .unwrap()
    });
    let _replica = Server(child);
    let mut c = Conn::connect(port);
    assert_eq!(
        c.cmds(&["REPLICAOF", "127.0.0.1", &master_port.to_string()]),
        Reply::Line("OK".into())
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while c.cmds(&["GET", "s:done"]) != Reply::Bulk(b"1".to_vec()) {
        assert!(Instant::now() < deadline, "the stream was not applied");
        std::thread::sleep(Duration::from_millis(100));
    }
    // The full sync.
    let Reply::Bulk(sparse) = c.cmds(&["GET", "bm:sparse"]) else {
        panic!("bm:sparse");
    };
    assert_bitmap("bm:sparse", &sparse, &want["bitmaps"]["bm:sparse"]);
    assert_eq!(
        c.cmds(&["HGET", "tmpl:big", "field3"]).text(),
        format!("{}3", "v".repeat(70))
    );
    assert_eq!(c.cmds(&["ARGET", "arr:mixed", "1"]).text(), "3.5");
    assert_blessed(&mut c);
    // The stream: each key as the master had it.
    let keys = want["stream"].as_object().unwrap();
    assert!(keys.len() >= 15);
    for (key, held) in keys {
        match held["type"].as_str().unwrap() {
            "bitmap" | "string" => assert_eq!(
                c.cmds(&["GET", key]),
                Reply::Bulk(from_hex(held["value"].as_str().unwrap())),
                "{key}"
            ),
            "hash" => {
                for (field, value) in held["value"].as_object().unwrap() {
                    assert_eq!(
                        c.cmds(&["HGET", key, field]).text(),
                        value[0].as_str().unwrap(),
                        "{key} {field}"
                    );
                    assert_eq!(
                        c.cmds(&["HPEXPIRETIME", key, "FIELDS", "1", field]),
                        Reply::Array(vec![Reply::Int(value[1].as_i64().unwrap())]),
                        "{key} {field}"
                    );
                }
            }
            other => panic!("{key}: a {other}"),
        }
    }
    let info = c.cmds(&["INFO", "replication"]).text();
    assert!(info.contains("master_link_status:up"), "{info}");
}

// A roaring bitmap takes its whole length here: a `RESTORE` of one is held
// to `maxmemory` by it, before any of it is made.
#[test]
fn restore_of_an_8_12_bitmap_is_held_to_maxmemory() {
    // Type 33: a length, then a roaring payload with no buckets.
    let bitmap = |len: u32| {
        let mut p = vec![33u8, 0x80];
        p.extend(len.to_be_bytes());
        p.push(8);
        p.extend([0u8; 8]);
        p.extend(17u16.to_le_bytes());
        p.extend([0u8; 8]);
        p
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let (child, port) = common::start_verified(|port| {
        kividb(&path, port)
            .args(["--maxmemory", "32mb"])
            .spawn()
            .unwrap()
    });
    let _server = Server(child);
    let mut c = Conn::connect(port);
    let reply = c.cmd(&[b"RESTORE", b"big", b"0", &bitmap(64 << 20)]);
    assert!(
        matches!(&reply, Reply::Error(e) if e.starts_with("OOM")),
        "{reply:?}"
    );
    assert_eq!(c.cmds(&["EXISTS", "big"]), Reply::Int(0));
    let reply = c.cmd(&[b"RESTORE", b"small", b"0", &bitmap(1 << 20)]);
    assert_eq!(reply, Reply::Line("OK".into()));
    assert_eq!(c.cmds(&["STRLEN", "small"]), Reply::Int(1 << 20));
}

/// A server started on `file` as its `dump.rdb` with `args`, which is to
/// refuse it: what it logged before it stopped.
fn refused_at_start(file: &[u8], args: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("dump.rdb"), file).unwrap();
    let log = dir.path().join("log");
    let mut child = kividb(dir.path(), common::free_port())
        .args(args)
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the server did not refuse the file");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::read_to_string(log).unwrap()
}

// A file whose bitmaps take more than `maxmemory` at their whole length is
// refused, naming the key where they went past (bm:far is 12.5 MB here).
#[test]
fn a_file_whose_bitmaps_exceed_maxmemory_is_refused() {
    let log = refused_at_start(FILE, &["--maxmemory", "8mb"]);
    assert!(log.contains("at the key bm:far"), "{log}");
    assert!(log.contains("maxmemory"), "{log}");
}

// A template's names are kept in each hash that names it: a 1 MB name in
// 100 small hashes is 100 MB here, from a file of about 1 MB.
#[test]
fn a_file_whose_template_names_exceed_maxmemory_is_refused() {
    let name = vec![b'n'; 1 << 20];
    let mut body = vec![0xF2u8, 1, 1, 0x80];
    body.extend((name.len() as u32).to_be_bytes());
    body.extend(&name);
    for i in 0..100 {
        let key = format!("h{i:02}");
        body.push(32);
        body.push(key.len() as u8);
        body.extend(key.as_bytes());
        body.extend([1u8, 1, b'v']);
    }
    let mut file = b"REDIS0017".to_vec();
    file.extend([0xFE, 0]);
    file.extend(body);
    file.push(0xFF);
    file.extend([0u8; 8]);
    let log = refused_at_start(&file, &["--maxmemory", "50mb"]);
    assert!(log.contains("at the key h"), "{log}");
    assert!(log.contains("template"), "{log}");
}

/// A master that answers the handshake and `PSYNC` with a full
/// resynchronisation carrying `payload`, then sends `tail` and stays silent.
fn fake_master(stream: TcpStream, payload: &[u8], tail: &[u8]) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut stream = stream;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let Some(count) = line.trim_end().strip_prefix('*') else {
            continue;
        };
        let count: usize = count.parse().unwrap_or(0);
        let mut args = Vec::new();
        for _ in 0..count {
            let mut header = String::new();
            reader.read_line(&mut header).unwrap();
            let len: usize = header.trim_end()[1..].parse().unwrap();
            let mut data = vec![0u8; len + 2];
            reader.read_exact(&mut data).unwrap();
            args.push(String::from_utf8_lossy(&data[..len]).to_ascii_uppercase());
        }
        let reply: Vec<u8> = match args.first().map(String::as_str) {
            Some("PING") => b"+PONG\r\n".to_vec(),
            Some("PSYNC") | Some("SYNC") => {
                let mut out = format!("+FULLRESYNC {} 0\r\n${}\r\n", "0".repeat(40), payload.len())
                    .into_bytes();
                out.extend_from_slice(payload);
                out.extend_from_slice(tail);
                out
            }
            // REPLCONF ACK goes unanswered, as a master leaves it.
            Some("REPLCONF") if args.get(1).map(String::as_str) == Some("ACK") => continue,
            _ => b"+OK\r\n".to_vec(),
        };
        if stream.write_all(&reply).is_err() {
            return;
        }
    }
}
