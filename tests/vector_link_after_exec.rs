#![allow(clippy::disallowed_methods)]
// tests/vector_link_after_exec.rs
//
// With no HNSW helper thread (`search-index-threads 0`), a vector written
// while its thread holds the command gate alone (an `HSET` in `EXEC`) waits
// in its graph's backlog, where every search measures it, and that thread
// links it once it has opened the gate again, before the `EXEC` replies
// (`command_gate::after_alone`, `backlog::link_after_alone`).
//
// One client writes in `MULTI`/`EXEC`: new keys, and keys written before.
// After each reply, `FT.INFO` shows nothing waiting in the backlog, and a
// KNN for each vector it wrote, and a filtered KNN, find its key. Another
// client runs KNN, filtered KNN and `DEL` of the same keys beside it.
//
// Many documents round one point hold a vector field past its time (active
// expiry off, so the field stays, and its vector in the graph): a KNN near
// that point leaves them out, asks the graph for more, and then measures
// every vector (`FilteredKnn::offer_every`). Half the writer's vectors are
// written in among them. Many documents round another point are past their
// time themselves: a KNN there leaves them out the same way, the first
// time; a document past its time that a search meets leaves the index. At
// the end, every key that holds a vector is found by a KNN for it.
//
// A key is judged by what the server holds: a KNN that does not find a key
// is an error only if the key still holds the vector searched for (the
// other client may have deleted it meanwhile; only the writer writes).

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

mod common;
use common::start_verified;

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
            other => panic!("not an array: {other:?}"),
        }
    }

    fn text(&self) -> String {
        match self {
            V::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
            V::Simple(s) => s.clone(),
            other => panic!("not a string: {other:?}"),
        }
    }
}

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(20);
        let stream = loop {
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                break stream;
            }
            assert!(Instant::now() < deadline, "no server on {port}");
            thread::sleep(Duration::from_millis(20));
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    fn encode(buf: &mut Vec<u8>, args: &[&[u8]]) {
        buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg);
            buf.extend_from_slice(b"\r\n");
        }
    }

    fn raw(&mut self, args: &[&[u8]]) -> V {
        let mut buf = Vec::new();
        Self::encode(&mut buf, args);
        self.stream.write_all(&buf).unwrap();
        self.read()
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.raw(&args)
    }

    fn ok(&mut self, args: &[&str]) {
        assert_eq!(self.cmd(args), V::Simple("OK".into()), "{args:?}");
    }

    /// Several commands in one write, and their replies.
    fn pipeline(&mut self, commands: &[Vec<Vec<u8>>]) -> Vec<V> {
        let mut buf = Vec::new();
        for args in commands {
            let args: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
            Self::encode(&mut buf, &args);
        }
        self.stream.write_all(&buf).unwrap();
        commands.iter().map(|_| self.read()).collect()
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
                let count: i64 = line[1..].parse().unwrap();
                if count < 0 {
                    return V::Nil;
                }
                V::Array((0..count).map(|_| self.read()).collect())
            }
            _ => panic!("unexpected RESP: {line:?}"),
        }
    }

    /// A field of `FT.INFO idx`.
    fn ft_info(&mut self, field: &str) -> String {
        let info = self.cmd(&["FT.INFO", "idx"]);
        info.arr()
            .chunks(2)
            .find(|pair| pair[0].text() == field)
            .map(|pair| pair[1].text())
            .unwrap_or_else(|| panic!("no {field} in FT.INFO"))
    }
}

/// A server process in a directory of its own.
struct Server {
    dir: PathBuf,
    port: u16,
    child: Child,
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let io_model = std::env::var("KIVIDB_TEST_IO_MODEL").ok();
        let (child, port) = start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(&dir)
                .args([
                    "--port",
                    &port.to_string(),
                    "--bind",
                    "127.0.0.1",
                    "--configfile",
                    "kividb.conf",
                ])
                .args(io_model.iter().flat_map(|m| ["--io-model", m.as_str()]))
                .args(extra)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(dir.join("server.log")).unwrap())
                .spawn()
                .expect("could not start kividb")
        });
        Server { dir, port, child }
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// xorshift64: the same numbers on every run.
struct Rng(u64);

impl Rng {
    fn step(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// From -1 to 1.
    fn unit(&mut self) -> f32 {
        (self.step() % 20_001) as f32 / 10_000.0 - 1.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.step() % n as u64) as usize
    }
}

