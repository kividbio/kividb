#![allow(clippy::disallowed_methods)]
// tests/observed_behaviours.rs
//
// Replies compared with Redis 8.12.2 (and 8.10.3, which answers these the
// same) while the examples of the documentation were run (#1200, #1135,
// #1139), over the wire. Each expected reply is Redis's, but where a test
// says it is KiviDB's own.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

// ── RESP client ───────────────────────────────────────────────────────────────

/// A reply is compared as text: `+OK`, `-ERR ...`, `:5`, `"text"`, `nil`,
/// `,1.5` (a RESP3 double), `[a b]`, `{name value}` (a RESP3 map).
struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn send(&mut self, args: &[&[u8]]) {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a);
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
    }

    fn bytes(&mut self, args: &[&[u8]]) -> String {
        self.send(args);
        self.read()
    }

    fn args(&mut self, args: &[&str]) -> String {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.bytes(&args)
    }

    /// A command whose words have no spaces in them.
    fn cmd(&mut self, line: &str) -> String {
        self.args(&line.split(' ').collect::<Vec<_>>())
    }

    fn read(&mut self) -> String {
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("reply");
        let line = line.trim_end_matches(['\r', '\n']);
        let (kind, rest) = line.split_at(1);
        let mut items = |n: usize| (0..n).map(|_| self.read()).collect::<Vec<_>>().join(" ");
        match kind {
            "+" | "-" | ":" | "," | "#" => line.to_string(),
            "_" => "nil".to_string(),
            "$" if rest == "-1" => "nil".to_string(),
            "$" => {
                let mut data = vec![0u8; rest.parse::<usize>().unwrap() + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(data.len() - 2);
                format!("\"{}\"", String::from_utf8_lossy(&data))
            }
            "*" | ">" => format!("[{}]", items(rest.parse().unwrap())),
            "%" => format!("{{{}}}", items(2 * rest.parse::<usize>().unwrap())),
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        }
    }
}

struct Server {
    child: Child,
    port: u16,
    dir: tempfile::TempDir,
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        Self::start_in(tempfile::tempdir().unwrap(), extra)
    }

    fn start_in(dir: tempfile::TempDir, extra: &[&str]) -> Self {
        let (child, port) = common::start_verified(|port| spawn(dir.path(), port, extra));
        Server { child, port, dir }
    }

    /// Killed, and started again on what it left in its directory.
    fn restart(&mut self, extra: &[&str]) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let dir = self.dir.path();
        (self.child, self.port) = common::start_verified(|port| spawn(dir, port, extra));
    }

    fn conn(&self) -> Conn {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        Conn {
            reader: BufReader::new(stream.try_clone().unwrap()),
            writer: stream,
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(dir: &Path, port: u16, extra: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir)
        .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
        .args(["--threads", "2"])
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb")
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|x| x.to_le_bytes()).collect()
}

// ── Vector sets ───────────────────────────────────────────────────────────────

/// KiviDB's own: Redis takes an infinity and keeps the element as NaN. Kept
/// as given, it is at no distance from anything, and a search of the set
/// found nothing.
#[test]
fn vadd_refuses_a_vector_with_an_infinity() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for i in 0..5 {
        c.cmd(&format!("VADD s VALUES 2 {i} 1 e{i}"));
    }
    const BAD: &str = "-ERR invalid vector specification";
    for quant in ["", " NOQUANT", " Q8", " BIN"] {
        for x in ["inf", "-inf", "1e39", "nan"] {
            assert_eq!(c.cmd(&format!("VADD s VALUES 2 {x} 0 a{quant}")), BAD);
            assert_eq!(c.cmd(&format!("VADD new VALUES 2 {x} 0 a{quant}")), BAD);
        }
    }
    let blob = floats(&[f32::INFINITY, 0.0]);
    assert_eq!(c.bytes(&[b"VADD", b"s", b"FP32", &blob, b"a"]), BAD);
    assert_eq!(c.cmd("VCARD s"), ":5");
    assert_eq!(c.cmd("EXISTS new"), ":0");
    assert_eq!(c.cmd("VSIM s VALUES 2 0 1 COUNT 1"), r#"["e0"]"#);
}

