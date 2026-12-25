#![allow(clippy::disallowed_methods)]
// tests/vector_writes_beside_knn.rs
//
// Vectors written while KNN searches keep every worker busy (`vector::beside`):
// the searches and the links of the written vectors run on threads of their
// own, and a write waits for neither.
//
// How long a write takes is counted in searches, not in time: with 16
// connections searching over one worker, a write that waits its turn behind
// them is answered after some 16 searches; one that does not, after one or
// two, on a machine of any speed.
//
// What the clients are told is checked beside the same load: a connection
// finds what it wrote, wrote over, or deleted as it left it, in its next
// search, whether written alone or in `MULTI`/`EXEC`, and at the end every
// vector is linked, and found by an exact search and, but for the few it does
// not reach (`graph_reaches`), by the graph.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
            V::Int(n) => n.to_string(),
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

/// The vectors' dimensions: a FLAT index is scanned, 32 of them in no time.
fn dim(algo: &str) -> usize {
    if algo == "FLAT" { 512 } else { 32 }
}
/// Documents every search measures (`HYBRID_POLICY ADHOC_BF`).
const DOCS: usize = 10_000;
const SEARCHERS: usize = 16;

/// The vector numbered `n`: the same on every run, no two alike.
fn vector(n: usize, dim: usize) -> Vec<u8> {
    let mut x = (n as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    (0..dim)
        .flat_map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ((x % 20_001) as f32 / 10_000.0 - 1.0).to_le_bytes()
        })
        .collect()
}

fn hset(key: &str, tag: &str, v: &[u8]) -> Vec<Vec<u8>> {
    [b"HSET", key.as_bytes(), b"t", tag.as_bytes(), b"v", v]
        .iter()
        .map(|a| a.to_vec())
        .collect()
}

/// The keys of the KNN `query` for `v`, nearest first.
fn knn(c: &mut Conn, query: &str, v: &[u8]) -> Vec<String> {
    let reply = c.raw(&[
        b"FT.SEARCH",
        b"idx",
        query.as_bytes(),
        b"PARAMS",
        b"2",
        b"q",
        v,
        b"NOCONTENT",
        b"DIALECT",
        b"2",
    ]);
    reply.arr()[1..].iter().map(V::text).collect()
}

/// The writes of one connection after another, with no pace of their own, and
/// how many were answered.
struct Writers {
    stop: Arc<AtomicBool>,
    answered: Arc<AtomicUsize>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Writers {
    fn start(server: &Server, writers: usize, dim: usize) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let answered = Arc::new(AtomicUsize::new(0));
        let threads = (0..writers)
            .map(|me| {
                let mut c = server.conn();
                let (stop, answered) = (Arc::clone(&stop), Arc::clone(&answered));
                thread::spawn(move || {
                    let mut n = 0;
                    while !stop.load(Ordering::Relaxed) {
                        let key = format!("d:u{me}:{}", n % 500);
                        let v = vector(9_000_000 * (me + 1) + n, dim);
                        c.pipeline(&[hset(&key, "new", &v)]);
                        answered.fetch_add(1, Ordering::Relaxed);
                        n += 1;
                    }
                })
            })
            .collect();
        Writers {
            stop,
            answered,
            threads,
        }
    }

    fn end(self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads {
            t.join().unwrap();
        }
    }
}

/// A search that measures every document of the load.
const LONG: &str = "@t:{load}=>[KNN 3 @v $q HYBRID_POLICY ADHOC_BF]";

/// A server with the index and its documents.
fn loaded(algo: &str, extra: &[&str]) -> Server {
    loaded_with(algo, DOCS, ["M", "4", "EF_CONSTRUCTION", "16"], extra)
}

fn loaded_with(algo: &str, docs: usize, hnsw: [&str; 4], extra: &[&str]) -> Server {
    let server = Server::start(extra);
    let mut c = server.conn();
    let dims = dim(algo).to_string();
    let mut create = vec!["FT.CREATE", "idx", "PREFIX", "1", "d:", "SCHEMA"];
    create.extend(["t", "TAG", "v", "VECTOR", algo]);
    create.push(if algo == "HNSW" { "10" } else { "6" });
    create.extend(["TYPE", "FLOAT32", "DIM", &dims, "DISTANCE_METRIC", "L2"]);
    if algo == "HNSW" {
        create.extend(hnsw);
    }
    assert_eq!(c.cmd(&create), V::Simple("OK".into()));
    let docs: Vec<_> = (0..docs)
        .map(|n| hset(&format!("d:{n}"), "load", &vector(n, dim(algo))))
        .collect();
    for some in docs.chunks(500) {
        c.pipeline(some);
    }
    server
}