const DIM: usize = 4;
/// Documents written before the writer starts: past `HERE_BELOW` (1,000),
/// so that a vector written in an `EXEC` is not linked where it is written.
const PRELOADED: usize = 1_200;
/// Documents within [`CLOSE`] of [`NEAR`] whose vector field is past its
/// time, and as many within [`CLOSE`] of [`FAR`] past their time.
const GONE: usize = 150;
/// `EXEC`s of the writer, each of [`PER_EXEC`] `HSET`s.
const ROUNDS: usize = 100;
const PER_EXEC: usize = 4;
/// The point the documents with a vector field past its time are near, and
/// half the writer's vectors.
const NEAR: [f32; DIM] = [0.5, 0.5, 0.5, 0.5];
/// The point the documents past their time are near.
const FAR: [f32; DIM] = [-0.5, -0.5, -0.5, -0.5];
/// How far from its point, on each axis, a document written there is.
const CLOSE: f32 = 0.001;

fn blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Within [`CLOSE`] of `point` on each axis, or anywhere.
fn vector(rng: &mut Rng, point: Option<[f32; DIM]>) -> Vec<u8> {
    let v: Vec<f32> = match point {
        Some(point) => point.iter().map(|x| x + rng.unit() * CLOSE).collect(),
        None => (0..DIM).map(|_| rng.unit()).collect(),
    };
    blob(&v)
}

fn hset(key: &str, v: &[u8]) -> Vec<Vec<u8>> {
    vec![
        b"HSET".to_vec(),
        key.as_bytes().to_vec(),
        b"v".to_vec(),
        v.to_vec(),
        b"t".to_vec(),
        b"a".to_vec(),
    ]
}

/// The keys of a KNN 10 for `v`, nearest first: of every document, or of
/// those the TAG filter matches.
fn knn(c: &mut Conn, v: &[u8], filtered: bool) -> Vec<String> {
    let query: &[u8] = if filtered {
        b"@t:{a}=>[KNN 10 @v $q EF_RUNTIME 4000]"
    } else {
        b"*=>[KNN 10 @v $q EF_RUNTIME 4000]"
    };
    let reply = c.raw(&[
        b"FT.SEARCH",
        b"idx",
        query,
        b"PARAMS",
        b"2",
        b"q",
        v,
        b"NOCONTENT",
        b"LIMIT",
        b"0",
        b"10",
        b"DIALECT",
        b"2",
    ]);
    reply.arr()[1..].iter().map(V::text).collect()
}

/// A KNN for `v` finds `key`, unless `key` now holds another vector or none.
fn check_found(c: &mut Conn, key: &str, v: &[u8], filtered: bool, who: &str) {
    let found = knn(c, v, filtered);
    if found.iter().any(|k| k == key) {
        return;
    }
    let held = c.raw(&[b"HGET", key.as_bytes(), b"v"]);
    assert_ne!(
        held,
        V::Bulk(v.to_vec()),
        "{who}: a KNN (filtered: {filtered}) for the vector {key} holds found {found:?}"
    );
}

/// The vectors the writer has had answered, by key, and the keys in the
/// order they were first written (to pick from).
#[derive(Default)]
struct Answered {
    keys: Vec<String>,
    vectors: HashMap<String, Vec<u8>>,
}

impl Answered {
    fn put(&mut self, key: &str, v: Vec<u8>) {
        if self.vectors.insert(key.to_string(), v).is_none() {
            self.keys.push(key.to_string());
        }
    }

    fn pick(&self, rng: &mut Rng) -> (String, Vec<u8>) {
        let key = &self.keys[rng.below(self.keys.len())];
        (key.clone(), self.vectors[key].clone())
    }
}