/// Scores in full, as doubles in a map under RESP3; no attributes is a null.
#[test]
fn vsim_replies_with_scores_and_attributes_as_redis_does() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd("VADD s VALUES 2 1 0 x");
    c.cmd("VADD s VALUES 2 0 1 y SETATTR {\"a\":1}");
    c.cmd("VADD s VALUES 2 -1 0 z");
    let vsim = "VSIM s VALUES 2 1 0";
    assert_eq!(c.cmd(vsim), r#"["x" "y" "z"]"#);
    assert_eq!(
        c.cmd(&format!("{vsim} WITHSCORES")),
        r#"["x" "1" "y" "0.5" "z" "0"]"#
    );
    assert_eq!(
        c.cmd(&format!("{vsim} WITHATTRIBS")),
        r#"["x" nil "y" "{"a":1}" "z" nil]"#
    );
    assert_eq!(
        c.cmd(&format!("{vsim} WITHATTRIBS WITHSCORES COUNT 2")),
        r#"["x" "1" nil "y" "0.5" "{"a":1}"]"#
    );
    // More than six decimals of a score.
    let scored = c.cmd("VSIM s VALUES 2 1 1 WITHSCORES COUNT 1");
    assert!(scored.contains("\"0.85355"), "{scored}");
    assert!(scored.len() > r#"["x" "0.853553"]"#.len(), "{scored}");

    c.cmd("HELLO 3");
    assert_eq!(c.cmd(vsim), r#"["x" "y" "z"]"#);
    assert_eq!(
        c.cmd(&format!("{vsim} WITHSCORES")),
        r#"{"x" ,1 "y" ,0.5 "z" ,0}"#
    );
    assert_eq!(
        c.cmd(&format!("{vsim} WITHATTRIBS COUNT 2")),
        r#"{"x" nil "y" "{"a":1}"}"#
    );
    assert_eq!(
        c.cmd(&format!("{vsim} WITHSCORES WITHATTRIBS COUNT 2")),
        r#"{"x" [,1 nil] "y" [,0.5 "{"a":1}"]}"#
    );
    assert_eq!(c.cmd("VSIM none VALUES 2 1 0 WITHSCORES"), "[]");
}

// ── Search: FT.CREATE ─────────────────────────────────────────────────────────

/// An index made with `SKIPINITIALSCAN` has none of the documents that were
/// there, whatever its fields and however it is asked.
#[test]
fn skipinitialscan_leaves_out_the_documents_already_there() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd("HSET h:1 n 1 x hello t red");
    c.cmd("HSET h:2 n 2 x world t blue");
    c.args(&["JSON.SET", "j:1", "$", r#"{"n":1,"x":"hello","t":"red"}"#]);
    for (on, prefix, x, schema) in [
        ("HASH", "h:", "x", "x TEXT"),
        ("HASH", "h:", "x", "x TEXT t TAG n NUMERIC"),
        ("JSON", "j:", "$.x", "$.x AS x TEXT"),
        ("JSON", "j:", "$.x", "$.x AS x TEXT $.t AS t TAG"),
        (
            "HASH",
            "h:",
            "x",
            "v VECTOR FLAT 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2",
        ),
    ] {
        let create = format!("FT.CREATE i ON {on} PREFIX 1 {prefix} SKIPINITIALSCAN SCHEMA");
        assert_eq!(c.cmd(&format!("{create} {schema}")), "+OK");
        for (query, none) in [
            ("FT.SEARCH i *", "[:0]"),
            ("FT.SEARCH i * INKEYS 2 h:1 j:1", "[:0]"),
            (&format!("FT.SEARCH i * RETURN 1 {x}"), "[:0]"),
            ("FT.AGGREGATE i *", "[:0]"),
            ("FT.AGGREGATE i * LOAD *", "[:0]"),
            ("FT.AGGREGATE i * GROUPBY 0 REDUCE COUNT 0 AS c", "[:0]"),
        ] {
            assert_eq!(c.cmd(query), none, "{schema}: {query}");
        }
        if schema.contains(" t TAG") || schema.contains("AS t TAG") {
            assert_eq!(c.cmd("FT.TAGVALS i t"), "[]", "{schema}");
        }
        assert_eq!(c.cmd("FT.DROPINDEX i"), "+OK");
    }
}

/// A document's first write after `SKIPINITIALSCAN` indexes the whole of
/// it, whichever fields it names.
#[test]
fn the_first_write_after_skipinitialscan_indexes_the_whole_document() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for schema in ["x TEXT", "x TEXT t TAG n NUMERIC"] {
        c.cmd("FLUSHALL");
        c.cmd("HSET h:1 n 1 x hello t red");
        c.cmd("HSET h:2 n 2 x hello t red");
        c.cmd(&format!(
            "FT.CREATE i ON HASH PREFIX 1 h: SKIPINITIALSCAN SCHEMA {schema}"
        ));
        c.cmd("HSET h:1 other 5");
        assert_eq!(c.cmd("FT.SEARCH i * NOCONTENT"), r#"[:1 "h:1"]"#);
        assert_eq!(c.cmd("FT.SEARCH i hello NOCONTENT"), r#"[:1 "h:1"]"#);
        if schema.contains("TAG") {
            assert_eq!(c.cmd("FT.SEARCH i @t:{red} NOCONTENT"), r#"[:1 "h:1"]"#);
            assert_eq!(c.cmd("FT.TAGVALS i t"), r#"["red"]"#);
            let n = c.args(&["FT.SEARCH", "i", "@n:[1 1]", "NOCONTENT"]);
            assert_eq!(n, r#"[:1 "h:1"]"#);
        }
        // Written since: only what it names changes.
        c.cmd("HSET h:1 x bye");
        assert_eq!(c.cmd("FT.SEARCH i hello NOCONTENT"), "[:0]");
        assert_eq!(c.cmd("FT.SEARCH i bye NOCONTENT"), r#"[:1 "h:1"]"#);
        assert_eq!(c.cmd("FT.DROPINDEX i"), "+OK");
    }
}

/// `FT.ALTER` indexes, whole, the documents an index made with
/// `SKIPINITIALSCAN` has not met; with `SKIPINITIALSCAN` of its own, it goes
/// on without them. `*`, a word, a tag and KNN agree.
#[test]
fn ft_alter_meets_the_documents_skipinitialscan_left_out() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let (near, far) = (floats(&[1.0, 0.0]), floats(&[2.0, 0.0]));
    let at = floats(&[0.0, 0.0]);
    let kind = |field: &str| match field {
        "x" => "TEXT",
        "t" => "TAG",
        "n" => "NUMERIC",
        "h" => "VECTOR HNSW 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2",
        _ => "VECTOR FLAT 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2",
    };
    for (made, added) in [
        ("x", "t"),
        ("x", "h"),
        ("x", "v"),
        ("t", "x"),
        ("n", "t"),
        ("h", "x"),
        ("v", "n"),
        ("v", "h"),
        ("xt", "h"),
        ("h", "nx"),
    ] {
        for json in [false, true] {
            for skip in [false, true] {
                c.cmd("FLUSHALL");
                c.cmd("FT.DROPINDEX i");
                let of = |field: &str| {
                    if json {
                        format!("$.{field} AS {field} {}", kind(field))
                    } else {
                        format!("{field} {}", kind(field))
                    }
                };
                for (key, v, i) in [("k:1", &near, 1), ("k:2", &far, 2)] {
                    if json {
                        let doc =
                            format!(r#"{{"x":"hello","t":"red","n":{i},"v":[{i},0],"h":[{i},0]}}"#);
                        c.args(&["JSON.SET", key, "$", &doc]);
                    } else {
                        c.bytes(&[
                            b"HSET",
                            key.as_bytes(),
                            b"x",
                            b"hello",
                            b"t",
                            b"red",
                            b"n",
                            b"5",
                            b"v",
                            v,
                            b"h",
                            v,
                        ]);
                    }
                }
                let on = if json { "JSON" } else { "HASH" };
                let fields: Vec<String> =
                    made.split("").filter(|f| !f.is_empty()).map(of).collect();
                let create = format!(
                    "FT.CREATE i ON {on} PREFIX 1 k: SKIPINITIALSCAN SCHEMA {}",
                    fields.join(" ")
                );
                assert_eq!(c.cmd(&create), "+OK");
                // It meets the second.
                c.cmd(if json {
                    "JSON.SET k:2 $.other 1"
                } else {
                    "HSET k:2 other 1"
                });
                for field in added.split("").filter(|f| !f.is_empty()) {
                    let scan = if skip { "SKIPINITIALSCAN " } else { "" };
                    let alter = format!("FT.ALTER i {scan}SCHEMA ADD {}", of(field));
                    assert_eq!(c.cmd(&alter), "+OK");
                }
                let what = format!("{on} {made} + {added}, skip {skip}");
                let found = |reply: String| {
                    let mut keys: Vec<String> = ["k:1", "k:2"]
                        .iter()
                        .filter(|key| reply.contains(**key))
                        .map(|key| key.to_string())
                        .collect();
                    assert!(reply.starts_with(&format!("[:{}", keys.len())), "{reply}");
                    keys.sort();
                    keys
                };
                let want: &[&str] = if skip { &["k:2"] } else { &["k:1", "k:2"] };
                assert_eq!(found(c.cmd("FT.SEARCH i * NOCONTENT")), want, "{what}: *");
                let count = format!(r#"[:1 ["c" "{}"]]"#, want.len());
                let counted = c.cmd("FT.AGGREGATE i * GROUPBY 0 REDUCE COUNT 0 AS c");
                assert_eq!(counted, count, "{what}");
                // The fields asked about: all of them after a scan, else
                // those the index was made with.
                let asked = if skip {
                    made.to_string()
                } else {
                    format!("{made}{added}")
                };
                for field in asked.chars() {
                    let reply = match field {
                        'x' => c.cmd("FT.SEARCH i hello NOCONTENT"),
                        't' => c.cmd("FT.SEARCH i @t:{red} NOCONTENT"),
                        'n' => c.args(&["FT.SEARCH", "i", "@n:[0 9]", "NOCONTENT"]),
                        _ => {
                            let query = format!("*=>[KNN 5 @{field} $q]");
                            let mut args: Vec<&[u8]> = vec![b"FT.SEARCH", b"i", query.as_bytes()];
                            args.extend([&b"NOCONTENT"[..], b"PARAMS", b"2", b"q", &at]);
                            args.extend([&b"DIALECT"[..], b"2"]);
                            c.bytes(&args)
                        }
                    };
                    assert_eq!(found(reply), want, "{what}: {field}");
                }
                if asked.contains('x') {
                    assert_eq!(c.cmd("FT.SEARCH i nosuch NOCONTENT"), "[:0]");
                    let not = found(c.cmd("FT.SEARCH i -hello NOCONTENT DIALECT 2"));
                    assert!(not.is_empty(), "{what}: {not:?}");
                }
            }
        }
    }
}

/// `PHONETIC` takes the four matchers there are, for `FT.CREATE` and
/// `FT.ALTER`.
#[test]
fn phonetic_takes_only_the_matchers_there_are() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for (i, good) in ["dm:en", "dm:fr", "dm:pt", "dm:es"].iter().enumerate() {
        let made = c.cmd(&format!("FT.CREATE g{i} SCHEMA x TEXT PHONETIC {good}"));
        assert_eq!(made, "+OK", "{good}");
    }
    for bad in ["dm:xx", "dm:de", "DM:EN", "dm:EN", "xx:en", "dm:", "dm"] {
        for command in ["FT.CREATE bad SCHEMA", "FT.ALTER g0 SCHEMA ADD"] {
            let refused = c.cmd(&format!("{command} y TEXT PHONETIC {bad}"));
            assert!(refused.starts_with("-Matcher Format:"), "{bad}: {refused}");
        }
    }
}

/// What `FT.CREATE` and `VADD` refuse a client now and 1.3.0 took loads from
/// a log that 1.3.0 wrote.
#[test]
fn a_log_with_what_1_3_0_took_loads() {
    let dir = tempfile::tempdir().unwrap();
    let mut log = Vec::new();
    for command in [
        "FT.CREATE old ON HASH SCHEMA x TEXT PHONETIC dm:xx",
        "HSET k x hello",
        "VADD s VALUES 2 inf 0 a",
        "VADD s VALUES 2 1 0 b",
    ] {
        let words: Vec<&str> = command.split(' ').collect();
        log.extend(format!("*{}\r\n", words.len()).into_bytes());
        for word in words {
            log.extend(format!("${}\r\n{word}\r\n", word.len()).into_bytes());
        }
    }
    std::fs::write(dir.path().join("appendonly.aof"), log).unwrap();
    let mut server = Server::start_in(dir, &["--aof"]);
    let mut c = server.conn();
    let holds = |server: &Server, when: &str| {
        let mut c = server.conn();
        let found = c.cmd("FT.SEARCH old hello NOCONTENT");
        assert_eq!(found, r#"[:1 "k"]"#, "{when}");
        assert_eq!(c.cmd("VCARD s"), ":2", "{when}");
        assert_eq!(c.cmd("VEMB s a"), r#"["inf" "0"]"#, "{when}");
    };
    holds(&server, "from the log");
    // A replica's full sync, and a snapshot, that hold it.
    let port = server.port.to_string();
    let replica = Server::start(&["--replicaof", "127.0.0.1", &port]);
    let mut r = replica.conn();
    for _ in 0..400 {
        if r.cmd("INFO replication").contains("master_link_status:up") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    holds(&replica, "on a replica");
    assert_eq!(c.cmd("SAVE"), "+OK");
    server.restart(&[]);
    holds(&server, "from the snapshot");
    // The set is searched as any other once the element has gone.
    let mut c = server.conn();
    assert_eq!(c.cmd("VREM s a"), ":1");
    assert_eq!(c.cmd("VSIM s VALUES 2 0 1"), r#"["b"]"#);
}

// ── Search: distances ─────────────────────────────────────────────────────────

fn vectors(c: &mut Conn) {
    c.cmd(
        "FT.CREATE vi ON HASH PREFIX 1 v: SCHEMA t TAG r TAG \
         v VECTOR FLAT 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2 \
         w VECTOR HNSW 6 TYPE FLOAT32 DIM 2 DISTANCE_METRIC L2",
    );
    for i in 0..5u8 {
        let (v, w) = (floats(&[i.into(), 0.3]), floats(&[i.into(), 0.6]));
        let (key, r) = (format!("v:{i}"), format!("r{i}"));
        let t: &[u8] = if i % 2 == 1 { b"red" } else { b"blue" };
        c.bytes(&[
            b"HSET",
            key.as_bytes(),
            b"t",
            t,
            b"r",
            r.as_bytes(),
            b"v",
            &v,
            b"w",
            &w,
        ]);
    }
}

/// `command index query options... PARAMS 2 q <vector> DIALECT 2`.
fn near(c: &mut Conn, command: &str, query: &str, options: &str) -> String {
    let q = floats(&[0.1, 0.2]);
    let mut args: Vec<&[u8]> = vec![command.as_bytes(), b"vi", query.as_bytes()];
    args.extend(options.split_whitespace().map(str::as_bytes));
    args.extend([b"PARAMS".as_slice(), b"2", b"q", &q, b"DIALECT", b"2"]);
    c.bytes(&args)
}

fn range(field: &str, radius: &str, name: &str) -> String {
    format!("(@{field}:[VECTOR_RANGE {radius} $q]=>{{$YIELD_DISTANCE_AS: {name}}})")
}

/// Every `VECTOR_RANGE` clause that names its distance yields it to the
/// documents it matched: under a `|`, under a `~`, and beside another.
#[test]
fn a_range_clause_yields_its_distance_wherever_it_matched() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    vectors(&mut c);
    let (d, e) = (range("v", "3", "d"), range("w", "9", "e"));
    let rows = |c: &mut Conn, query: &str| {
        near(c, "FT.AGGREGATE", query, "LOAD 3 @d @e @r SORTBY 2 @r ASC")
    };
    assert_eq!(
        rows(&mut c, &format!("{d} | (@t:{{blue}})")),
        r#"[:4 ["d" "0.0200000032783" "r" "r0"] ["d" "0.819999933243" "r" "r1"] ["r" "r2"] ["r" "r4"]]"#
    );
    assert_eq!(
        rows(&mut c, &format!("({d} | (@t:{{blue}})) @t:{{red}}")),
        r#"[:1 ["d" "0.819999933243" "r" "r1"]]"#
    );
    assert_eq!(
        rows(&mut c, &format!("~{d} @t:{{red}}")),
        r#"[:2 ["d" "0.819999933243" "r" "r1"] ["r" "r3"]]"#
    );
    assert_eq!(
        rows(&mut c, &format!("{d} {e}")),
        r#"[:2 ["d" "0.0200000032783" "e" "0.17000003159" "r" "r0"] ["d" "0.819999933243" "e" "0.969999969006" "r" "r1"]]"#
    );
    assert_eq!(
        rows(&mut c, &format!("{d} | {e}")),
        r#"[:4 ["d" "0.0200000032783" "e" "0.17000003159" "r" "r0"] ["d" "0.819999933243" "e" "0.969999969006" "r" "r1"] ["e" "3.76999998093" "r" "r2"] ["e" "8.5700006485" "r" "r3"]]"#
    );
    assert_eq!(
        near(
            &mut c,
            "FT.AGGREGATE",
            &format!("{d} | (@t:{{blue}})"),
            "GROUPBY 0 REDUCE SUM 1 @d AS s"
        ),
        r#"[:1 ["s" "0.839999936521"]]"#
    );
    // FT.SEARCH: with the document, and to sort by.
    assert_eq!(
        near(
            &mut c,
            "FT.SEARCH",
            &format!("{d} | (@t:{{blue}})"),
            "SORTBY d RETURN 1 d"
        ),
        r#"[:4 "v:0" ["d" "0.0200000032783"] "v:1" ["d" "0.819999933243"] "v:2" [] "v:4" []]"#
    );
    // Beside a KNN clause.
    assert_eq!(
        near(
            &mut c,
            "FT.SEARCH",
            &format!("({d} | (@t:{{blue}}))=>[KNN 3 @v $q AS k]"),
            "RETURN 2 k d"
        ),
        r#"[:3 "v:0" ["k" "0.0200000032783" "d" "0.0200000032783"] "v:1" ["k" "0.819999933243" "d" "0.819999933243"] "v:2" ["k" "3.61999988556"]]"#
    );
}

/// Two distances under one name are refused. A field shown under a
/// distance's name shows the distance.
#[test]
fn a_distance_name_is_given_once_and_wins() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    vectors(&mut c);
    let d = range("v", "3", "d");
    let twice = "-Property `d` specified more than once";
    for query in [
        format!("{d}=>[KNN 2 @v $q AS d]"),
        format!("{d} | {}", range("w", "9", "d")),
        format!("{d} {}", range("w", "9", "d")),
    ] {
        for command in ["FT.SEARCH", "FT.AGGREGATE"] {
            assert_eq!(near(&mut c, command, &query, ""), twice, "{query}");
        }
    }
    let knn = "*=>[KNN 2 @v $q AS d]";
    assert_eq!(
        near(&mut c, "FT.SEARCH", knn, "RETURN 3 r AS d"),
        r#"[:2 "v:0" ["d" "0.0200000032783"] "v:1" ["d" "0.819999933243"]]"#
    );
    assert_eq!(
        near(&mut c, "FT.AGGREGATE", knn, "LOAD 3 @r AS d"),
        r#"[:2 ["d" "0.0200000032783"] ["d" "0.819999933243"]]"#
    );
}

// ── Search: FT.AGGREGATE's steps ──────────────────────────────────────────────

/// `LIMIT` beside `SORTBY`, on either side, says which of the sorted rows
/// are shown, and so does `MAX`: the last given counts. A `FILTER` after the
/// sort takes the rows it drops off the total.
#[test]
fn limit_and_max_beside_a_sort_page_the_sorted_rows() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd("FT.CREATE i ON HASH PREFIX 1 g: SCHEMA n NUMERIC SORTABLE t TAG");
    for i in 1..=5 {
        let t = if i % 2 == 1 { "red" } else { "blue" };
        c.cmd(&format!("HSET g:{i} n {i} t {t}"));
    }
    for (steps, total, rows) in [
        ("LIMIT 0 2 SORTBY 2 @n ASC", 5, &[1, 2][..]),
        ("LIMIT 0 2 SORTBY 2 @n DESC", 5, &[5, 4]),
        ("LIMIT 1 2 SORTBY 2 @n DESC", 5, &[4, 3]),
        ("LIMIT 0 0 SORTBY 2 @n DESC", 5, &[]),
        ("LIMIT 0 2 SORTBY 2 @n ASC LIMIT 0 3", 5, &[1, 2, 3]),
        ("LIMIT 0 3 SORTBY 2 @n DESC LIMIT 1 1", 5, &[4]),
        ("LIMIT 0 3 SORTBY 2 @n DESC MAX 1", 5, &[5]),
        ("SORTBY 2 @n ASC MAX 2", 5, &[1, 2]),
        ("SORTBY 2 @n ASC MAX 0", 5, &[1, 2, 3, 4, 5]),
        ("SORTBY 2 @n ASC MAX 2 LIMIT 0 4", 5, &[1, 2, 3, 4]),
        ("SORTBY 2 @n ASC MAX 4 LIMIT 0 2", 5, &[1, 2]),
        ("SORTBY 2 @n ASC MAX 3 LIMIT 2 3", 5, &[3, 4, 5]),
        // KiviDB's own: Redis takes one `SORTBY`.
        ("SORTBY 2 @n ASC LIMIT 0 2 SORTBY 2 @n DESC", 5, &[2, 1]),
        ("SORTBY 2 @n ASC MAX 2 FILTER @n>2", 3, &[]),
        ("SORTBY 2 @n ASC MAX 2 FILTER @n>0", 5, &[1, 2]),
        ("SORTBY 2 @n ASC MAX 3 FILTER @n>1 FILTER @n>2", 3, &[3]),
        ("SORTBY 2 @n ASC LIMIT 0 2 FILTER @n>1", 4, &[2]),
        ("LIMIT 0 3 SORTBY 2 @n DESC FILTER @n>3", 4, &[5, 4]),
        ("FILTER @n>1 LIMIT 0 2 SORTBY 2 @n ASC", 4, &[2, 3]),
        ("GROUPBY 1 @n LIMIT 0 2 SORTBY 2 @n DESC", 5, &[5, 4]),
        ("GROUPBY 1 @n SORTBY 2 @n DESC MAX 2 FILTER @n>4", 4, &[5]),
    ] {
        let mut expected = format!("[:{total}");
        for n in rows {
            expected.push_str(&format!(r#" ["n" "{n}"]"#));
        }
        expected.push(']');
        let got = c.cmd(&format!("FT.AGGREGATE i * {steps}"));
        assert_eq!(got, expected, "{steps}");
    }
    // A `LIMIT` before a `GROUPBY` cuts what is grouped.
    let grouped = "GROUPBY 0 REDUCE COUNT 0 AS c";
    assert_eq!(
        c.cmd(&format!("FT.AGGREGATE i * LIMIT 0 2 {grouped}")),
        r#"[:1 ["c" "2"]]"#
    );
}

// ── Other commands ────────────────────────────────────────────────────────────

/// `BF.RESERVE` over another probabilistic type answers `WRONGTYPE`.
#[test]
fn bf_reserve_over_another_sketch_answers_wrongtype() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd("CF.RESERVE cf 100");
    c.cmd("CMS.INITBYDIM cms 10 3");
    c.cmd("TOPK.RESERVE topk 3");
    c.cmd("TDIGEST.CREATE td");
    c.cmd("SET str x");
    for key in ["cf", "cms", "topk", "td", "str"] {
        assert_eq!(
            c.cmd(&format!("BF.RESERVE {key} 0.01 100")),
            "-WRONGTYPE Operation against a key holding the wrong kind of value",
            "{key}"
        );
    }
    assert_eq!(c.cmd("BF.RESERVE bf 0.01 100"), "+OK");
    assert_eq!(c.cmd("BF.RESERVE bf 0.01 100"), "-ERR item exists");
}

#[test]
fn replica_ignore_maxmemory_is_readable() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    let names = ["replica-ignore-maxmemory", "slave-ignore-maxmemory"];
    let reads = |c: &mut Conn, value: &str| {
        for name in names {
            let got = c.cmd(&format!("CONFIG GET {name}"));
            assert_eq!(got, format!(r#"["{name}" "{value}"]"#));
        }
    };
    reads(&mut c, "yes");
    assert_eq!(c.cmd("CONFIG SET replica-ignore-maxmemory no"), "+OK");
    reads(&mut c, "no");
    assert_eq!(c.cmd("CONFIG SET slave-ignore-maxmemory yes"), "+OK");
    reads(&mut c, "yes");
    let refused = c.cmd("CONFIG SET replica-ignore-maxmemory maybe");
    assert!(
        refused.ends_with("argument must be 'yes' or 'no'"),
        "{refused}"
    );
}

#[test]
fn slowlog_get_and_slot_stats_check_their_arguments() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    assert_eq!(
        c.cmd("SLOWLOG GET 5 6"),
        "-ERR unknown subcommand or wrong number of arguments for 'GET'. Try SLOWLOG HELP."
    );
    assert_eq!(c.cmd("SLOWLOG GET 5"), "[]");
    assert_eq!(
        c.cmd("CLUSTER SLOT-STATS SLOTSRANGE"),
        "-ERR wrong number of arguments for 'cluster|slot-stats' command"
    );
    assert_eq!(
        c.cmd("CLUSTER SLOT-STATS SLOTSRANGE 0 1"),
        "-ERR This instance has cluster support disabled"
    );
}

/// The words of the configuration file and those of the command line, in
/// both places.
#[test]
fn aof_preamble_takes_yes_and_no_and_true_and_false() {
    for (given, read) in [
        ("no", "no"),
        ("false", "no"),
        ("yes", "yes"),
        ("true", "yes"),
    ] {
        let conf = ["--configfile", "kividb.conf"];
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kividb.conf"), "").unwrap();
        let flag = Server::start_in(dir, &[conf[0], conf[1], "--aof-preamble", given]);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("kividb.conf"),
            format!("aof-preamble {given}\n"),
        )
        .unwrap();
        let file = Server::start_in(dir, &conf);
        for (server, from) in [(&flag, "flag"), (&file, "file")] {
            // The file `CONFIG REWRITE` writes says what it was read as.
            assert_eq!(server.conn().cmd("CONFIG REWRITE"), "+OK");
            let written = std::fs::read_to_string(server.dir.path().join("kividb.conf")).unwrap();
            assert!(
                written.lines().any(|l| l == format!("aof-preamble {read}")),
                "{given} from the {from}: {written}"
            );
        }
    }
}

/// A source that `SMOVE` empties is gone before the destination's event.
#[test]
fn smove_announces_the_emptied_source_before_the_destination() {
    let server = Server::start(&["--notify-keyspace-events", "EA"]);
    let (mut c, mut events) = (server.conn(), server.conn());
    events.cmd("PSUBSCRIBE __keyevent*");
    let mut told = |c: &mut Conn, commands: &[&str]| {
        for command in commands {
            c.cmd(command);
        }
        c.cmd("PUBLISH __keyevent-end x");
        let mut seen = Vec::new();
        loop {
            let event = events.read();
            let words: Vec<&str> = event.trim_end_matches(']').split('"').collect();
            if words[5] == "__keyevent-end" {
                return seen.join(", ");
            }
            let name = words[5].rsplit(':').next().unwrap();
            seen.push(format!("{name} {}", words[7]));
        }
    };
    assert_eq!(
        told(&mut c, &["SADD a x y", "SMOVE a b x", "SMOVE a b y"]),
        "sadd a, srem a, sadd b, srem a, del a, sadd b"
    );
    // It is there already.
    assert_eq!(
        told(&mut c, &["SADD a x", "SMOVE a b x"]),
        "sadd a, srem a, del a"
    );
    assert_eq!(c.cmd("EXISTS a"), ":0");
    assert_eq!(c.cmd("SCARD b"), ":2");
}

/// One pattern given for reading and for writing is one pattern for both;
/// two patterns that a key matches, one for each, are not.
#[test]
fn acl_read_and_write_rules_of_one_pattern_add_up() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for (rules, keys) in [
        ("%R~a %W~a", "~a"),
        ("%W~a %R~a", "~a"),
        ("%R~a ~a", "~a"),
        ("~a %R~a", "~a"),
        ("%R~* %W~*", "~*"),
        ("%W~a %R~b %R~a", "~a %R~b"),
        ("%R~* %R~*", "%R~*"),
    ] {
        assert_eq!(c.cmd(&format!("ACL SETUSER u reset {rules}")), "+OK");
        let user = c.cmd("ACL GETUSER u");
        assert!(
            user.contains(&format!(r#""keys" "{keys}""#)),
            "{rules}: {user}"
        );
    }
    // Over two commands, and in a selector.
    c.cmd("ACL SETUSER u reset on >pw +@all %R~k* (%R~s* %W~s* +@all)");
    c.cmd("ACL SETUSER u %W~k*");
    // For each its own pattern: `ab` may be read under one and written
    // under the other, and `INCR` needs one that allows both.
    c.cmd("ACL SETUSER mix reset on nopass +@all %R~ab* %W~a*");
    for (user, command, allowed) in [
        ("u", "LMOVE k1 k2 LEFT RIGHT", true),
        ("u", "SMOVE k1 k2 m", true),
        ("u", "INCR k1", true),
        ("u", "INCR s1", true),
        ("u", "INCR z1", false),
        ("mix", "GET ab", true),
        ("mix", "SET ab 1", true),
        ("mix", "INCR ab", false),
    ] {
        let answer = c.cmd(&format!("ACL DRYRUN {user} {command}"));
        assert_eq!(answer == "+OK", allowed, "{user} {command}: {answer}");
    }
    c.cmd("RPUSH k1 x");
    assert_eq!(c.cmd("AUTH u pw"), "+OK");
    assert_eq!(c.cmd("LMOVE k1 k2 LEFT RIGHT"), r#""x""#);
    assert!(c.cmd("INCR z1").starts_with("-NOPERM"));
}

const AFTER_ALL: &str = "Adding a pattern after the * pattern";

/// A `~*` made of `%R~*` and `%W~*` takes the patterns given after it, the
/// same two again included, as in Redis; one given as `~*` refuses them.
#[test]
fn acl_every_key_made_of_two_rules_takes_more_patterns() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    for (password, keys) in [("one", "~*"), ("two", "~*"), ("three", "~*")] {
        let rules = format!("ACL SETUSER app on resetpass >{password} %R~* %W~* +@all");
        assert_eq!(c.cmd(&rules), "+OK", "{password}");
        assert!(
            c.cmd("ACL GETUSER app")
                .contains(&format!(r#""keys" "{keys}""#))
        );
        assert_eq!(server.conn().cmd(&format!("AUTH app {password}")), "+OK");
    }
    assert_eq!(c.cmd("ACL SETUSER app %R~foo ~bar"), "+OK");
    assert!(
        c.cmd("ACL GETUSER app")
            .contains(r#""keys" "~* %R~foo ~bar""#)
    );
    // In a selector, and with the two apart.
    let rules = "ACL SETUSER s reset %R~a %W~* ~b %R~* (%R~* %W~* %R~foo +get)";
    assert_eq!(c.cmd(rules), "+OK");
    let user = c.cmd("ACL GETUSER s");
    assert!(user.contains(r#""keys" "%R~a ~* ~b""#), "{user}");
    assert!(user.contains(r#""keys" "~* %R~foo""#), "{user}");
    // An explicit `~*`, first or after the two.
    for rules in [
        "~* %R~foo",
        "allkeys ~foo",
        "~* %R~*",
        "%R~* %W~* ~* ~foo",
        "(~* %R~foo +get)",
    ] {
        let refused = c.cmd(&format!("ACL SETUSER e reset {rules}"));
        assert!(refused.contains(AFTER_ALL), "{rules}: {refused}");
    }
}

/// `ACL SAVE` and `CONFIG REWRITE` write such a user so that it is the same
/// user after a restart; and users as 1.3.0 wrote them load.
#[test]
fn acl_every_key_made_of_two_rules_survives_a_restart() {
    // What 1.3.0 writes of `%R~* %W~* %R~foo`, for a user and a selector.
    const USERS: &str = "user default on nopass ~* &* +@all\n\
        user app on nopass %R~* %W~* %R~foo resetchannels +@all \
        (%R~* %W~* %R~foo resetchannels -@all +get)\n";
    let again = |server: &Server, when: &str| {
        let mut c = server.conn();
        let user = c.cmd("ACL GETUSER app");
        assert_eq!(
            user.matches(r#""keys" "~* %R~foo""#).count(),
            2,
            "{when}: {user}"
        );
        for rules in ["%R~* %W~* +@all", "%R~foo", "(%R~* %W~* %R~foo +get)"] {
            let set = c.cmd(&format!("ACL SETUSER app clearselectors {rules}"));
            assert_eq!(set, "+OK", "{when}: {rules}");
        }
        assert_eq!(c.cmd("ACL DRYRUN app INCR k"), "+OK", "{when}");
    };

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("users.acl"), USERS).unwrap();
    let args = ["--aclfile", "users.acl"];
    let mut server = Server::start_in(dir, &args);
    again(&server, "the file of 1.3.0");
    let mut c = server.conn();
    assert_eq!(c.cmd("ACL SAVE"), "+OK");
    let saved = std::fs::read_to_string(server.dir.path().join("users.acl")).unwrap();
    assert_eq!(saved.matches("%R~* %W~* %R~foo").count(), 2, "{saved}");
    assert_eq!(c.cmd("ACL LOAD"), "+OK");
    again(&server, "after ACL LOAD");
    server.restart(&args);
    again(&server, "after a restart");

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kividb.conf"), USERS).unwrap();
    let args = ["--configfile", "kividb.conf"];
    let mut server = Server::start_in(dir, &args);
    again(&server, "the user lines of 1.3.0");
    assert_eq!(server.conn().cmd("CONFIG REWRITE"), "+OK");
    server.restart(&args);
    again(&server, "after CONFIG REWRITE and a restart");
}

#[test]
fn acl_dryrun_checks_the_number_of_arguments_first() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmd("ACL SETUSER all reset on nopass +@all ~*");
    c.cmd("ACL SETUSER few reset on nopass +get ~a");
    for (command, name) in [
        ("GET", "get"),
        ("get a b", "get"),
        ("LMOVE a", "lmove"),
        ("CONFIG", "config"),
        ("CONFIG GET", "config|get"),
        ("OBJECT ENCODING", "object|encoding"),
    ] {
        for user in ["all", "few"] {
            assert_eq!(
                c.cmd(&format!("ACL DRYRUN {user} {command}")),
                format!("-ERR wrong number of arguments for '{name}' command"),
                "{user} {command}"
            );
        }
    }
    assert_eq!(c.cmd("ACL DRYRUN all GET a"), "+OK");
    assert_eq!(c.cmd("ACL DRYRUN all OBJECT HELP"), "+OK");
    assert_eq!(c.cmd("ACL DRYRUN all EVAL x 0"), "+OK");
}