/// Connections that search one search after another until told to stop, and
/// how many searches were answered.
struct Load {
    stop: Arc<AtomicBool>,
    answered: Arc<AtomicUsize>,
    /// Each gives the longest a search of its took.
    threads: Vec<thread::JoinHandle<Duration>>,
}

impl Load {
    fn start(server: &Server, dim: usize) -> Self {
        Self::over(server, dim, DOCS)
    }

    fn over(server: &Server, dim: usize, docs: usize) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let answered = Arc::new(AtomicUsize::new(0));
        let threads = (0..SEARCHERS)
            .map(|n| {
                let mut c = server.conn();
                let (stop, answered) = (Arc::clone(&stop), Arc::clone(&answered));
                thread::spawn(move || {
                    let mut at = n * 101;
                    let mut slowest = Duration::ZERO;
                    while !stop.load(Ordering::Relaxed) {
                        let asked = Instant::now();
                        assert_eq!(knn(&mut c, LONG, &vector(at % docs, dim)).len(), 3);
                        slowest = slowest.max(asked.elapsed());
                        answered.fetch_add(1, Ordering::Relaxed);
                        at += 1;
                    }
                    slowest
                })
            })
            .collect();
        Load {
            stop,
            answered,
            threads,
        }
    }

    fn answered(&self) -> usize {
        self.answered.load(Ordering::Relaxed)
    }

    /// Stop, and the longest a search took.
    fn end(self) -> Duration {
        self.stop.store(true, Ordering::Relaxed);
        let each = self.threads.into_iter().map(|t| t.join().unwrap());
        each.max().unwrap()
    }
}

/// How many searches are answered for each write of one connection, beside
/// [`SEARCHERS`] others over one worker; `exec`: each write in `MULTI`/`EXEC`.
fn searches_a_write(algo: &str, exec: bool, extra: &[&str]) -> f64 {
    let server = loaded(algo, &[&["--threads", "1"], extra].concat());
    let mut writer = server.conn();
    let load = Load::start(&server, dim(algo));
    let write = |writer: &mut Conn, n: usize| {
        let args = hset(&format!("d:w{n}"), "new", &vector(DOCS + n, dim(algo)));
        if exec {
            let replies = writer.pipeline(&[vec![b"MULTI".to_vec()], args, vec![b"EXEC".to_vec()]]);
            assert_eq!(replies[2].arr(), [V::Int(2)]);
            return;
        }
        let args: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
        assert_eq!(writer.raw(&args), V::Int(2));
    };
    // The first writes are what tells the server that there are any.
    let warm = load.answered() + 10 * SEARCHERS;
    let mut n = 0;
    while load.answered() < warm {
        write(&mut writer, n);
        n += 1;
    }
    let (from, writes) = (load.answered(), 60);
    for _ in 0..writes {
        write(&mut writer, n);
        n += 1;
    }
    let each = (load.answered() - from) as f64 / writes as f64;
    load.end();
    each
}

#[test]
fn a_write_does_not_wait_behind_every_search() {
    for algo in ["HNSW", "FLAT"] {
        for io in ["auto", "tokio"] {
            let each = searches_a_write(algo, false, &["--io-model", io]);
            eprintln!("{algo}, {io}: {each:.1} searches a write");
            assert!(
                each < SEARCHERS as f64 / 2.0,
                "{algo}, {io}: a write waits for {each:.1} searches"
            );
        }
    }
}

/// A transaction that writes to a FLAT index waits its turn on the worker: it
/// would stop every search that had left it, and has no links to make.
#[test]
fn searches_stay_beside_transactions_that_write_to_a_flat_index() {
    let each = searches_a_write("FLAT", true, &[]);
    eprintln!("{each:.1} searches a transaction");
    assert!(
        each > SEARCHERS as f64 / 4.0,
        "only {each:.1} searches a transaction: the searches left the worker"
    );
}