#[test]
fn a_vector_written_in_exec_is_linked_before_the_reply() {
    let s = Server::start(&[
        "--threads",
        "2",
        "--search-index-threads",
        "0",
        "--enable-debug-command",
        "yes",
    ]);
    let mut c = s.conn();
    c.ok(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "4",
        "d:",
        "w:",
        "g:",
        "x:",
        "SCHEMA",
        "v",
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
        "8",
        "EF_CONSTRUCTION",
        "32",
        "t",
        "TAG",
    ]);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let answered = Arc::new(Mutex::new(Answered::default()));

    // Written one by one, outside a transaction: each linked as it is written.
    let mut writes = Vec::new();
    for i in 0..PRELOADED {
        let key = format!("d:{i}");
        let v = vector(&mut rng, None);
        writes.push(hset(&key, &v));
        answered.lock().unwrap().put(&key, v);
    }
    for chunk in writes.chunks(200) {
        for reply in c.pipeline(chunk) {
            assert!(matches!(reply, V::Int(_)), "{reply:?}");
        }
    }
    // Close round `NEAR`, documents whose vector field is past its time,
    // and close round `FAR`, documents past their time: nothing deletes
    // either while active expiry is off.
    c.ok(&["DEBUG", "SET-ACTIVE-EXPIRE", "0"]);
    let mut gone = Vec::new();
    for i in 0..GONE {
        let key = format!("g:{i}");
        gone.push(hset(&key, &vector(&mut rng, Some(NEAR))));
        gone.push(
            ["HPEXPIRE", &key, "1", "FIELDS", "1", "v"]
                .iter()
                .map(|a| a.as_bytes().to_vec())
                .collect(),
        );
        let key = format!("x:{i}");
        gone.push(hset(&key, &vector(&mut rng, Some(FAR))));
        gone.push(vec![b"PEXPIRE".to_vec(), key.into_bytes(), b"1".to_vec()]);
    }
    for reply in c.pipeline(&gone) {
        assert!(
            matches!(&reply, V::Int(1 | 2)) || reply == V::Array(vec![V::Int(1)]),
            "{reply:?}"
        );
    }
    thread::sleep(Duration::from_millis(20));
    assert_eq!(c.ft_info("hnsw_backlog"), "0");

    let done = Arc::new(AtomicBool::new(false));
    let searcher = {
        let (port, answered, done) = (s.port, Arc::clone(&answered), Arc::clone(&done));
        thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut rng = Rng(0x2545_F491_4F6C_DD1D);
            let mut searches = 0usize;
            while !done.load(Ordering::SeqCst) {
                match rng.below(10) {
                    0 => {
                        let (key, _) = answered.lock().unwrap().pick(&mut rng);
                        let deleted = c.cmd(&["DEL", &key]);
                        assert!(matches!(deleted, V::Int(0 | 1)), "{deleted:?}");
                    }
                    1 | 2 => {
                        // Next to the documents left out: none of them
                        // shown.
                        for (point, left_out) in [(NEAR, "g:"), (FAR, "x:")] {
                            for filtered in [false, true] {
                                let found = knn(&mut c, &blob(&point), filtered);
                                assert!(
                                    found.iter().all(|k| !k.starts_with(left_out)),
                                    "a document left out was shown \
                                     (filtered: {filtered}): {found:?}"
                                );
                            }
                        }
                    }
                    n => {
                        let (key, v) = answered.lock().unwrap().pick(&mut rng);
                        check_found(&mut c, &key, &v, n % 2 == 0, "the searcher");
                    }
                }
                searches += 1;
            }
            searches
        })
    };

    let mut next_new = 0usize;
    for round in 0..ROUNDS {
        // Half new keys, half keys written before; half in among the
        // documents past their time, where a KNN measures every vector.
        let mut batch: Vec<(String, Vec<u8>)> = Vec::new();
        for i in 0..PER_EXEC {
            let key = if i % 2 == 0 {
                next_new += 1;
                format!("w:{next_new}")
            } else {
                answered.lock().unwrap().pick(&mut rng).0
            };
            if batch.iter().any(|(k, _)| *k == key) {
                continue;
            }
            let near = (round + i) % 2 == 0;
            let v = vector(&mut rng, near.then_some(NEAR));
            batch.push((key, v));
        }
        let mut commands = vec![vec![b"MULTI".to_vec()]];
        commands.extend(batch.iter().map(|(key, v)| hset(key, v)));
        commands.push(vec![b"EXEC".to_vec()]);
        let replies = c.pipeline(&commands);
        let exec = replies.last().unwrap();
        assert_eq!(exec.arr().len(), batch.len(), "{exec:?}");
        assert!(
            exec.arr().iter().all(|r| matches!(r, V::Int(_))),
            "{exec:?}"
        );
        // Linked before the reply: nothing waits.
        assert_eq!(c.ft_info("hnsw_backlog"), "0", "round {round}");
        for (key, v) in &batch {
            answered.lock().unwrap().put(key, v.clone());
        }
        for (i, (key, v)) in batch.iter().enumerate() {
            check_found(&mut c, key, v, false, "the writer");
            if i == 0 {
                check_found(&mut c, key, v, true, "the writer");
            }
        }
    }
    done.store(true, Ordering::SeqCst);
    let searches = searcher.join().expect("the searcher");
    assert!(searches > 0);

    // Every key that holds a vector the writer wrote is found by a KNN for
    // it, and nothing waits.
    assert_eq!(c.ft_info("hnsw_backlog"), "0");
    let answered = answered.lock().unwrap();
    let mut checked = HashSet::new();
    for key in answered.keys.iter().filter(|k| k.starts_with("w:")) {
        checked.insert(key.clone());
    }
    for (i, key) in answered.keys.iter().enumerate() {
        if i % 10 == 0 {
            checked.insert(key.clone());
        }
    }
    let mut held = 0;
    for key in &checked {
        let V::Bulk(v) = c.raw(&[b"HGET", key.as_bytes(), b"v"]) else {
            continue;
        };
        held += 1;
        let found = knn(&mut c, &v, false);
        if !found.contains(key) {
            let filtered = knn(&mut c, &v, true);
            panic!(
                "{key}: a KNN for its vector found {found:?}; a filtered one {filtered:?}; \
                 backlog {}",
                c.ft_info("hnsw_backlog")
            );
        }
    }
    assert!(held > ROUNDS, "{held} keys hold a vector");
}