/// The searches keep most of the time beside writers with no pace of their own,
/// whose links each take a while: they are given a share of the threads' time,
/// not a turn for a turn.
///
/// No helper thread links anything here: helpers run at the lowest priority,
/// and beside busy processes one may keep a graph from the searches for
/// seconds. So the load is under 1,000 documents, which are linked where they
/// are written, as are the writers' first; by the time there are more, the
/// searches have left the worker, and the links go where they went.
#[test]
fn searches_go_on_beside_writers_with_no_pace() {
    const FEW: usize = 850;
    for (io, writers) in [("auto", 1), ("tokio", 4)] {
        let args = ["--threads", "1", "--io-model", io];
        let server = loaded_with("HNSW", FEW, ["M", "16", "EF_CONSTRUCTION", "64"], &args);
        assert_eq!(server.conn().ft_info("hnsw_backlog"), "0");
        let load = Load::over(&server, dim("HNSW"), FEW);
        let span = Duration::from_secs(3);
        // The most of `rounds` spans, until one is as good as `enough`: what
        // other processes take of the CPUs makes a span worse, never better.
        let most = |count: &AtomicUsize, rounds: usize, enough: f64| {
            let mut most = 0f64;
            for _ in 0..rounds {
                let from = count.load(Ordering::Relaxed);
                thread::sleep(span);
                most = most.max((count.load(Ordering::Relaxed) - from) as f64);
                if most > enough {
                    break;
                }
            }
            most
        };
        let alone = most(&load.answered, 2, f64::INFINITY);
        assert!(alone > 0.0, "{io}: no search was answered");
        let writers = Writers::start(&server, writers, dim("HNSW"));
        thread::sleep(Duration::from_secs(1));
        let written = writers.answered.load(Ordering::Relaxed);
        let beside = most(&load.answered, 8, alone * 0.4);
        let written = writers.answered.load(Ordering::Relaxed) - written;
        writers.end();
        load.end();
        let kept = beside / alone;
        eprintln!("{io}: {kept:.2} of the searches kept, {written} writes");
        assert!(kept > 0.35, "{io}: {kept:.2} of the searches kept");
        assert!(written > 0, "{io}: no write was answered");
    }
}

/// The slow log has what a search beside writes took, whatever ran on its
/// connection's thread while it was away from it.
#[test]
fn the_slow_log_has_the_searches_own_time() {
    for io in ["auto", "tokio"] {
        let args = ["--threads", "1", "--io-model", io];
        let args = [&args[..], &["--enable-debug-command", "local"]].concat();
        let server = loaded("HNSW", &args);
        let mut c = server.conn();
        c.cmd(&["CONFIG", "SET", "slowlog-max-len", "100000"]);
        c.cmd(&["CONFIG", "SET", "slowlog-log-slower-than", "1"]);
        let load = Load::start(&server, dim("HNSW"));
        let writers = Writers::start(&server, 1, dim("HNSW"));
        let sleeps = Arc::new(AtomicBool::new(true));
        let sleeper = {
            let (mut c, sleeps) = (server.conn(), Arc::clone(&sleeps));
            thread::spawn(move || {
                while sleeps.load(Ordering::Relaxed) {
                    let slept = c.cmd(&["DEBUG", "SLEEP", "0.2"]);
                    assert_eq!(slept, V::Simple("OK".into()));
                    thread::sleep(Duration::from_millis(50));
                }
            })
        };
        thread::sleep(Duration::from_secs(6));
        sleeps.store(false, Ordering::Relaxed);
        sleeper.join().unwrap();
        writers.end();
        let slowest = load.end();
        let log = c.cmd(&["SLOWLOG", "GET", "-1"]);
        let times = |name: &str| -> Vec<Duration> {
            let of = |e: &&V| e.arr()[3].arr()[0] == V::Bulk(name.into());
            let took = |e: &V| Duration::from_micros(e.arr()[2].text().parse().unwrap());
            log.arr().iter().filter(of).map(took).collect()
        };
        let searches = times("FT.SEARCH");
        assert!(!searches.is_empty(), "{io}: no search in the slow log");
        let logged = *searches.iter().max().unwrap();
        eprintln!("{io}: slowest search {slowest:?}, logged {logged:?}");
        assert!(
            logged <= slowest,
            "{io}: a search logged with {logged:?}, the slowest took {slowest:?}"
        );
    }
}

/// Every document, by the graph.
const BY_GRAPH: &str = "*=>[KNN 5 @v $q EF_RUNTIME 2000]";

/// The graph finds the vector `v` of `key`, which the connection wrote and the
/// index holds (the exact search has just found it): nearest, for no other
/// document has this vector. False if the graph does not reach it.
///
/// A search of the graph is approximate. A node all of whose neighbours keep
/// nearer ones than it is reached by no search, whatever `EF_RUNTIME`: with
/// M 4 that is some 4% of the nodes of a graph at rest, and now and then one
/// that has just been linked (about 1 in 100,000 here, with nothing else
/// running, and more beside many links). Then it stays out of reach. What this
/// test is for would look otherwise: a vector that a search missed on its way
/// from the backlog, where searches measure it, into the graph is found by the
/// searches after it. So one that is missed is asked for again, five times. (A
/// node at the edge of what a search reaches may be met by one of them, as the
/// links around it change.)
fn graph_reaches(c: &mut Conn, v: &[u8], key: &str) -> bool {
    if knn(c, BY_GRAPH, v).first().is_some_and(|k| k == key) {
        return true;
    }
    let found = (0..5)
        .filter(|_| knn(c, BY_GRAPH, v).iter().any(|k| k == key))
        .count();
    assert!(
        found < 4,
        "{key} was missed by one search, and found by {found} of the 5 after it"
    );
    false
}

/// Of the vectors looked for by the graph, how many it may not reach: 1 in 50,
/// far more than it does not reach here, and far fewer than a vector out of
/// both the graph and the backlog for long would make.
fn few(out_of_reach: usize, looked: usize) {
    eprintln!("{out_of_reach} of {looked} out of the graph's reach");
    assert!(
        out_of_reach * 50 <= looked,
        "{out_of_reach} of {looked} vectors are out of the graph's reach"
    );
}

/// Write, write over and delete keys of its own, and look after each step.
/// How many the graph did not reach.
fn write_and_look(mut c: Conn, me: usize, rounds: usize) -> usize {
    let mut out_of_reach = 0;
    let tag = format!("w{me}");
    let query = format!("@t:{{{tag}}}=>[KNN 5 @v $q]");
    for round in 0..rounds {
        let key = |i: usize| format!("d:{tag}:{}", i % 40);
        let v = vector(1_000_000 * (me + 1) + round, dim("HNSW"));
        let write = hset(&key(round), &tag, &v);
        if round % 3 == 0 {
            c.pipeline(&[vec![b"MULTI".to_vec()], write, vec![b"EXEC".to_vec()]]);
        } else {
            c.pipeline(&[write]);
        }
        // Exact: it measures each of the writer's documents.
        let found = knn(&mut c, &query, &v);
        assert_eq!(found.first(), Some(&key(round)), "written, round {round}");
        out_of_reach += usize::from(!graph_reaches(&mut c, &v, &key(round)));
        if round % 5 == 4 {
            assert_eq!(c.cmd(&["DEL", &key(round)]), V::Int(1));
            let found = knn(&mut c, &query, &v);
            assert!(!found.contains(&key(round)), "deleted, round {round}");
        }
    }
    out_of_reach
}

#[test]
fn a_connection_finds_its_own_writes_beside_the_searches() {
    for io in ["auto", "tokio"] {
        let server = loaded("HNSW", &["--threads", "2", "--io-model", io]);
        let load = Load::start(&server, dim("HNSW"));
        let writers: Vec<_> = (0..3)
            .map(|me| {
                let c = server.conn();
                thread::spawn(move || write_and_look(c, me, 120))
            })
            .collect();
        let out_of_reach: usize = writers.into_iter().map(|w| w.join().unwrap()).sum();
        few(out_of_reach, 3 * 120);
        load.end();
        let mut c = server.conn();
        let deadline = Instant::now() + Duration::from_secs(60);
        while c.ft_info("hnsw_backlog") != "0" {
            assert!(Instant::now() < deadline, "vectors still wait to be linked");
            thread::sleep(Duration::from_millis(20));
        }
        // Rounds 80 to 119 wrote each key last; every fifth deleted its own.
        let mut out_of_reach = 0;
        for me in 0..3 {
            for round in 80..120 {
                let key = format!("d:w{me}:{}", round % 40);
                let v = vector(1_000_000 * (me + 1) + round, dim("HNSW"));
                let exactly = knn(&mut c, &format!("@t:{{w{me}}}=>[KNN 5 @v $q]"), &v);
                if round % 5 == 4 {
                    assert!(!exactly.contains(&key), "{key} was deleted");
                    let found = knn(&mut c, BY_GRAPH, &v);
                    assert!(!found.contains(&key), "{key} was deleted");
                } else {
                    assert_eq!(exactly.first(), Some(&key), "round {round}");
                    out_of_reach += usize::from(!graph_reaches(&mut c, &v, &key));
                }
            }
        }
        few(out_of_reach, 3 * 32);
        assert_eq!(c.ft_info("num_docs"), (DOCS + 3 * 32).to_string());
    }
}
