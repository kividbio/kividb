#![allow(clippy::disallowed_methods)]
// tests/search.rs
//
// FT.CREATE's schema, the query language, and FT.SEARCH's arguments and
// replies, over the wire.
//
// The first part is the report that came out of running LiteLLM's semantic
// cache (RedisVL) against v1.0.4: eight items, each with the commands it gave
// and the reply Redis Stack gives.
//
// One server is shared by every test; each uses its own index and key prefix.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

// ── RESP client (RESP2 and RESP3) ─────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum V {
    Str(String),
    Err(String),
    Int(i64),
    Double(f64),
    Arr(Vec<V>),
    Map(Vec<(V, V)>),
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
    fn arr(&self) -> &[V] {
        match self {
            V::Arr(v) => v,
            other => panic!("not an array: {other:?}"),
        }
    }
    fn ok(&self) -> bool {
        matches!(self, V::Str(s) if s == "OK")
    }
    fn err(&self) -> &str {
        match self {
            V::Err(e) => e,
            other => panic!("not an error: {other:?}"),
        }
    }
    /// The value under `name`: in a map, or in a flat `[name, value, …]` array.
    fn get(&self, name: &str) -> &V {
        let found = match self {
            V::Map(pairs) => pairs
                .iter()
                .find(|(k, _)| matches!(k, V::Str(k) if k == name))
                .map(|(_, v)| v),
            V::Arr(items) => items
                .chunks(2)
                .find(|pair| matches!(&pair[0], V::Str(k) if k == name))
                .map(|pair| &pair[1]),
            _ => None,
        };
        found.unwrap_or_else(|| panic!("no {name} in {self:?}"))
    }
    /// The document ids of an FT.SEARCH reply (RESP2), in order.
    fn ids(&self) -> Vec<String> {
        self.arr()[1..]
            .iter()
            .filter_map(|v| match v {
                V::Str(s) => Some(s.clone()),
                _ => None,
            })
            .collect()
    }
    /// The same, sorted — for queries whose order is not the point.
    fn id_set(&self) -> Vec<String> {
        let mut ids = self.ids();
        ids.sort();
        ids
    }
    /// The (id, score) pairs of an FT.SEARCH . WITHSCORES NOCONTENT reply.
    fn scores(&self) -> Vec<(String, f64)> {
        self.arr()[1..]
            .chunks(2)
            .map(|pair| (pair[0].s().to_string(), pair[1].s().parse().unwrap()))
            .collect()
    }
    /// Whether a flat `[name, value, …]` array has `name` set to `value`.
    fn has(&self, name: &str, value: &str) -> bool {
        self.arr()
            .chunks(2)
            .any(|p| matches!(p, [V::Str(n), V::Str(v)] if n == name && v == value))
    }
    /// A flat `[name, value, …]` array as pairs.
    fn pairs(&self) -> Vec<(String, String)> {
        self.arr()
            .chunks(2)
            .map(|pair| (pair[0].s().to_string(), pair[1].s().to_string()))
            .collect()
    }
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => {
                    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
                    let writer = s.try_clone().unwrap();
                    return Self {
                        reader: BufReader::new(s),
                        writer,
                    };
                }
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
                Err(e) => panic!("could not connect to port {port}: {e}"),
            }
        }
    }

    /// Arguments as bytes: a vector is not text.
    fn raw(&mut self, args: &[&[u8]]) -> V {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a);
            buf.extend_from_slice(b"\r\n");
        }
        self.writer.write_all(&buf).unwrap();
        self.read()
    }

    fn cmd(&mut self, args: &[&str]) -> V {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.raw(&args)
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
            "," => V::Double(rest.parse().unwrap()),
            "_" => V::Nil,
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
            "%" => {
                let n: usize = rest.parse().unwrap();
                V::Map((0..n).map(|_| (self.read(), self.read())).collect())
            }
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        }
    }
}

// ── Server ────────────────────────────────────────────────────────────────────

/// Whether nothing has `port`, asked with a socket that is bound and never
/// listens (see tests/generics.rs).
fn port_is_free(port: u16) -> bool {
    let Ok(probe) = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None) else {
        return false;
    };
    #[cfg(unix)]
    let _ = probe.set_reuse_address(true);
    probe
        .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], port)).into())
        .is_ok()
}

/// A port nothing listens on, outside the range the system hands out to
/// outgoing connections: a client dialling a server that is not listening
/// yet could otherwise be given the very port it dials, and talk to itself.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        let from = (std::process::id() as u16).wrapping_mul(37);
        let port = 10_000 + from.wrapping_add(step) % 20_000;
        if port_is_free(port) {
            return port;
        }
    }
}

fn port() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    *PORT.get_or_init(|| {
        let port = free_port();
        thread::spawn(move || {
            kividb::run_for_test(kividb::config::Config {
                port,
                bind: "127.0.0.1".to_string(),
                threads: 2,
                loglevel: "error".to_string(),
                io_model: kividb::config::IoModel::Tokio,
                configfile: "./kividb.conf".to_string(),
                ..Default::default()
            });
        });
        for _ in 0..200 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return port;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("server on port {port} did not start");
    })
}

fn conn() -> Conn {
    Conn::connect(port())
}

/// The scores of `query` on `index`, by id, against what Redis gave.
fn assert_scores(c: &mut Conn, index: &str, query: &str, extra: &[&str], want: &[(&str, f64)]) {
    let mut args = vec![
        "FT.SEARCH",
        index,
        query,
        "WITHSCORES",
        "NOCONTENT",
        "DIALECT",
        "2",
    ];
    args.extend_from_slice(extra);
    let reply = c.cmd(&args);
    let mut got = reply.scores();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let mut want: Vec<(String, f64)> = want.iter().map(|(k, s)| (k.to_string(), *s)).collect();
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got.iter().map(|g| &g.0).collect::<Vec<_>>(),
        want.iter().map(|w| &w.0).collect::<Vec<_>>(),
        "{query} {extra:?}: {reply:?}"
    );
    for ((id, g), (_, w)) in got.iter().zip(&want) {
        assert!(
            (g - w).abs() <= 1e-9 * w.abs().max(1.0),
            "{query} {extra:?}: {id} scored {g}, Redis {w}"
        );
    }
}

/// A server of its own, so `FT.CONFIG SET ON_TIMEOUT` and a large insert do
/// not share the process-wide index names of the other tests. `FT.CONFIG`
/// itself is still process-wide; fail tests restore `ON_TIMEOUT` at once.
fn own_conn() -> Conn {
    let port = free_port();
    thread::spawn(move || {
        kividb::run_for_test(kividb::config::Config {
            port,
            bind: "127.0.0.1".to_string(),
            threads: 2,
            loglevel: "error".to_string(),
            io_model: kividb::config::IoModel::Tokio,
            configfile: "./kividb.conf".to_string(),
            ..Default::default()
        });
    });
    for _ in 0..200 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Conn::connect(port);
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("server on port {port} did not start");
}

/// Held by every test that times a query out or sets `ON_TIMEOUT`, for the
/// whole test. `FT.CONFIG` is the process's, not a server's: one test's
/// `ON_TIMEOUT fail` turned the timeout of another, running at the same
/// time, into an error where it expected the warning (CI on #208).
fn timeout_test() -> std::sync::MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// `n` hashes `{prefix}{start}` …, pipelined so a timeout test can fill the
/// index without a round trip per document.
fn hset_many(c: &mut Conn, prefix: &str, start: usize, n: usize) {
    const BATCH: usize = 250;
    let mut i = 0;
    while i < n {
        let end = (i + BATCH).min(n);
        let keys: Vec<String> = (start + i..start + end)
            .map(|j| format!("{prefix}{j}"))
            .collect();
        let mut buf = Vec::new();
        for key in &keys {
            let args = ["HSET", key.as_str(), "t", "hello"];
            buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
            for a in args {
                buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
                buf.extend_from_slice(a.as_bytes());
                buf.extend_from_slice(b"\r\n");
            }
        }
        c.writer.write_all(&buf).unwrap();
        for _ in 0..keys.len() {
            assert!(matches!(c.read(), V::Int(_)), "HSET");
        }
        i = end;
    }
}

/// `n` hashes `{prefix}{start}` … with a TAG `c`, `red` for even numbers and
/// `blue` for odd, a TAG `r`, `rare` for one number in 8192 and `common` for
/// the rest, and a 4-dimension vector `v`, pipelined like [`hset_many`].
fn hset_tagged_many(c: &mut Conn, prefix: &str, start: usize, n: usize) {
    const BATCH: usize = 250;
    let mut i = 0;
    while i < n {
        let end = (i + BATCH).min(n);
        let mut buf = Vec::new();
        for j in start + i..start + end {
            let key = format!("{prefix}{j}");
            let tag: &[u8] = if j % 2 == 0 { b"red" } else { b"blue" };
            let rare: &[u8] = if j % 8192 == 1 { b"rare" } else { b"common" };
            let blob = vector(&[j as f32, 1.0, 2.0, 3.0]);
            let args: [&[u8]; 8] = [b"HSET", key.as_bytes(), b"c", tag, b"r", rare, b"v", &blob];
            buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
            for a in args {
                buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
                buf.extend_from_slice(a);
                buf.extend_from_slice(b"\r\n");
            }
        }
        c.writer.write_all(&buf).unwrap();
        for _ in start + i..start + end {
            assert!(matches!(c.read(), V::Int(_)), "HSET");
        }
        i = end;
    }
}

fn vector(floats: &[f32]) -> Vec<u8> {
    floats.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// `HSET key field value …` where one of the values is a vector.
fn hset_vector(c: &mut Conn, key: &str, fields: &[(&str, &str)], vec_field: &str, v: &[f32]) {
    let blob = vector(v);
    let mut args: Vec<&[u8]> = vec![b"HSET", key.as_bytes()];
    for (name, value) in fields {
        args.push(name.as_bytes());
        args.push(value.as_bytes());
    }
    args.push(vec_field.as_bytes());
    args.push(&blob);
    assert!(matches!(c.raw(&args), V::Int(_)));
}

/// FT.SEARCH with one vector parameter, `$q`, and whatever else is given.
fn search_with_vector(c: &mut Conn, index: &str, query: &str, q: &[f32], rest: &[&str]) -> V {
    let blob = vector(q);
    let mut args: Vec<&[u8]> = vec![b"FT.SEARCH", index.as_bytes(), query.as_bytes()];
    args.extend(rest.iter().map(|a| a.as_bytes()));
    args.extend([&b"PARAMS"[..], b"2", b"q", &blob, b"DIALECT", b"2"]);
    c.raw(&args)
}

// ══ The LiteLLM report ════════════════════════════════════════════════════════

/// Item 1: `FT.CREATE` rejects per-field schema options. Each of these was an
/// error; RedisVL always sends the first two.
#[test]
fn report_1_field_options_are_accepted() {
    let mut c = conn();
    for (n, schema) in [
        &["f", "TEXT", "WEIGHT", "1"][..],
        &["f", "TAG", "SEPARATOR", ","],
        &["f", "TEXT", "SORTABLE"],
        &["f", "TAG", "CASESENSITIVE"],
        &["f", "NUMERIC", "SORTABLE"],
        &[
            "f", "TEXT", "NOSTEM", "g", "TEXT", "PHONETIC", "dm:en", "h", "TAG", "SORTABLE", "UNF",
        ],
    ]
    .iter()
    .enumerate()
    {
        let index = format!("r1:i{n}");
        let prefix = format!("r1:{n}:");
        let mut args = vec![
            "FT.CREATE",
            index.as_str(),
            "ON",
            "HASH",
            "PREFIX",
            "1",
            prefix.as_str(),
            "SCHEMA",
        ];
        args.extend(schema.iter());
        let reply = c.cmd(&args);
        assert!(reply.ok(), "{schema:?}: {reply:?}");
    }

    // As RedisVL writes the semantic cache's index.
    let reply = c.cmd(&[
        "FT.CREATE",
        "r1:cache",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "r1:cache:",
        "SCHEMA",
        "prompt",
        "TEXT",
        "WEIGHT",
        "1",
        "response",
        "TEXT",
        "WEIGHT",
        "1",
        "litellm_cache_key",
        "TAG",
        "SEPARATOR",
        ",",
        "prompt_vector",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "3",
        "DISTANCE_METRIC",
        "COSINE",
    ]);
    assert!(reply.ok(), "{reply:?}");

    // FT.ALTER reads a schema the same way.
    let reply = c.cmd(&[
        "FT.ALTER",
        "r1:cache",
        "SCHEMA",
        "ADD",
        "model",
        "TAG",
        "SEPARATOR",
        "|",
        "tokens",
        "NUMERIC",
        "SORTABLE",
    ]);
    assert!(reply.ok(), "{reply:?}");
    let info = c.cmd(&["FT.INFO", "r1:cache"]);
    let attributes = info.get("attributes").arr();
    assert_eq!(attributes.len(), 6);
    let model = attributes[4].arr();
    assert_eq!(model[1].s(), "model");
    assert_eq!(model[5].s(), "TAG");
    assert_eq!((model[6].s(), model[7].s()), ("SEPARATOR", "|"));
}

/// Item 8: Say which option was refused, and for which field.
#[test]
fn report_8_schema_errors_name_the_problem() {
    let mut c = conn();
    let err = c.cmd(&["FT.CREATE", "r8:a", "SCHEMA", "k", "TAG", "WEIGHT", "1"]);
    assert_eq!(
        err.err(),
        "Unsupported option `WEIGHT` for TAG field `k`: it is an option of TEXT fields"
    );
    let err = c.cmd(&[
        "FT.CREATE",
        "r8:b",
        "SCHEMA",
        "n",
        "NUMERIC",
        "SEPARATOR",
        ",",
    ]);
    assert!(
        err.err().contains("`SEPARATOR` for NUMERIC field `n`"),
        "{err:?}"
    );
    let err = c.cmd(&["FT.CREATE", "r8:c", "SCHEMA", "f", "BLOB"]);
    assert_eq!(err.err(), "Invalid field type `BLOB` for field `f`");
    let err = c.cmd(&["FT.CREATE", "r8:d", "SCHEMA", "f"]);
    assert_eq!(err.err(), "Field `f` does not have a type");
    let err = c.cmd(&[
        "FT.CREATE",
        "r8:e",
        "ON",
        "HASH",
        "BOGUS",
        "SCHEMA",
        "f",
        "TEXT",
    ]);
    assert!(err.err().contains("Unknown argument `BOGUS`"), "{err:?}");
    let err = c.cmd(&["FT.CREATE", "r8:f", "ON", "HASH", "PREFIX", "1", "x:"]);
    assert_eq!(err.err(), "No schema found");
    // None of them left an index behind.
    for index in ["r8:a", "r8:b", "r8:c", "r8:d", "r8:e", "r8:f"] {
        assert!(
            c.cmd(&["FT.INFO", index])
                .err()
                .contains("Index not found: ")
        );
    }
    // An index that is there cannot be created again.
    assert!(c.cmd(&["FT.CREATE", "r8:ok", "SCHEMA", "f", "TEXT"]).ok());
    assert_eq!(
        c.cmd(&["FT.CREATE", "r8:ok", "SCHEMA", "f", "TEXT"]).err(),
        "Index already exists"
    );
}

fn cache_index(c: &mut Conn, index: &str, prefix: &str) {
    let reply = c.cmd(&[
        "FT.CREATE",
        index,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        prefix,
        "SCHEMA",
        "prompt",
        "TEXT",
        "WEIGHT",
        "1",
        "response",
        "TEXT",
        "litellm_cache_key",
        "TAG",
        "SEPARATOR",
        ",",
        "v",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "3",
        "DISTANCE_METRIC",
        "COSINE",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for (id, prompt, response, key, v) in [
        ("1", "hello there", "world", "abc", [1.0f32, 0.0, 0.0]),
        ("2", "something other", "thing", "xyz", [0.0, 1.0, 0.0]),
        ("3", "hello again", "again", "abc", [0.9, 0.3, 0.0]),
    ] {
        hset_vector(
            c,
            &format!("{prefix}{id}"),
            &[
                ("prompt", prompt),
                ("response", response),
                ("litellm_cache_key", key),
            ],
            "v",
            &v,
        );
    }
}

/// Item 2: `VECTOR_RANGE` queries returned nothing, with no error.
#[test]
fn report_2_vector_range() {
    let mut c = conn();
    cache_index(&mut c, "r2", "r2:");
    let q = [0.99f32, 0.1, 0.0];

    // The stored vector is at cosine distance ≈ 0.005 from the query.
    let reply = search_with_vector(
        &mut c,
        "r2",
        "@v:[VECTOR_RANGE 0.2 $q]=>{$YIELD_DISTANCE_AS: d}",
        &q,
        &["RETURN", "1", "d"],
    );
    assert_eq!(reply.arr()[0].i(), 2, "{reply:?}");
    // Nearest first.
    assert_eq!(reply.ids(), ["r2:1", "r2:3"]);
    let nearest = reply.arr()[2].pairs();
    assert_eq!(nearest[0].0, "d");
    let distance: f64 = nearest[0].1.parse().unwrap();
    assert!((distance - 0.00506).abs() < 0.0005, "{distance}");

    // The radius as a parameter, a filter beside the range, SORTBY the
    // distance, LIMIT — the query RedisVL sends for a cache lookup.
    let blob = vector(&q);
    let reply = c.raw(&[
        b"FT.SEARCH",
        b"r2",
        b"(@v:[VECTOR_RANGE $distance_threshold $vector]=>{$YIELD_DISTANCE_AS: vector_distance} @litellm_cache_key:{abc})",
        b"RETURN", b"4", b"response", b"prompt", b"vector_distance", b"litellm_cache_key",
        b"SORTBY", b"vector_distance", b"ASC", b"DIALECT", b"2", b"LIMIT", b"0", b"1",
        b"PARAMS", b"4", b"vector", &blob, b"distance_threshold", b"0.2",
    ]);
    assert_eq!(reply.arr()[0].i(), 2, "{reply:?}");
    assert_eq!(reply.ids(), ["r2:1"]);
    let fields = reply.arr()[2].pairs();
    assert_eq!(fields[0], ("response".to_string(), "world".to_string()));
    assert_eq!(fields[1], ("prompt".to_string(), "hello there".to_string()));
    assert_eq!(fields[2].0, "vector_distance");
    assert_eq!(
        fields[3],
        ("litellm_cache_key".to_string(), "abc".to_string())
    );

    // A filter that leaves nothing in range, and a radius that reaches
    // nothing.
    let reply = search_with_vector(
        &mut c,
        "r2",
        "(@v:[VECTOR_RANGE 0.2 $q] @litellm_cache_key:{xyz})",
        &q,
        &[],
    );
    assert_eq!(reply.arr()[0].i(), 0);
    let reply = search_with_vector(&mut c, "r2", "@v:[VECTOR_RANGE 0.0001 $q]", &q, &[]);
    assert_eq!(reply.arr()[0].i(), 0);
    // And one that reaches everything.
    let reply = search_with_vector(&mut c, "r2", "@v:[VECTOR_RANGE 2 $q]", &q, &["NOCONTENT"]);
    assert_eq!(reply.arr()[0].i(), 3);

    // KNN finds the same document, at the same distance.
    let knn = search_with_vector(
        &mut c,
        "r2",
        "*=>[KNN 1 @v $q AS d]",
        &q,
        &["RETURN", "1", "d"],
    );
    assert_eq!(knn.ids(), ["r2:1"]);
    assert_eq!(knn.arr()[2].pairs()[0].1, nearest[0].1);

    // Vector syntax that is not understood is an error, not an empty result.
    let reply = search_with_vector(&mut c, "r2", "*=>[NEAR 1 @v $q]", &q, &[]);
    assert!(
        reply.err().contains("unsupported vector query"),
        "{reply:?}"
    );
    let reply = c.cmd(&["FT.SEARCH", "r2", "@v:[VECTOR_RANGE 0.2 $missing]"]);
    assert!(reply.err().contains("No such parameter"), "{reply:?}");
    let reply = c.cmd(&[
        "FT.SEARCH",
        "r2",
        "@v:[VECTOR_RANGE 0.2 $q]",
        "PARAMS",
        "2",
        "q",
        "short",
    ]);
    assert!(
        reply.err().contains("does not match index's expected size"),
        "{reply:?}"
    );
}

/// Item 3: A search without a vector clause returned no document fields.
#[test]
fn report_3_fields_of_a_non_vector_search() {
    let mut c = conn();
    cache_index(&mut c, "r3", "r3:");

    let reply = c.cmd(&[
        "FT.SEARCH",
        "r3",
        "@litellm_cache_key:{xyz}",
        "RETURN",
        "1",
        "prompt",
        "DIALECT",
        "2",
    ]);
    assert_eq!(reply.arr()[0].i(), 1);
    assert_eq!(reply.ids(), ["r3:2"]);
    assert_eq!(
        reply.arr()[2].pairs(),
        [("prompt".to_string(), "something other".to_string())]
    );

    // No RETURN: every field of the hash.
    let reply = c.cmd(&["FT.SEARCH", "r3", "@litellm_cache_key:{xyz}"]);
    let names: Vec<String> = reply.arr()[2]
        .arr()
        .chunks(2)
        .map(|p| p[0].s().to_string())
        .collect();
    assert_eq!(names, ["litellm_cache_key", "prompt", "response", "v"]);

    // NOCONTENT, and RETURN 0: ids only.
    for flag in [&["NOCONTENT"][..], &["RETURN", "0"]] {
        let mut args = vec!["FT.SEARCH", "r3", "*"];
        args.extend(flag);
        let reply = c.cmd(&args);
        assert_eq!(reply.arr().len(), 4, "{flag:?}: {reply:?}");
        assert_eq!(reply.id_set(), ["r3:1", "r3:2", "r3:3"]);
    }

    // WITHSCORES: a score between each id and its fields.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "r3",
        "hello",
        "WITHSCORES",
        "RETURN",
        "1",
        "prompt",
    ]);
    assert_eq!(reply.arr()[0].i(), 2);
    let items = reply.arr();
    assert_eq!(items.len(), 7);
    assert!(items[2].s().parse::<f64>().unwrap() > 0.0);
    assert_eq!(items[3].pairs()[0].0, "prompt");

    // RETURN … AS, and a field that is not there is left out.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "r3",
        "@litellm_cache_key:{xyz}",
        "RETURN",
        "4",
        "prompt",
        "AS",
        "p",
        "nosuch",
    ]);
    assert_eq!(
        reply.arr()[2].pairs(),
        [("p".to_string(), "something other".to_string())]
    );
}

fn tenant_index(c: &mut Conn, index: &str, prefix: &str) {
    let reply = c.cmd(&[
        "FT.CREATE",
        index,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        prefix,
        "SCHEMA",
        "k",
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
    assert!(reply.ok(), "{reply:?}");
    hset_vector(
        c,
        &format!("{prefix}a"),
        &[("k", "tenantA")],
        "v",
        &[0.0, 0.0],
    );
    hset_vector(
        c,
        &format!("{prefix}b"),
        &[("k", "tenantB")],
        "v",
        &[1.0, 1.0],
    );
}

/// Item 4: Negation in a pre-filter was ignored: the excluded tenant's documents
/// came back.
#[test]
fn report_4_negation_in_a_prefilter() {
    let mut c = conn();
    tenant_index(&mut c, "r4", "r4:");
    let q = [0.1f32, 0.1];
    let reply = search_with_vector(
        &mut c,
        "r4",
        "(-@k:{tenantB})=>[KNN 5 @v $q AS d]",
        &q,
        &["NOCONTENT"],
    );
    assert_eq!(reply.id_set(), ["r4:a"]);
    let reply = search_with_vector(
        &mut c,
        "r4",
        "-@k:{tenantA}=>[KNN 5 @v $q AS d]",
        &q,
        &["NOCONTENT"],
    );
    assert_eq!(reply.id_set(), ["r4:b"]);
    // Without a vector clause too.
    assert_eq!(
        c.cmd(&["FT.SEARCH", "r4", "-@k:{tenantB}", "NOCONTENT"])
            .id_set(),
        ["r4:a"]
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "r4", "-@k:{nobody}", "NOCONTENT"])
            .id_set(),
        ["r4:a", "r4:b"]
    );

    // A filter that cannot be parsed is an error. It used to mean "everything".
    let reply = search_with_vector(&mut c, "r4", "(@k:{tenantA}=>[KNN 5 @v $q AS d]", &q, &[]);
    assert!(reply.err().starts_with("Syntax error"), "{reply:?}");
    let reply = search_with_vector(&mut c, "r4", "@nosuch:{x}=>[KNN 5 @v $q AS d]", &q, &[]);
    assert!(reply.err().starts_with("Unknown field"), "{reply:?}");
}

/// Item 5: OR across clauses returned nothing.
#[test]
fn report_5_or_across_clauses() {
    let mut c = conn();
    tenant_index(&mut c, "r5", "r5:");
    let q = [0.1f32, 0.1];
    for query in [
        "(@k:{tenantA}|@k:{nobody})=>[KNN 5 @v $q AS d]",
        "(@k:{tenantA} | @k:{nobody})=>[KNN 5 @v $q AS d]",
        "@k:{tenantA | nobody}=>[KNN 5 @v $q AS d]",
        "((@k:{nobody}) | (@k:{tenantA}))=>[KNN 5 @v $q AS d]",
    ] {
        let reply = search_with_vector(&mut c, "r5", query, &q, &["NOCONTENT"]);
        assert_eq!(reply.id_set(), ["r5:a"], "{query}");
    }
    let reply = search_with_vector(
        &mut c,
        "r5",
        "(@k:{tenantA}|@k:{tenantB})=>[KNN 5 @v $q AS d]",
        &q,
        &["NOCONTENT"],
    );
    // Both, nearest first.
    assert_eq!(reply.ids(), ["r5:a", "r5:b"]);
}

/// Item 6: Tag syntax without braces matched; on Redis it matches nothing.
#[test]
fn report_6_a_tag_field_is_queried_with_braces() {
    let mut c = conn();
    tenant_index(&mut c, "r6", "r6:");
    let q = [0.1f32, 0.1];
    let reply = search_with_vector(
        &mut c,
        "r6",
        "(@k:tenantA)=>[KNN 5 @v $q AS d]",
        &q,
        &["NOCONTENT"],
    );
    assert_eq!(reply.arr()[0].i(), 0, "{reply:?}");
    assert_eq!(c.cmd(&["FT.SEARCH", "r6", "@k:tenantA"]).arr()[0].i(), 0);
    assert_eq!(c.cmd(&["FT.SEARCH", "r6", "@k:{tenantA}"]).arr()[0].i(), 1);
}

/// Item 7: Under RESP3, FT.SEARCH (and FT.AGGREGATE, FT.INFO) answer with a map.
#[test]
fn report_7_resp3_replies_are_maps() {
    let mut c = conn();
    cache_index(&mut c, "r7", "r7:");
    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));

    let reply = c3.cmd(&[
        "FT.SEARCH",
        "r7",
        "@litellm_cache_key:{xyz}",
        "RETURN",
        "1",
        "prompt",
    ]);
    assert_eq!(reply.get("total_results").i(), 1);
    assert_eq!(reply.get("format").s(), "STRING");
    assert_eq!(reply.get("attributes").arr().len(), 0);
    assert_eq!(reply.get("warning").arr().len(), 0);
    let results = reply.get("results").arr();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].get("id").s(), "r7:2");
    assert_eq!(
        results[0].get("extra_attributes").get("prompt").s(),
        "something other"
    );
    assert_eq!(results[0].get("values").arr().len(), 0);

    // WITHSCORES adds the score; NOCONTENT takes the fields away.
    let reply = c3.cmd(&["FT.SEARCH", "r7", "hello", "WITHSCORES", "NOCONTENT"]);
    assert_eq!(reply.get("total_results").i(), 2);
    for result in reply.get("results").arr() {
        assert!(matches!(result.get("score"), V::Double(score) if *score > 0.0));
        assert!(matches!(result, V::Map(pairs) if pairs.len() == 3));
    }

    let reply = c3.cmd(&[
        "FT.AGGREGATE",
        "r7",
        "*",
        "LOAD",
        "1",
        "@prompt",
        "SORTBY",
        "1",
        "@prompt",
    ]);
    assert_eq!(reply.get("total_results").i(), 3);
    let rows = reply.get("results").arr();
    assert_eq!(
        rows[0].get("extra_attributes").get("prompt").s(),
        "hello again"
    );

    let info = c3.cmd(&["FT.INFO", "r7"]);
    assert_eq!(info.get("index_name").s(), "r7");
    assert_eq!(info.get("num_docs").i(), 3);
    assert_eq!(info.get("index_definition").get("key_type").s(), "HASH");

    // And the same connection under RESP2 gets arrays.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "r7",
        "@litellm_cache_key:{xyz}",
        "RETURN",
        "1",
        "prompt",
    ]);
    assert!(matches!(reply, V::Arr(_)));
}

// ══ The rest of the query language and of FT.SEARCH ═══════════════════════════

fn catalogue(c: &mut Conn, index: &str, prefix: &str) {
    let reply = c.cmd(&[
        "FT.CREATE",
        index,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        prefix,
        "SCHEMA",
        "title",
        "TEXT",
        "WEIGHT",
        "5",
        "body",
        "TEXT",
        "colour",
        "TAG",
        "SEPARATOR",
        ";",
        "sku",
        "TAG",
        "CASESENSITIVE",
        "price",
        "NUMERIC",
        "SORTABLE",
        "name",
        "AS",
        "label",
        "TEXT",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for (id, title, body, colour, sku, price, name) in [
        (
            "1",
            "Red running shoes",
            "light and fast, for the road",
            "red;white",
            "Ab-1",
            "50",
            "Sprint",
        ),
        (
            "2",
            "Blue running shorts",
            "quick-dry fabric",
            "blue",
            "ab-2",
            "20",
            "Dash",
        ),
        (
            "3",
            "Red rain jacket",
            "keeps the rain out; packs small",
            "red;dark green",
            "Cd-3",
            "90",
            "Storm",
        ),
        (
            "4",
            "Garden hose",
            "wi-fi enabled, somehow",
            "dark green",
            "Ef-4",
            "15",
            "Sprout",
        ),
    ] {
        let key = format!("{prefix}{id}");
        let reply = c.cmd(&[
            "HSET", &key, "title", title, "body", body, "colour", colour, "sku", sku, "price",
            price, "name", name,
        ]);
        assert!(matches!(reply, V::Int(_)));
    }
    // One document without a price.
    let key = format!("{prefix}5");
    c.cmd(&[
        "HSET",
        &key,
        "title",
        "Mystery box",
        "body",
        "who knows",
        "colour",
        "red",
    ]);
}

#[test]
fn words_phrases_and_wildcards() {
    let mut c = conn();
    catalogue(&mut c, "q1", "q1:");
    let ids = |c: &mut Conn, query: &str| {
        let reply = c.cmd(&["FT.SEARCH", "q1", query, "NOCONTENT", "LIMIT", "0", "50"]);
        assert!(matches!(reply, V::Arr(_)), "{query}: {reply:?}");
        reply.id_set()
    };
    assert_eq!(ids(&mut c, "running"), ["q1:1", "q1:2"]);
    assert_eq!(ids(&mut c, "red running"), ["q1:1"]);
    assert_eq!(ids(&mut c, "red | blue"), ["q1:1", "q1:2", "q1:3"]);
    assert_eq!(ids(&mut c, "red -running"), ["q1:3"]);
    assert_eq!(ids(&mut c, "(red | blue) running"), ["q1:1", "q1:2"]);
    assert_eq!(ids(&mut c, "\"running shoes\""), ["q1:1"]);
    assert!(ids(&mut c, "\"shoes running\"").is_empty());
    assert_eq!(ids(&mut c, "run*"), ["q1:1", "q1:2"]);
    assert_eq!(ids(&mut c, "*cket"), ["q1:3"]);
    assert_eq!(ids(&mut c, "*unn*"), ["q1:1", "q1:2"]);
    assert_eq!(ids(&mut c, "%jaket%"), ["q1:3"]);
    // In one field, and in either of two.
    assert_eq!(ids(&mut c, "@title:rain"), ["q1:3"]);
    assert_eq!(ids(&mut c, "@body:rain"), ["q1:3"]);
    assert_eq!(ids(&mut c, "@body:fast"), ["q1:1"]);
    assert!(ids(&mut c, "@title:fast").is_empty());
    assert_eq!(ids(&mut c, "@title|body:(fast | hose)"), ["q1:1", "q1:4"]);
    // A field under the name it was given with AS.
    assert_eq!(ids(&mut c, "@label:storm"), ["q1:3"]);
    assert!(
        c.cmd(&["FT.SEARCH", "q1", "@name:storm"])
            .err()
            .starts_with("Unknown field")
    );
    // Punctuation separates words — in the document and in the query.
    assert_eq!(ids(&mut c, "dry"), ["q1:2"]);
    assert_eq!(ids(&mut c, "wi-fi"), ["q1:4"]);
    assert_eq!(ids(&mut c, "fi"), ["q1:4"]);
    // Stopwords restrict nothing, and alone match nothing.
    assert_eq!(ids(&mut c, "the road"), ["q1:1"]);
    assert!(ids(&mut c, "the").is_empty());
    // Everything, and everything but.
    assert_eq!(ids(&mut c, "*").len(), 5);
    assert_eq!(ids(&mut c, "-red").len(), 3);
}

#[test]
fn tags_and_numbers() {
    let mut c = conn();
    catalogue(&mut c, "q2", "q2:");
    let ids = |c: &mut Conn, query: &str| {
        let reply = c.cmd(&["FT.SEARCH", "q2", query, "NOCONTENT", "LIMIT", "0", "50"]);
        assert!(matches!(reply, V::Arr(_)), "{query}: {reply:?}");
        reply.id_set()
    };
    // The field's separator is `;`, so `dark green` is one tag.
    assert_eq!(ids(&mut c, "@colour:{red}"), ["q2:1", "q2:3", "q2:5"]);
    assert_eq!(ids(&mut c, "@colour:{dark green}"), ["q2:3", "q2:4"]);
    assert_eq!(ids(&mut c, "@colour:{dark\\ green}"), ["q2:3", "q2:4"]);
    assert!(ids(&mut c, "@colour:{green}").is_empty());
    assert_eq!(ids(&mut c, "@colour:{white | blue}"), ["q2:1", "q2:2"]);
    assert_eq!(ids(&mut c, "@colour:{RED} @colour:{White}"), ["q2:1"]);
    assert_eq!(ids(&mut c, "@colour:{dark*}"), ["q2:3", "q2:4"]);
    // CASESENSITIVE
    assert_eq!(ids(&mut c, "@sku:{Ab\\-1}"), ["q2:1"]);
    assert!(ids(&mut c, "@sku:{ab\\-1}").is_empty());
    assert_eq!(ids(&mut c, "@sku:{ab\\-2}"), ["q2:2"]);

    assert_eq!(ids(&mut c, "@price:[20 50]"), ["q2:1", "q2:2"]);
    assert_eq!(ids(&mut c, "@price:[(20 50]"), ["q2:1"]);
    assert_eq!(ids(&mut c, "@price:[-inf (20]"), ["q2:4"]);
    assert_eq!(ids(&mut c, "@price:[90 +inf]"), ["q2:3"]);
    assert_eq!(ids(&mut c, "@price:[50]"), ["q2:1"]);
    assert_eq!(ids(&mut c, "@price==50"), ["q2:1"]);
    assert_eq!(ids(&mut c, "@price>=50"), ["q2:1", "q2:3"]);
    assert_eq!(ids(&mut c, "@price>50"), ["q2:3"]);
    assert_eq!(ids(&mut c, "@price<20"), ["q2:4"]);
    assert_eq!(ids(&mut c, "@price!=50"), ["q2:2", "q2:3", "q2:4"]);
    assert_eq!(ids(&mut c, "@price>15 @price<90 @colour:{red}"), ["q2:1"]);
    assert_eq!(
        ids(&mut c, "@colour:{red} -@price:[0 60]"),
        ["q2:3", "q2:5"]
    );

    // Parameters.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q2",
        "@colour:{$c} @price:[$lo $hi]",
        "NOCONTENT",
        "PARAMS",
        "6",
        "c",
        "red",
        "lo",
        "40",
        "hi",
        "60",
        "DIALECT",
        "2",
    ]);
    assert_eq!(reply.id_set(), ["q2:1"]);

    // FT.TAGVALS: the field's separator, the field's case rule.
    let values: Vec<String> = c
        .cmd(&["FT.TAGVALS", "q2", "colour"])
        .arr()
        .iter()
        .map(|v| v.s().to_string())
        .collect();
    assert_eq!(values, ["blue", "dark green", "red", "white"]);
    let values: Vec<String> = c
        .cmd(&["FT.TAGVALS", "q2", "sku"])
        .arr()
        .iter()
        .map(|v| v.s().to_string())
        .collect();
    assert_eq!(values, ["Ab-1", "Cd-3", "Ef-4", "ab-2"]);
}

/// In a TAG clause an escaped or quoted character is a character of the tag:
/// a prefix ends in a `*` as it is, a parameter begins with a `$` as it is,
/// and spaces are trimmed as they are. Each reply is Redis 8.12.2's.
#[test]
fn a_tag_clause_takes_escaped_and_quoted_characters_as_they_are() {
    let mut c = conn();
    let docs = [
        ("a", "US"),
        ("b", "US-EAST"),
        ("c", "US*"),
        ("d", "$US"),
        ("e", "BG"),
        ("f", "*"),
        ("g", r"a\b"),
        ("h", "é*"),
        ("i", "éa"),
        ("j", "US|BG"),
    ];
    let clauses = [
        (r"US*", "abcj"),
        (r"US\*", "c"),
        (r#""US*""#, "c"),
        (r#""US\*""#, "c"),
        (r#""US"*"#, "abcj"),
        (r"US\**", "c"),
        (r"\$US", "d"),
        (r#""$US""#, "d"),
        (r"\$U*", "d"),
        (r"\*", "f"),
        (r#""*""#, "f"),
        (r#""a\b""#, "g"),
        (r"a\\b", "g"),
        (r"é*", "hi"),
        (r"é\*", "h"),
        (r" US ", "a"),
        (r"US\ ", ""),
        (r"\ US", ""),
        (r"US\|BG", "j"),
        (r#""US|BG""#, "j"),
        (r"US\*|BG", "ce"),
        (r#"BG|\$US|"US*"|\*"#, "cdef"),
        // `$p` is `US`, and these are not it.
        (r"\$p", ""),
        (r#""$p""#, ""),
        (r"$p", "a"),
        (r"$star", "c"),
        (r"$escaped", "c"),
        (r"$dollar", "d"),
        (r"$pipe", "j"),
        (r"$backslash", "g"),
        (r"$p|\*", "af"),
    ];
    let q = vector(&[0.0, 0.0]);
    let params: [(&[u8], &[u8]); 7] = [
        (b"q", &q),
        (b"p", b"US"),
        (b"star", b"US*"),
        (b"escaped", br"US\*"),
        (b"dollar", b"$US"),
        (b"pipe", b"US|BG"),
        (b"backslash", br"a\b"),
    ];
    for (on, index) in [("HASH", "esc-h"), ("JSON", "esc-j")] {
        let json = on == "JSON";
        let mut args = vec!["FT.CREATE", index, "ON", on, "PREFIX", "1"];
        let prefix = format!("{index}:");
        args.extend([prefix.as_str(), "SCHEMA"]);
        for (path, name, rest) in [
            ("$.tag", "tag", &["TAG"][..]),
            ("$.body", "body", &["TEXT"]),
            (
                "$.v",
                "v",
                &[
                    "VECTOR",
                    "FLAT",
                    "6",
                    "TYPE",
                    "FLOAT32",
                    "DIM",
                    "2",
                    "DISTANCE_METRIC",
                    "L2",
                ],
            ),
        ] {
            if json {
                args.extend([path, "AS"]);
            }
            args.push(name);
            args.extend(rest);
        }
        let reply = c.cmd(&args);
        assert!(reply.ok(), "{reply:?}");
        for (id, tag) in docs {
            let key = format!("{prefix}{id}");
            if json {
                let tag = tag.replace('\\', r"\\");
                let doc = format!(r#"{{"tag":"{tag}","body":"hello","v":[1,0]}}"#);
                let reply = c.cmd(&["JSON.SET", &key, "$", &doc]);
                assert!(reply.ok(), "{reply:?}");
            } else {
                hset_vector(
                    &mut c,
                    &key,
                    &[("tag", tag), ("body", "hello")],
                    "v",
                    &[1.0, 0.0],
                );
            }
        }
        for (clause, want) in clauses {
            let want: Vec<String> = want.chars().map(|id| format!("{prefix}{id}")).collect();
            let tag = format!("@tag:{{{clause}}}");
            for query in [
                tag.clone(),
                format!("hello {tag}"),
                format!("({tag})=>[KNN 20 @v $q]"),
            ] {
                for dialect in ["2", "3", "4"] {
                    let mut args: Vec<&[u8]> = vec![
                        b"FT.SEARCH",
                        index.as_bytes(),
                        query.as_bytes(),
                        b"NOCONTENT",
                    ];
                    args.extend([&b"LIMIT"[..], b"0", b"50", b"DIALECT", dialect.as_bytes()]);
                    args.extend([&b"PARAMS"[..], b"14"]);
                    args.extend(params.iter().flat_map(|(name, value)| [*name, *value]));
                    let reply = c.raw(&args);
                    assert!(matches!(reply, V::Arr(_)), "{query}: {reply:?}");
                    assert_eq!(reply.id_set(), want, "{on} {query} dialect {dialect}");
                }
            }
        }
        // Dialect 1, which has no parameters, and the other commands that
        // take a query.
        for (clause, want) in [(r"US\*", "c"), (r"\$US", "d"), (r"\*", "f"), (r"US\ ", "")] {
            let want: Vec<String> = want.chars().map(|id| format!("{prefix}{id}")).collect();
            let query = format!("@tag:{{{clause}}}");
            let reply = c.cmd(&["FT.SEARCH", index, &query, "NOCONTENT", "DIALECT", "1"]);
            assert_eq!(reply.id_set(), want, "{on} {query} dialect 1");
            let reply = c.cmd(&["FT.AGGREGATE", index, &query, "LOAD", "1", "@__key"]);
            let mut keys: Vec<String> = rows(&reply)
                .iter()
                .map(|row| row[0].1.s().to_string())
                .collect();
            keys.sort();
            assert_eq!(keys, want, "{on} FT.AGGREGATE {query}");
        }
    }
}

#[test]
fn sorting_paging_and_what_is_returned() {
    let mut c = conn();
    catalogue(&mut c, "q3", "q3:");

    let reply = c.cmd(&["FT.SEARCH", "q3", "*", "SORTBY", "price", "NOCONTENT"]);
    // The document without a price comes last, whichever way round.
    assert_eq!(reply.ids(), ["q3:4", "q3:2", "q3:1", "q3:3", "q3:5"]);
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "*",
        "SORTBY",
        "price",
        "DESC",
        "NOCONTENT",
    ]);
    assert_eq!(reply.ids(), ["q3:3", "q3:1", "q3:2", "q3:4", "q3:5"]);
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "*",
        "SORTBY",
        "title",
        "ASC",
        "NOCONTENT",
    ]);
    assert_eq!(reply.ids(), ["q3:2", "q3:4", "q3:5", "q3:3", "q3:1"]);

    // LIMIT pages through the sorted set; the count is of all matches.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "*",
        "SORTBY",
        "price",
        "LIMIT",
        "1",
        "2",
        "NOCONTENT",
    ]);
    assert_eq!(reply.arr()[0].i(), 5);
    assert_eq!(reply.ids(), ["q3:2", "q3:1"]);
    let reply = c.cmd(&["FT.SEARCH", "q3", "*", "LIMIT", "0", "0"]);
    assert_eq!(reply.arr().len(), 1);
    assert_eq!(reply.arr()[0].i(), 5);

    // WITHSORTKEYS
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "@colour:{blue}",
        "SORTBY",
        "price",
        "WITHSORTKEYS",
        "NOCONTENT",
    ]);
    assert_eq!(reply.arr()[2].s(), "#20");

    // FILTER and INKEYS narrow the result.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "*",
        "FILTER",
        "price",
        "20",
        "(90",
        "NOCONTENT",
    ]);
    assert_eq!(reply.id_set(), ["q3:1", "q3:2"]);
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "red",
        "INKEYS",
        "2",
        "q3:3",
        "q3:4",
        "NOCONTENT",
    ]);
    assert_eq!(reply.id_set(), ["q3:3"]);

    // A match in a heavier field ranks first: `title` has WEIGHT 5.
    c.cmd(&["HSET", "q3:6", "title", "plain", "body", "hose hose hose"]);
    let reply = c.cmd(&["FT.SEARCH", "q3", "hose", "NOCONTENT"]);
    assert_eq!(reply.ids(), ["q3:4", "q3:6"]);

    // HIGHLIGHT marks the words that matched.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "q3",
        "rain",
        "RETURN",
        "2",
        "title",
        "body",
        "HIGHLIGHT",
        "TAGS",
        "[",
        "]",
    ]);
    let fields = reply.arr()[2].pairs();
    assert_eq!(fields[0].1, "Red [rain] jacket");
    assert_eq!(fields[1].1, "keeps the [rain] out; packs small");

    // Arguments that are not understood are refused.
    assert!(
        c.cmd(&["FT.SEARCH", "q3", "*", "BOGUS"])
            .err()
            .contains("Unknown argument `BOGUS`")
    );
    assert!(
        c.cmd(&["FT.SEARCH", "q3", "*", "LIMIT", "0"])
            .is_err_reply()
    );
    assert!(
        c.cmd(&["FT.SEARCH", "q3", "*", "DIALECT", "7"])
            .is_err_reply()
    );
    assert!(
        c.cmd(&["FT.SEARCH", "nosuch", "*"])
            .err()
            .contains("Index not found: ")
    );
}

impl V {
    fn is_err_reply(&self) -> bool {
        matches!(self, V::Err(_))
    }
}

/// `STOPWORDS 0`: an index with no stopwords at all.
#[test]
fn an_index_can_have_its_own_stopwords() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "q4",
            "PREFIX",
            "1",
            "q4:",
            "STOPWORDS",
            "0",
            "SCHEMA",
            "t",
            "TEXT"
        ])
        .ok()
    );
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "q4b",
            "PREFIX",
            "1",
            "q4:",
            "STOPWORDS",
            "2",
            "quick",
            "brown",
            "SCHEMA",
            "t",
            "TEXT",
        ])
        .ok()
    );
    c.cmd(&["HSET", "q4:1", "t", "the quick brown fox"]);
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q4", "the", "NOCONTENT"]).arr()[0].i(),
        1
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q4b", "the", "NOCONTENT"]).arr()[0].i(),
        1
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q4b", "quick", "NOCONTENT"]).arr()[0].i(),
        0
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q4b", "quick fox", "NOCONTENT"]).arr()[0].i(),
        1
    );
    let info = c.cmd(&["FT.INFO", "q4b"]);
    assert_eq!(info.get("stopwords_list").arr().len(), 2);
}

/// A TEXT field added to an index that already has documents is searchable
/// for those documents too.
#[test]
fn a_field_added_with_alter_covers_existing_documents() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "q5",
            "PREFIX",
            "1",
            "q5:",
            "SCHEMA",
            "a",
            "TEXT"
        ])
        .ok()
    );
    c.cmd(&["HSET", "q5:1", "a", "first", "b", "second", "n", "7"]);
    assert!(
        c.cmd(&["FT.SEARCH", "q5", "@b:second"])
            .err()
            .starts_with("Unknown field")
    );
    assert!(
        c.cmd(&[
            "FT.ALTER", "q5", "SCHEMA", "ADD", "b", "TEXT", "n", "NUMERIC", "SORTABLE"
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q5", "@b:second", "NOCONTENT"]).ids(),
        ["q5:1"]
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q5", "second", "NOCONTENT"]).ids(),
        ["q5:1"]
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "q5", "@n:[7 7]", "NOCONTENT"]).ids(),
        ["q5:1"]
    );
    assert!(
        c.cmd(&["FT.ALTER", "q5", "SCHEMA", "ADD", "b", "TEXT"])
            .err()
            .contains("Duplicate field")
    );
}

/// FT.INFO in Redis's shape: what RedisVL reads an index's schema back from.
#[test]
fn info_describes_the_schema() {
    let mut c = conn();
    catalogue(&mut c, "q6", "q6:");
    let info = c.cmd(&["FT.INFO", "q6"]);
    assert_eq!(info.get("index_name").s(), "q6");
    let definition = info.get("index_definition");
    assert_eq!(definition.get("key_type").s(), "HASH");
    assert_eq!(definition.get("prefixes").arr()[0].s(), "q6:");
    assert_eq!(info.get("num_docs").i(), 5);

    let attributes: Vec<Vec<String>> = info
        .get("attributes")
        .arr()
        .iter()
        .map(|a| {
            a.arr()
                .iter()
                .map(|v| match v {
                    V::Int(n) => n.to_string(),
                    other => other.s().to_string(),
                })
                .collect()
        })
        .collect();
    assert_eq!(
        attributes[0],
        [
            "identifier",
            "title",
            "attribute",
            "title",
            "type",
            "TEXT",
            "WEIGHT",
            "5"
        ]
    );
    assert_eq!(
        attributes[2],
        [
            "identifier",
            "colour",
            "attribute",
            "colour",
            "type",
            "TAG",
            "SEPARATOR",
            ";"
        ]
    );
    assert_eq!(
        attributes[3],
        [
            "identifier",
            "sku",
            "attribute",
            "sku",
            "type",
            "TAG",
            "SEPARATOR",
            ",",
            "CASESENSITIVE"
        ]
    );
    assert_eq!(
        attributes[4],
        [
            "identifier",
            "price",
            "attribute",
            "price",
            "type",
            "NUMERIC",
            "SORTABLE"
        ]
    );
    assert_eq!(
        attributes[5],
        [
            "identifier",
            "name",
            "attribute",
            "label",
            "type",
            "TEXT",
            "WEIGHT",
            "1"
        ]
    );

    assert!(
        c.cmd(&[
            "FT.CREATE",
            "q6v",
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
            "IP",
            "M",
            "8",
            "EF_CONSTRUCTION",
            "100",
        ])
        .ok()
    );
    let info = c.cmd(&["FT.INFO", "q6v"]);
    let v = &info.get("attributes").arr()[0];
    assert_eq!(v.get("type").s(), "VECTOR");
    assert_eq!(v.get("algorithm").s(), "HNSW");
    assert_eq!(v.get("data_type").s(), "FLOAT32");
    assert_eq!(v.get("dim").i(), 4);
    assert_eq!(v.get("distance_metric").s(), "IP");
}

/// FT.AGGREGATE shows what it was asked for.
/// The strings of `FT.AGGREGATE`'s `FILTER` and `APPLY` and of `FT.HYBRID`'s
/// steps are read as Redis 8.12.2 reads them: in quotes of either kind, to the
/// first of them that is not escaped, and what they hold is text.
#[test]
fn an_expression_reads_its_strings_as_text() {
    let mut c = conn();
    let docs = [
        ("a", "US"),
        ("b", "$US"),
        ("c", "US*"),
        ("d", "a\"b"),
        ("e", r"a\b"),
        ("f", "it's"),
        ("g", "x y"),
        ("h", "zz\" || \"1"),
        ("i", "é日"),
        ("j", r"a\"),
    ];
    let reply = c.cmd(&[
        "FT.CREATE",
        "strs",
        "PREFIX",
        "1",
        "strs:",
        "SCHEMA",
        "t",
        "TAG",
        "SEPARATOR",
        ";",
        "body",
        "TEXT",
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
    assert!(reply.ok(), "{reply:?}");
    for (id, tag) in docs {
        let fields = [("t", tag), ("body", "hello")];
        hset_vector(&mut c, &format!("strs:{id}"), &fields, "v", &[1.0, 0.0]);
    }
    let q = vector(&[0.0, 0.0]);
    for (filter, want) in [
        (r#"@t=="US""#, "a"),
        ("@t=='US'", "a"),
        ("@t=='$US'", "b"),
        (r#"@t=="\$US""#, "b"),
        ("@t=='US*'", "c"),
        (r"@t=='US\*'", "c"),
        (r#"@t=="a\"b""#, "d"),
        (r#"@t=='a"b'"#, "d"),
        (r#"@t=="a\\b""#, "e"),
        (r#"@t=="a\b""#, "e"),
        (r#"@t=="it's""#, "f"),
        (r"@t=='it\'s'", "f"),
        (r"@t=='x\ y'", "g"),
        // What follows an escaped quote is the string's, not an expression.
        (r#"@t=="zz\" || \"1""#, "h"),
        (r"@t=='zz\' || \'1'", ""),
        (r#"@t=="no\" || \"1""#, ""),
        (r#"@t=="no\") || (\"1""#, ""),
        ("@t=='é日'", "i"),
        (r#"@t=="a\\""#, "j"),
        (r#"@t=="a\""#, "j"),
        (r#"@t=="US" || @t=='$US'"#, "ab"),
        ("startswith(@t,'US')", "ac"),
        (r"contains(@t,'\*')", "c"),
        (r#"contains(@t,"\"")"#, "dh"),
        (r"@t=='$p'", ""),
    ] {
        let want: Vec<String> = want.chars().map(|id| format!("strs:{id}")).collect();
        let keys = |rows: &V| -> Vec<String> {
            let mut keys: Vec<String> = rows
                .arr()
                .iter()
                .map(|row| row.arr()[1].s().to_string())
                .collect();
            keys.sort();
            keys
        };
        let reply = c.cmd(&[
            "FT.AGGREGATE",
            "strs",
            "*",
            "PARAMS",
            "2",
            "p",
            "US",
            "LOAD",
            "2",
            "@__key",
            "@t",
            "FILTER",
            filter,
            "DIALECT",
            "2",
        ]);
        let V::Arr(items) = &reply else {
            panic!("{filter}: {reply:?}")
        };
        assert_eq!(keys(&V::Arr(items[1..].to_vec())), want, "{filter}");
        let mut args: Vec<&[u8]> = vec![b"FT.HYBRID", b"strs", b"SEARCH", b"hello", b"VSIM"];
        args.extend([&b"@v"[..], b"$q", b"KNN", b"2", b"K", b"20", b"LOAD", b"2"]);
        args.extend([&b"@__key"[..], b"@t", b"FILTER", filter.as_bytes()]);
        args.extend([
            &b"LIMIT"[..],
            b"0",
            b"50",
            b"COMBINE",
            b"RRF",
            b"2",
            b"WINDOW",
            b"50",
        ]);
        args.extend([&b"PARAMS"[..], b"2", b"q", &q]);
        let reply = c.raw(&args);
        assert!(matches!(reply, V::Arr(_)), "{filter}: {reply:?}");
        assert_eq!(keys(reply.get("results")), want, "FT.HYBRID {filter}");
    }
    let applied = |c: &mut Conn, expr: &str| {
        let reply = c.cmd(&[
            "FT.AGGREGATE",
            "strs",
            "@t:{US}",
            "LOAD",
            "1",
            "@t",
            "APPLY",
            expr,
            "AS",
            "x",
        ]);
        reply.arr()[1].get("x").s().to_string()
    };
    for (expr, text) in [
        (r#"'say "hi"'"#, r#"say "hi""#),
        (r#"format("%s=\"%s\"",@t,'$x')"#, r#"US="$x""#),
        (r#"upper("a\\b")"#, r"A\B"),
        ("format('é%s',@t)", "éUS"),
        ("'$p'", "$p"),
        ("2^3", "8"),
        ("case(@t=='US','yes','no')", "yes"),
    ] {
        assert_eq!(applied(&mut c, expr), text, "{expr}");
    }
}

/// A `FILTER` or an `APPLY` that is not an expression from its first character
/// to its last is an error, whatever the query finds, and so is one with no
/// name after its `AS`.
#[test]
fn an_expression_that_does_not_read_whole_is_an_error() {
    let mut c = conn();
    let reply = c.cmd(&[
        "FT.CREATE",
        "whole",
        "PREFIX",
        "1",
        "whole:",
        "SCHEMA",
        "t",
        "TAG",
    ]);
    assert!(reply.ok(), "{reply:?}");
    assert_eq!(c.cmd(&["HSET", "whole:1", "t", "US"]), V::Int(1));
    for query in ["*", "@t:{none}"] {
        for step in ["FILTER", "APPLY"] {
            for (expr, error) in [
                ("", "Syntax error at offset 0 near ''"),
                (r#"@t=="US"#, r#"Syntax error at offset 4 near '"US'"#),
                ("@t=='BG' 1", "Syntax error at offset 9 near '1'"),
                ("@t==$p", "Syntax error at offset 4 near '$p'"),
                ("@t=='BG' # 1", "Syntax error at offset 9 near '# 1'"),
                ("(@t=='BG'", "Syntax error at offset 9 near ''"),
                ("nosuch(@t)", "Unknown function name 'nosuch'"),
                (
                    "!upper()",
                    "Function 'upper' expects 1 arguments, but got 0",
                ),
            ] {
                for command in [
                    &["FT.AGGREGATE", "whole", query][..],
                    &["FT.PROFILE", "whole", "AGGREGATE", "QUERY", query],
                ] {
                    let mut args = command.to_vec();
                    args.extend(["LOAD", "1", "@t", step, expr]);
                    let reply = c.cmd(&args);
                    assert_eq!(reply, V::Err(error.into()), "{args:?}");
                }
            }
        }
        let mut deep = "(".repeat(500);
        deep.push('1');
        for bad in [
            &["FILTER"][..],
            &["APPLY"],
            &["APPLY", "1", "AS"],
            &["FILTER", &deep],
        ] {
            let mut args = vec!["FT.AGGREGATE", "whole", query];
            args.extend(bad);
            assert!(matches!(c.cmd(&args), V::Err(_)), "{bad:?}");
        }
        let reply = c.raw(&[
            b"FT.AGGREGATE",
            b"whole",
            query.as_bytes(),
            b"FILTER",
            b"@t!=\"\xff\"",
        ]);
        assert!(matches!(reply, V::Err(_)), "{reply:?}");
    }
}

/// Two texts compare as texts and a number with numbers, as in Redis 8.12.2:
/// a NUMERIC field, a number a step or a reducer computed, and a literal are
/// numbers; any other field is a text, from a hash and from JSON.
#[test]
fn an_expression_compares_texts_as_texts() {
    let mut c = conn();
    for (on, index) in [("HASH", "cmp-h"), ("JSON", "cmp-j")] {
        let prefix = format!("{index}:");
        let mut args = vec![
            "FT.CREATE",
            index,
            "ON",
            on,
            "PREFIX",
            "1",
            &prefix,
            "SCHEMA",
        ];
        for (path, name, ty) in [
            ("$.t", "t", "TAG"),
            ("$.x", "x", "TEXT"),
            ("$.n", "n", "NUMERIC"),
        ] {
            if on == "JSON" {
                args.extend([path, "AS"]);
            }
            args.extend([name, ty]);
        }
        assert!(c.cmd(&args).ok());
        for (id, t, n) in [("a", "100", "100"), ("b", "1e2", "9"), ("c", "US", "7")] {
            let key = format!("{prefix}{id}");
            let reply = if on == "JSON" {
                let doc = format!(r#"{{"t":"{t}","x":"{t}","n":{n}}}"#);
                c.cmd(&["JSON.SET", &key, "$", &doc])
            } else {
                c.cmd(&["HSET", &key, "t", t, "x", t, "n", n])
            };
            assert!(!matches!(reply, V::Err(_)), "{reply:?}");
        }
        for (filter, want) in [
            (r#"@t == "100""#, "a"),
            (r#"@t == "1e2""#, "b"),
            (r#"@x == "1e2""#, "b"),
            (r#"@t != "100""#, "bc"),
            ("@t == 100", "ab"),
            (r#"@t >= "V""#, ""),
            (r#"@t >= "U""#, "c"),
            (r#"@t < "9""#, "ab"),
            (r#"@x <= "1e""#, "a"),
            ("@t < 1000", "ab"),
            ("@t >= 0", "ab"),
            ("@n < 10", "bc"),
            (r#"@n < "10""#, "bc"),
            (r#"@n == "1e2""#, "a"),
            ("@t == @x", "abc"),
            ("@t == @n", "a"),
        ] {
            let reply = c.cmd(&[
                "FT.AGGREGATE",
                index,
                "*",
                "LOAD",
                "4",
                "@__key",
                "@t",
                "@x",
                "@n",
                "FILTER",
                filter,
            ]);
            let mut keys: Vec<String> = reply.arr()[1..]
                .iter()
                .map(|row| row.get("__key").s().to_string())
                .collect();
            keys.sort();
            let want: Vec<String> = want.chars().map(|id| format!("{prefix}{id}")).collect();
            assert_eq!(keys, want, "{on} {filter}");
        }
    }
    // After a GROUPBY, and from one APPLY to the next.
    for (steps, want) in [
        (
            &["GROUPBY", "0", "REDUCE", "COUNT", "0", "AS", "q"][..],
            "1",
        ),
        (
            &[
                "GROUPBY",
                "0",
                "REDUCE",
                "COUNT_DISTINCT",
                "1",
                "@t",
                "AS",
                "q",
            ],
            "1",
        ),
        (
            &["GROUPBY", "1", "@t", "REDUCE", "COUNT", "0", "AS", "q"],
            "3",
        ),
    ] {
        for filter in [r#"@q < "10""#, r#"@q == "1.0" || @q == "3.0""#] {
            let mut args = vec!["FT.AGGREGATE", "cmp-h", "*"];
            args.extend(steps);
            args.extend(["FILTER", filter]);
            let reply = c.cmd(&args);
            assert_eq!((reply.arr().len() - 1).to_string(), want, "{args:?}");
        }
    }
    for (first, second, want) in [
        ("@n", r#"@q == "100.0""#, "1"),
        ("@t", r#"@q == "100.0""#, "0"),
        ("to_str(@n)", r#"@q < "9""#, "1"),
        ("@n * 1", r#"@q < "9""#, "0"),
    ] {
        let reply = c.cmd(&[
            "FT.AGGREGATE",
            "cmp-h",
            "@n:[100 100]",
            "LOAD",
            "2",
            "@t",
            "@n",
            "APPLY",
            first,
            "AS",
            "q",
            "APPLY",
            second,
            "AS",
            "z",
        ]);
        assert_eq!(reply.arr()[1].get("z").s(), want, "{first}, {second}");
    }
}

/// A NUMERIC field and the scores are numbers in `FT.HYBRID`'s steps too, and
/// written as numbers.
#[test]
fn a_numeric_field_is_a_number_in_hybrid_steps() {
    let mut c = conn();
    let reply = c.cmd(&[
        "FT.CREATE",
        "hyn",
        "PREFIX",
        "1",
        "hyn:",
        "SCHEMA",
        "n",
        "NUMERIC",
        "t",
        "TAG",
        "body",
        "TEXT",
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
    assert!(reply.ok(), "{reply:?}");
    let fields = [("n", "05.50"), ("t", "05.50"), ("body", "hello")];
    hset_vector(&mut c, "hyn:1", &fields, "v", &[1.0, 0.0]);
    let q = vector(&[0.0, 0.0]);
    for (filter, found) in [
        (r#"@n == "5.5""#, 1),
        (r#"@n < "10""#, 1),
        (r#"@t == "5.5""#, 0),
        (r#"@t < "10""#, 1),
        ("@__score < 1", 1),
        (r#"@__score < "1""#, 1),
    ] {
        let mut args: Vec<&[u8]> = vec![b"FT.HYBRID", b"hyn", b"SEARCH", b"hello", b"VSIM"];
        args.extend([&b"@v"[..], b"$q", b"LOAD", b"3", b"@n", b"@t", b"@__score"]);
        args.extend([&b"FILTER"[..], filter.as_bytes(), b"PARAMS", b"2", b"q", &q]);
        let reply = c.raw(&args);
        let rows = reply.get("results").arr();
        assert_eq!(rows.len(), found, "{filter}: {reply:?}");
        if found > 0 {
            assert_eq!(rows[0].get("n").s(), "5.5");
            assert_eq!(rows[0].get("t").s(), "05.50");
        }
    }
}

/// `FT.AGGREGATE` takes the clauses and options it knows, and refuses any
/// other word: the rest of an expression sent as several arguments, a clause
/// misspelt.
#[test]
fn an_aggregation_refuses_words_it_does_not_know() {
    let mut c = conn();
    let reply = c.cmd(&[
        "FT.CREATE",
        "words",
        "PREFIX",
        "1",
        "words:",
        "SCHEMA",
        "t",
        "TAG",
    ]);
    assert!(reply.ok(), "{reply:?}");
    assert_eq!(c.cmd(&["HSET", "words:1", "t", "US"]), V::Int(1));
    let run = |c: &mut Conn, words: &[&str]| {
        let mut args = vec!["FT.AGGREGATE", "words", "*"];
        args.extend(words);
        c.cmd(&args)
    };
    for (words, unknown, at) in [
        (&["FILTER", "@t", "==", "US"][..], "==", 5),
        (&["FILTER", "1", "AS", "q"], "AS", 5),
        (&["FILTTER", "1"], "FILTTER", 3),
        (&["LIMITT", "0", "1"], "LIMITT", 3),
        (&["APPLY", "1", "x"], "x", 5),
        (&["GROUPBY", "1", "@t", "AS", "q"], "AS", 6),
        (&["LIMIT", "0", "1", "2"], "2", 6),
        (&["SORTBY", "1", "@t", "DESC"], "DESC", 6),
        (&["COUNT", "2"], "COUNT", 3),
        (&[""], "", 3),
    ] {
        let want = format!("Unknown argument `{unknown}` at position {at} for <main>");
        assert_eq!(run(&mut c, words), V::Err(want), "{words:?}");
    }
    for words in [&["INKEYS", "1", "words:1"][..], &["DIALECT"], &["SCORER"]] {
        assert!(matches!(run(&mut c, words), V::Err(_)), "{words:?}");
    }
    // What Redis takes, and what its clients send.
    for words in [
        &[
            "VERBATIM", "LOAD", "1", "@t", "TIMEOUT", "1000", "DIALECT", "2",
        ][..],
        &["LOAD", "*", "WITHCURSOR", "COUNT", "10", "MAXIDLE", "1000"],
        &["WITHCURSOR", "MAXIDLE", "1000", "COUNT", "10"],
        &[
            "ADDSCORES",
            "SCORER",
            "TFIDF",
            "PARAMS",
            "2",
            "a",
            "b",
            "DIALECT",
            "2",
        ],
        &["WITHSCHEMA", "NOSTOPWORDS", "SLOP", "1", "INORDER"],
        &[
            "LANGUAGE", "english", "FORMAT", "STRING", "EXPANDER", "x", "PAYLOAD", "FILTER",
        ],
        &[
            "SORTBY",
            "2",
            "@t",
            "ASC",
            "MAX",
            "3",
            "WITHCOUNT",
            "LIMIT",
            "0",
            "1",
        ],
        &[
            "GROUPBY", "1", "@t", "REDUCE", "COUNT", "0", "AS", "FILTER", "limit", "0", "1",
        ],
        &["APPLY", "1", "AS", "junk", "FILTER", "1", "FILTER", "@junk"],
    ] {
        let reply = run(&mut c, words);
        assert!(!matches!(reply, V::Err(_)), "{words:?}: {reply:?}");
    }
}

/// An expression costs what its parts cost, and a query whose expressions make
/// texts without end is an error, not an answer cut short.
#[test]
fn expressions_are_bounded_in_time_and_in_what_they_make() {
    let mut c = own_conn();
    let reply = c.cmd(&[
        "FT.CREATE",
        "cost",
        "PREFIX",
        "1",
        "cost:",
        "SCHEMA",
        "n",
        "NUMERIC",
    ]);
    assert!(reply.ok(), "{reply:?}");
    let big = "x".repeat(1 << 20);
    c.cmd(&["HSET", "cost:1", "n", "1", "q", "x", "big", &big]);
    let run = |c: &mut Conn, words: &[&str]| {
        let mut args = vec!["FT.AGGREGATE", "cost", "*", "LOAD", "3", "@n", "@q", "@big"];
        args.extend(words);
        let started = Instant::now();
        let reply = c.cmd(&args);
        assert!(started.elapsed() < Duration::from_secs(20), "{args:?}");
        reply
    };
    let deep = format!("{}@n{}", "exists(".repeat(60), ")".repeat(60));
    let reply = run(&mut c, &["APPLY", &deep, "AS", "z"]);
    assert_eq!(reply.arr()[1].get("z").s(), "1");
    for double in ["@q+@q", "format('%s%s',@q,@q)"] {
        let steps: Vec<&str> = std::iter::repeat_n(["APPLY", double, "AS", "q"], 60)
            .flatten()
            .collect();
        let reply = run(&mut c, &steps);
        assert!(
            matches!(&reply, V::Err(e) if e.contains("are too large")),
            "{double}: {}",
            &format!("{reply:?}")[..100]
        );
    }
    // The deadline holds within the one row there is.
    let long = vec!["contains(upper(lower(@big)),'y')"; 70].join("||");
    let mut steps = Vec::new();
    for _ in 0..40 {
        steps.extend(["APPLY", &long, "AS", "z"]);
    }
    steps.extend(["TIMEOUT", "50"]);
    let started = Instant::now();
    let reply = run(&mut c, &steps);
    assert!(!matches!(reply, V::Err(_)), "{reply:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    // An expression of far too many parts is refused as soon as that is seen.
    let started = Instant::now();
    let parts = "1+".repeat(10 << 20);
    assert!(matches!(run(&mut c, &["FILTER", &parts]), V::Err(_)));
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// A text that begins with a byte a row marks its numbers with is itself, in
/// a comparison and from one step to the next.
#[test]
fn a_text_that_begins_with_a_control_byte_is_itself() {
    let mut c = conn();
    let reply = c.cmd(&[
        "FT.CREATE",
        "ctl",
        "PREFIX",
        "1",
        "ctl:",
        "SCHEMA",
        "n",
        "NUMERIC",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for (i, text) in ["\u{2}4059000000000000", "\u{3}\u{3}x", "\u{1}[1]"]
        .iter()
        .enumerate()
    {
        let n = i.to_string();
        c.cmd(&["HSET", &format!("ctl:{i}"), "n", &n, "u", text]);
        for apply in ["@u", "@u+''", "format('%s',@u)"] {
            let reply = c.cmd(&[
                "FT.AGGREGATE",
                "ctl",
                &format!("@n:[{n} {n}]"),
                "LOAD",
                "1",
                "@u",
                "APPLY",
                apply,
                "AS",
                "q",
                "APPLY",
                "@q==@u",
                "AS",
                "same",
            ]);
            assert_eq!(reply.arr()[1].get("q").s(), *text, "{apply}");
            assert_eq!(reply.arr()[1].get("same").s(), "1", "{apply}");
        }
    }
}

/// An index's `FILTER` reads its strings as `FT.AGGREGATE`'s does.
#[test]
fn an_index_filter_reads_its_strings_as_text() {
    let mut c = own_conn();
    for (at, (filter, tag)) in [
        (r#"@t=="a\"b""#, "a\"b"),
        ("@t=='$US'", "$US"),
        (r#"@t=="a\\b""#, r"a\b"),
    ]
    .into_iter()
    .enumerate()
    {
        let (index, prefix) = (format!("fs{at}"), format!("fs{at}:"));
        let reply = c.cmd(&[
            "FT.CREATE",
            &index,
            "PREFIX",
            "1",
            &prefix,
            "FILTER",
            filter,
            "SCHEMA",
            "t",
            "TAG",
        ]);
        assert!(reply.ok(), "{filter}: {reply:?}");
        for (id, tag) in [("1", tag), ("2", "US"), ("3", "a")] {
            c.cmd(&["HSET", &format!("{prefix}{id}"), "t", tag]);
        }
        let reply = c.cmd(&["FT.SEARCH", &index, "*", "NOCONTENT"]);
        assert_eq!(reply.ids(), [format!("{prefix}1")], "{filter}");
    }
}

/// In a text phrase `$p` is characters, and names no parameter.
#[test]
fn a_quoted_phrase_names_no_parameter() {
    let mut c = conn();
    let reply = c.cmd(&[
        "FT.CREATE",
        "qp",
        "PREFIX",
        "1",
        "qp:",
        "SCHEMA",
        "body",
        "TEXT",
    ]);
    assert!(reply.ok(), "{reply:?}");
    c.cmd(&["HSET", "qp:1", "body", "hello world"]);
    c.cmd(&["HSET", "qp:2", "body", "p"]);
    for (query, want) in [
        (r#""$p""#, &["qp:2"][..]),
        (r#"@body:"$p""#, &["qp:2"]),
        ("$p", &["qp:1"]),
        ("@body:$p", &["qp:1"]),
    ] {
        let reply = c.cmd(&[
            "FT.SEARCH",
            "qp",
            query,
            "NOCONTENT",
            "PARAMS",
            "2",
            "p",
            "hello",
            "DIALECT",
            "2",
        ]);
        assert_eq!(reply.id_set(), want, "{query}");
    }
}

#[test]
fn aggregate_rows_show_what_was_loaded() {
    let mut c = conn();
    catalogue(&mut c, "q7", "q7:");
    let reply = c.cmd(&["FT.AGGREGATE", "q7", "@colour:{blue}"]);
    assert_eq!(reply.arr()[0].i(), 1);
    assert!(reply.arr()[1].arr().is_empty());

    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "q7",
        "@colour:{blue}",
        "LOAD",
        "2",
        "@title",
        "@price",
    ]);
    assert_eq!(
        reply.arr()[1].pairs(),
        [
            ("title".to_string(), "Blue running shorts".to_string()),
            ("price".to_string(), "20".to_string())
        ]
    );
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "q7",
        "@colour:{blue}",
        "LOAD",
        "3",
        "@price",
        "AS",
        "cost",
        "APPLY",
        "@price * 2",
        "AS",
        "double",
    ]);
    assert_eq!(
        reply.arr()[1].pairs(),
        [
            ("cost".to_string(), "20".to_string()),
            ("double".to_string(), "40".to_string())
        ]
    );
    let reply = c.cmd(&["FT.AGGREGATE", "q7", "@colour:{blue}", "LOAD", "*"]);
    let names: Vec<String> = reply.arr()[1]
        .arr()
        .chunks(2)
        .map(|p| p[0].s().to_string())
        .collect();
    assert_eq!(names, ["body", "colour", "name", "price", "sku", "title"]);

    // After GROUPBY a row is the group.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "q7",
        "-@colour:{blue}",
        "GROUPBY",
        "1",
        "@colour",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "n",
        "SORTBY",
        "2",
        "@n",
        "DESC",
    ]);
    // Grouped by the field's value as stored: four different ones.
    assert_eq!(reply.arr()[0].i(), 4);
    for row in &reply.arr()[1..] {
        let names: Vec<String> = row.pairs().into_iter().map(|(k, _)| k).collect();
        assert_eq!(names, ["colour", "n"]);
    }

    // A query that cannot be parsed is an error here too.
    assert!(
        c.cmd(&["FT.AGGREGATE", "q7", "(@colour:{blue}"])
            .err()
            .starts_with("Syntax error")
    );
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "q7",
        "@colour:{$c}",
        "LOAD",
        "1",
        "@title",
        "PARAMS",
        "2",
        "c",
        "blue",
        "DIALECT",
        "2",
    ]);
    assert_eq!(reply.arr()[0].i(), 1);
}

/// KNN: the default name of the distance, and options.
#[test]
fn knn_options() {
    let mut c = conn();
    tenant_index(&mut c, "q8", "q8:");
    let q = [0.1f32, 0.1];
    let reply = search_with_vector(&mut c, "q8", "*=>[KNN 2 @v $q]", &q, &[]);
    assert_eq!(reply.ids(), ["q8:a", "q8:b"]);
    let fields = reply.arr()[2].pairs();
    assert_eq!(fields[0].0, "__v_score");
    assert!((fields[0].1.parse::<f64>().unwrap() - 0.02).abs() < 1e-6);

    let reply = search_with_vector(
        &mut c,
        "q8",
        "*=>[KNN 2 @v $q AS dist EF_RUNTIME 20]",
        &q,
        &["SORTBY", "dist", "DESC", "RETURN", "1", "dist"],
    );
    assert_eq!(reply.ids(), ["q8:b", "q8:a"]);

    // K as a parameter.
    let blob = vector(&q);
    let reply = c.raw(&[
        b"FT.SEARCH",
        b"q8",
        b"*=>[KNN $k @v $q AS d]",
        b"NOCONTENT",
        b"PARAMS",
        b"4",
        b"k",
        b"1",
        b"q",
        &blob,
        b"DIALECT",
        b"2",
    ]);
    assert_eq!(reply.ids(), ["q8:a"]);
}

// ══ Indexes on JSON documents ═════════════════════════════════════════════════

fn json_catalogue(c: &mut Conn, index: &str, prefix: &str) {
    let reply = c.cmd(&[
        "FT.CREATE",
        index,
        "ON",
        "JSON",
        "PREFIX",
        "1",
        prefix,
        "SCHEMA",
        "$.title",
        "AS",
        "title",
        "TEXT",
        "$.colours[*]",
        "AS",
        "colour",
        "TAG",
        "$.price",
        "AS",
        "price",
        "NUMERIC",
        "SORTABLE",
        "$.stock.available",
        "AS",
        "available",
        "TAG",
        "$.embedding",
        "AS",
        "embedding",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "3",
        "DISTANCE_METRIC",
        "L2",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for (id, doc) in [
        (
            "1",
            r#"{"title":"Red running shoes","colours":["red","white"],"price":80,"stock":{"available":true},"embedding":[1.0,0.0,0.0]}"#,
        ),
        (
            "2",
            r#"{"title":"Blue running shorts","colours":["blue"],"price":20,"stock":{"available":true},"embedding":[0.0,1.0,0.0]}"#,
        ),
        (
            "3",
            r#"{"title":"Green garden hose","colours":["green"],"price":35.5,"stock":{"available":false},"embedding":[0.0,0.0,1.0]}"#,
        ),
    ] {
        let reply = c.cmd(&["JSON.SET", &format!("{prefix}{id}"), "$", doc]);
        assert!(reply.ok(), "{reply:?}");
    }
}

/// `FT.CREATE … ON JSON` used to make an index that indexed nothing: every
/// query of it came back empty.
#[test]
fn a_json_index_finds_documents_by_their_paths() {
    let mut c = conn();
    json_catalogue(&mut c, "j1", "j1:");

    // Words of a TEXT path.
    let reply = c.cmd(&["FT.SEARCH", "j1", "@title:running", "NOCONTENT"]);
    assert_eq!(reply.id_set(), ["j1:1", "j1:2"]);
    assert_eq!(
        c.cmd(&["FT.SEARCH", "j1", "garden", "NOCONTENT"]).ids(),
        ["j1:3"]
    );
    // An array of strings under a TAG path: each is a tag.
    assert_eq!(
        c.cmd(&["FT.SEARCH", "j1", "@colour:{white}", "NOCONTENT"])
            .ids(),
        ["j1:1"]
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "j1", "@colour:{red | blue}", "NOCONTENT"])
            .id_set(),
        ["j1:1", "j1:2"]
    );
    // A boolean under a TAG path.
    assert_eq!(
        c.cmd(&["FT.SEARCH", "j1", "@available:{false}", "NOCONTENT"])
            .ids(),
        ["j1:3"]
    );
    // Numbers, and the two together.
    assert_eq!(
        c.cmd(&["FT.SEARCH", "j1", "@price:[30 100]", "NOCONTENT"])
            .id_set(),
        ["j1:1", "j1:3"]
    );
    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "j1",
            "@title:running @price:[-inf 50]",
            "NOCONTENT"
        ])
        .ids(),
        ["j1:2"]
    );
    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "j1",
            "*",
            "SORTBY",
            "price",
            "DESC",
            "NOCONTENT"
        ])
        .ids(),
        ["j1:1", "j1:3", "j1:2"]
    );

    // A hash under the same prefix is not a document of this index.
    assert!(matches!(
        c.cmd(&["HSET", "j1:hash", "title", "running hash"]),
        V::Int(1)
    ));
    assert_eq!(
        c.cmd(&["FT.SEARCH", "j1", "@title:running", "NOCONTENT"])
            .id_set(),
        ["j1:1", "j1:2"]
    );
    let info = c.cmd(&["FT.INFO", "j1"]);
    assert_eq!(info.get("num_docs").i(), 3);
    assert_eq!(info.get("index_definition").get("key_type").s(), "JSON");
}

/// `SCORE_FIELD` reads a JSON path that the schema need not name.
#[test]
fn a_json_score_field_need_not_be_in_the_schema() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "jsc",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "jsc:",
            "SCORE_FIELD",
            "$.rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "$.title",
            "AS",
            "title",
            "TEXT",
        ])
        .ok()
    );
    for (id, doc) in [
        ("4", r#"{"title":"hello","rank":4}"#),
        ("2", r#"{"title":"hello","rank":2}"#),
        ("text", r#"{"title":"hello","rank":"2"}"#),
        ("missing", r#"{"title":"hello"}"#),
        ("null", r#"{"title":"hello","rank":null}"#),
        ("array", r#"{"title":"hello","rank":[3,7]}"#),
        ("object", r#"{"title":"hello","rank":{"n":3}}"#),
        (
            "precision",
            r#"{"title":"hello","rank":1.0000001788139343261718749}"#,
        ),
    ] {
        let reply = c.cmd(&["JSON.SET", &format!("jsc:{id}"), "$", doc]);
        assert!(reply.ok(), "{reply:?}");
    }
    let reply = c.cmd(&[
        "FT.SEARCH",
        "jsc",
        "hello",
        "SCORER",
        "DOCSCORE",
        "WITHSCORES",
        "NOCONTENT",
    ]);
    let mut got: Vec<(String, f64)> = reply.arr()[1..]
        .chunks(2)
        .map(|pair| (pair[0].s().to_string(), pair[1].s().parse().unwrap()))
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got,
        [
            ("jsc:2".to_string(), 2.0),
            ("jsc:4".to_string(), 4.0),
            ("jsc:array".to_string(), 0.25),
            ("jsc:missing".to_string(), 0.25),
            ("jsc:null".to_string(), 0.25),
            ("jsc:object".to_string(), 0.25),
            ("jsc:precision".to_string(), 1.000000238418579),
            ("jsc:text".to_string(), 0.25),
        ]
    );

    let reply = c.cmd(&["FT.AGGREGATE", "jsc", "hello", "LOAD", "*"]);
    for row in &reply.arr()[1..] {
        assert_eq!(
            row.pairs()
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            // The document, whole, as in Redis.
            ["$"],
            "{row:?}"
        );
    }
    c.cmd(&["FT.DROPINDEX", "jsc", "DD"]);
}

/// A JSON `SCORE_FIELD` reads the number in the document, not what the
/// schema projects that path into.
#[test]
fn a_json_score_field_ignores_the_schema_projection() {
    let mut c = conn();
    for (index, field_type, raw) in [
        ("jn", "NUMERIC", "[3,7]"),
        ("jx", "TEXT", "\"2\""),
        ("jg", "TAG", "\"2\""),
    ] {
        let prefix = format!("{index}:");
        let reply = c.cmd(&[
            "FT.CREATE",
            index,
            "ON",
            "JSON",
            "PREFIX",
            "1",
            &prefix,
            "SCORE_FIELD",
            "$.rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "$.rank",
            "AS",
            "rank",
            field_type,
        ]);
        assert!(reply.ok(), "{index}: {reply:?}");
        let key = format!("{index}:1");
        let doc = format!(r#"{{"rank":{raw}}}"#);
        assert!(c.cmd(&["JSON.SET", &key, "$", &doc]).ok());
        assert_eq!(
            c.cmd(&[
                "FT.SEARCH",
                index,
                "*",
                "SCORER",
                "DOCSCORE",
                "WITHSCORES",
                "NOCONTENT",
            ])
            .scores(),
            [(key, 0.25)],
            "{index}"
        );
        let reply = c.cmd(&[
            "FT.AGGREGATE",
            index,
            "*",
            "SCORER",
            "DOCSCORE",
            "ADDSCORES",
        ]);
        assert_eq!(
            reply.arr()[1]
                .pairs()
                .iter()
                .find(|(name, _)| name == "__score")
                .map(|(_, score)| score.as_str()),
            Some("0.25"),
            "{index}"
        );
        c.cmd(&["FT.DROPINDEX", index, "DD"]);
    }
}

/// `SCORE_FIELD` reads the path it names, not the field the schema aliases
/// it to.
#[test]
fn a_json_score_field_is_not_resolved_through_a_schema_alias() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "jsa",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "jsa:",
            "SCORE_FIELD",
            "salias",
            "SCORE",
            "0.25",
            "SCHEMA",
            "$.rank",
            "AS",
            "salias",
            "NUMERIC",
        ])
        .ok()
    );
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "jsp",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "jsp:",
            "SCORE_FIELD",
            "$.rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "$.rank",
            "AS",
            "salias",
            "NUMERIC",
        ])
        .ok()
    );
    assert!(c.cmd(&["JSON.SET", "jsa:1", "$", r#"{"rank":2}"#]).ok());
    assert!(c.cmd(&["JSON.SET", "jsp:1", "$", r#"{"rank":2}"#]).ok());

    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "jsa",
            "*",
            "SCORER",
            "DOCSCORE",
            "WITHSCORES",
            "NOCONTENT",
        ])
        .scores(),
        [("jsa:1".to_string(), 0.25)]
    );
    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "jsp",
            "*",
            "SCORER",
            "DOCSCORE",
            "WITHSCORES",
            "NOCONTENT",
        ])
        .scores(),
        [("jsp:1".to_string(), 2.0)]
    );
    c.cmd(&["FT.DROPINDEX", "jsa", "DD"]);
    c.cmd(&["FT.DROPINDEX", "jsp", "DD"]);
}

/// A negative zero document score is a negative zero in both protocols.
#[test]
fn a_negative_zero_score_is_written_as_negative_zero() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "nz",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "nz:",
            "SCORE_FIELD",
            "rank",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    assert!(matches!(
        c.cmd(&["HSET", "nz:1", "title", "hello", "rank", "-0"]),
        V::Int(2)
    ));
    let reply = c.cmd(&[
        "FT.SEARCH",
        "nz",
        "hello",
        "SCORER",
        "DOCSCORE",
        "WITHSCORES",
        "NOCONTENT",
    ]);
    let score = reply.scores()[0].1;
    assert!(score == 0.0 && score.is_sign_negative());

    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));
    let reply = c3.cmd(&[
        "FT.SEARCH",
        "nz",
        "hello",
        "SCORER",
        "DOCSCORE",
        "WITHSCORES",
        "NOCONTENT",
    ]);
    let result = &reply.get("results").arr()[0];
    assert!(
        matches!(result.get("score"), V::Double(score) if *score == 0.0 && score.is_sign_negative())
    );
    c3.cmd(&["FT.DROPINDEX", "nz", "DD"]);
}

/// A JSON document is returned whole under `$`; `RETURN` picks paths out of
/// it, by the names the schema gives them or by path.
#[test]
fn what_a_json_index_returns() {
    let mut c = conn();
    json_catalogue(&mut c, "j2", "j2:");

    let reply = c.cmd(&["FT.SEARCH", "j2", "@colour:{blue}"]);
    assert_eq!(reply.arr()[0].i(), 1);
    assert_eq!(reply.arr()[1].s(), "j2:2");
    let fields = reply.arr()[2].pairs();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].0, "$");
    let doc: serde_json::Value = serde_json::from_str(&fields[0].1).unwrap();
    assert_eq!(doc["title"], "Blue running shorts");
    assert_eq!(doc["embedding"], serde_json::json!([0.0, 1.0, 0.0]));

    let reply = c.cmd(&[
        "FT.SEARCH",
        "j2",
        "@colour:{blue}",
        "RETURN",
        "7",
        "title",
        "price",
        "$.stock",
        "AS",
        "stock",
        "$.colours",
        "$.nothing",
    ]);
    assert_eq!(
        reply.arr()[2].pairs(),
        [
            ("title".to_string(), "Blue running shorts".to_string()),
            ("price".to_string(), "20".to_string()),
            ("stock".to_string(), r#"{"available":true}"#.to_string()),
            ("$.colours".to_string(), r#"["blue"]"#.to_string()),
        ]
    );

    // Rows of an aggregation go by the schema's names too.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "j2",
        "@title:running",
        "LOAD",
        "2",
        "@title",
        "@price",
        "SORTBY",
        "2",
        "@price",
        "ASC",
    ]);
    assert_eq!(reply.arr()[0].i(), 2);
    assert_eq!(
        reply.arr()[1].pairs(),
        [
            ("title".to_string(), "Blue running shorts".to_string()),
            ("price".to_string(), "20".to_string())
        ]
    );
    assert_eq!(
        c.cmd(&["FT.TAGVALS", "j2", "colour"])
            .arr()
            .iter()
            .map(|v| v.s().to_string())
            .collect::<Vec<_>>(),
        ["blue", "green", "red", "white"]
    );
}

/// Vectors in a JSON document are arrays of numbers; a KNN query finds them,
/// with a filter or without.
#[test]
fn a_json_index_answers_vector_queries() {
    let mut c = conn();
    json_catalogue(&mut c, "j3", "j3:");

    let reply = search_with_vector(
        &mut c,
        "j3",
        "*=>[KNN 2 @embedding $q AS distance]",
        &[0.9, 0.1, 0.0],
        &["RETURN", "2", "distance", "title"],
    );
    assert_eq!(reply.arr()[0].i(), 2);
    assert_eq!(reply.ids(), ["j3:1", "j3:2"]);
    let nearest = reply.arr()[2].pairs();
    assert_eq!(
        nearest[1],
        ("title".to_string(), "Red running shoes".to_string())
    );
    assert!(nearest[0].1.parse::<f32>().unwrap() < 0.1, "{nearest:?}");

    let reply = search_with_vector(
        &mut c,
        "j3",
        "(@price:[0 50])=>[KNN 2 @embedding $q AS distance]",
        &[0.9, 0.1, 0.0],
        &["NOCONTENT"],
    );
    assert_eq!(reply.ids(), ["j3:2", "j3:3"]);

    let reply = search_with_vector(
        &mut c,
        "j3",
        "@embedding:[VECTOR_RANGE 0.5 $q]",
        &[0.0, 0.0, 1.0],
        &["NOCONTENT"],
    );
    assert_eq!(reply.ids(), ["j3:3"]);
}

/// The index follows the documents: one changed by any JSON command, one
/// deleted, and the ones that were there before the index was.
#[test]
fn a_json_index_follows_its_documents() {
    let mut c = conn();
    // Documents first, the index after.
    for (id, doc) in [
        ("1", r#"{"title":"first draft","price":1,"tags":["a"]}"#),
        ("2", r#"{"title":"second draft","price":2,"tags":["b"]}"#),
    ] {
        assert!(c.cmd(&["JSON.SET", &format!("j4:{id}"), "$", doc]).ok());
    }
    let reply = c.cmd(&[
        "FT.CREATE",
        "j4",
        "ON",
        "JSON",
        "PREFIX",
        "1",
        "j4:",
        "SCHEMA",
        "$.title",
        "AS",
        "title",
        "TEXT",
        "$.price",
        "AS",
        "price",
        "NUMERIC",
        "$.tags[*]",
        "AS",
        "tag",
        "TAG",
    ]);
    assert!(reply.ok(), "{reply:?}");
    let ids = |c: &mut Conn, query: &str| c.cmd(&["FT.SEARCH", "j4", query, "NOCONTENT"]).id_set();
    assert_eq!(ids(&mut c, "@title:draft"), ["j4:1", "j4:2"]);

    // One path of a document is set.
    assert!(
        c.cmd(&["JSON.SET", "j4:1", "$.title", r#""final copy""#])
            .ok()
    );
    assert_eq!(ids(&mut c, "@title:draft"), ["j4:2"]);
    assert_eq!(ids(&mut c, "@title:final"), ["j4:1"]);

    // Changed in place by the commands that do that.
    assert_eq!(
        c.cmd(&["JSON.NUMINCRBY", "j4:2", "$.price", "40"]).s(),
        "[42]"
    );
    assert_eq!(ids(&mut c, "@price:[40 50]"), ["j4:2"]);
    c.cmd(&["JSON.ARRAPPEND", "j4:2", "$.tags", r#""urgent""#]);
    assert_eq!(ids(&mut c, "@tag:{urgent}"), ["j4:2"]);
    assert!(
        c.cmd(&["JSON.MERGE", "j4:1", "$", r#"{"tags":["urgent","c"]}"#])
            .ok()
    );
    assert_eq!(ids(&mut c, "@tag:{urgent}"), ["j4:1", "j4:2"]);

    // A path deleted, and a document deleted.
    assert_eq!(c.cmd(&["JSON.DEL", "j4:1", "$.tags"]).i(), 1);
    assert_eq!(ids(&mut c, "@tag:{urgent}"), ["j4:2"]);
    assert_eq!(c.cmd(&["DEL", "j4:2"]).i(), 1);
    assert_eq!(ids(&mut c, "*"), ["j4:1"]);
    assert!(ids(&mut c, "@tag:{urgent}").is_empty());

    // A new one.
    assert!(
        c.cmd(&[
            "JSON.MSET",
            "j4:3",
            "$",
            r#"{"title":"third draft","price":3,"tags":[]}"#
        ])
        .ok()
    );
    assert_eq!(ids(&mut c, "@title:draft"), ["j4:3"]);
}

// ══ Aggregations: reducers, COLLECT, cursors ══════════════════════════════════

fn movies(c: &mut Conn, index: &str, prefix: &str) {
    let reply = c.cmd(&[
        "FT.CREATE",
        index,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        prefix,
        "SCHEMA",
        "title",
        "TEXT",
        "genre",
        "TAG",
        "rating",
        "NUMERIC",
        "SORTABLE",
        "year",
        "NUMERIC",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for (id, title, genre, rating, year) in [
        ("1", "Alien", "scifi", "8.5", "1979"),
        ("2", "Arrival", "scifi", "7.9", "2016"),
        ("3", "Solaris", "scifi", "8.0", "1972"),
        ("4", "Heat", "crime", "8.3", "1995"),
        ("5", "Fargo", "crime", "8.1", "1996"),
        ("6", "Airplane", "comedy", "7.7", "1980"),
    ] {
        c.cmd(&[
            "HSET",
            &format!("{prefix}{id}"),
            "title",
            title,
            "genre",
            genre,
            "rating",
            rating,
            "year",
            year,
        ]);
    }
}

/// The rows of an aggregation, each as `(name, value)` pairs — a value being
/// whatever the reply holds: a string or something nested.
fn rows(reply: &V) -> Vec<Vec<(String, V)>> {
    reply.arr()[1..]
        .iter()
        .map(|row| {
            row.arr()
                .chunks(2)
                .map(|pair| (pair[0].s().to_string(), pair[1].clone()))
                .collect()
        })
        .collect()
}

fn strings(words: &[&str]) -> V {
    V::Arr(words.iter().map(|w| V::Str(w.to_string())).collect())
}

/// Redis 8.8: `REDUCE COLLECT` returns the documents of each group — the
/// fields asked for, sorted and cut within the group.
#[test]
fn collect_returns_the_documents_of_each_group() {
    let mut c = conn();
    movies(&mut c, "a1", "a1:");
    // The example of the FT.AGGREGATE page, on six films.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a1",
        "*",
        "LOAD",
        "4",
        "@genre",
        "@title",
        "@rating",
        "@year",
        "GROUPBY",
        "1",
        "@genre",
        "REDUCE",
        "COLLECT",
        "12",
        "FIELDS",
        "3",
        "@title",
        "@rating",
        "@year",
        "SORTBY",
        "2",
        "@rating",
        "DESC",
        "LIMIT",
        "0",
        "2",
        "AS",
        "top",
        "SORTBY",
        "1",
        "@genre",
    ]);
    assert_eq!(reply.arr()[0].i(), 3);
    let entry = |title: &str, rating: &str, year: &str| {
        strings(&["title", title, "rating", rating, "year", year])
    };
    assert_eq!(
        rows(&reply),
        [
            vec![
                ("genre".to_string(), V::Str("comedy".into())),
                (
                    "top".to_string(),
                    V::Arr(vec![entry("Airplane", "7.7", "1980")])
                ),
            ],
            vec![
                ("genre".to_string(), V::Str("crime".into())),
                (
                    "top".to_string(),
                    V::Arr(vec![
                        entry("Heat", "8.3", "1995"),
                        entry("Fargo", "8.1", "1996")
                    ])
                ),
            ],
            vec![
                ("genre".to_string(), V::Str("scifi".into())),
                (
                    "top".to_string(),
                    V::Arr(vec![
                        entry("Alien", "8.5", "1979"),
                        entry("Solaris", "8", "1972")
                    ])
                ),
            ],
        ]
    );

    // DISTINCT: one entry for each distinct set of values.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a1",
        "*",
        "LOAD",
        "1",
        "@genre",
        "GROUPBY",
        "0",
        "REDUCE",
        "COLLECT",
        "7",
        "FIELDS",
        "1",
        "@genre",
        "SORTBY",
        "1",
        "@genre",
        "DISTINCT",
        "AS",
        "genres",
    ]);
    assert_eq!(
        rows(&reply)[0][0].1,
        V::Arr(vec![
            strings(&["genre", "comedy"]),
            strings(&["genre", "crime"]),
            strings(&["genre", "scifi"]),
        ])
    );
}

#[test]
fn the_reducers() {
    let mut c = conn();
    movies(&mut c, "a2", "a2:");
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a2",
        "*",
        "LOAD",
        "3",
        "@genre",
        "@rating",
        "@title",
        "GROUPBY",
        "1",
        "@genre",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "n",
        "REDUCE",
        "AVG",
        "1",
        "@rating",
        "AS",
        "avg",
        "REDUCE",
        "MAX",
        "1",
        "@rating",
        "AS",
        "max",
        "REDUCE",
        "STDDEV",
        "1",
        "@rating",
        "AS",
        "sd",
        "REDUCE",
        "QUANTILE",
        "2",
        "@rating",
        "0.5",
        "AS",
        "median",
        "REDUCE",
        "TOLIST",
        "1",
        "@title",
        "AS",
        "titles",
        "REDUCE",
        "FIRST_VALUE",
        "4",
        "@title",
        "BY",
        "@rating",
        "DESC",
        "AS",
        "best",
        "REDUCE",
        "COUNT_DISTINCT",
        "1",
        "@title",
        "AS",
        "distinct",
        "FILTER",
        "@genre == 'scifi'",
    ]);
    let all = rows(&reply);
    assert_eq!(all.len(), 1, "{reply:?}");
    let get = |name: &str| -> V {
        all[0]
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no {name} in {:?}", all[0]))
            .1
            .clone()
    };
    assert_eq!(get("n").s(), "3");
    assert!((get("avg").s().parse::<f64>().unwrap() - 8.133333).abs() < 1e-5);
    assert_eq!(get("max").s(), "8.5");
    assert!((get("sd").s().parse::<f64>().unwrap() - 0.321455).abs() < 1e-5);
    assert_eq!(get("median").s(), "8");
    assert_eq!(get("best").s(), "Alien");
    assert_eq!(get("distinct").s(), "3");
    let mut titles: Vec<String> = get("titles")
        .arr()
        .iter()
        .map(|t| t.s().to_string())
        .collect();
    titles.sort();
    assert_eq!(titles, ["Alien", "Arrival", "Solaris"]);

    // SORTBY … MAX keeps the first n; the score of each document on request.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a2",
        "*",
        "SORTBY",
        "2",
        "@rating",
        "DESC",
        "MAX",
        "2",
    ]);
    assert_eq!(
        rows(&reply),
        [
            vec![("rating".to_string(), V::Str("8.5".into()))],
            vec![("rating".to_string(), V::Str("8.3".into()))]
        ]
    );
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a2",
        "alien | heat",
        "ADDSCORES",
        "SORTBY",
        "2",
        "@__score",
        "DESC",
    ]);
    let scored = rows(&reply);
    assert_eq!(scored.len(), 2);
    assert!(
        scored
            .iter()
            .all(|row| { row[0].0 == "__score" && row[0].1.s().parse::<f64>().unwrap() > 0.0 })
    );
}

/// `WITHCURSOR`: the rows a few at a time. `FT.CURSOR READ` used to answer
/// "cursor not found" to everything, there being no cursors.
#[test]
fn a_cursor_reads_an_aggregation_a_few_rows_at_a_time() {
    let mut c = conn();
    movies(&mut c, "a3", "a3:");
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a3",
        "*",
        "LOAD",
        "1",
        "@title",
        "SORTBY",
        "1",
        "@title",
        "WITHCURSOR",
        "COUNT",
        "4",
    ]);
    let titles = |reply: &V| -> Vec<String> {
        rows(&reply.arr()[0])
            .iter()
            .map(|row| row[0].1.s().to_string())
            .collect()
    };
    assert_eq!(titles(&reply), ["Airplane", "Alien", "Arrival", "Fargo"]);
    let cursor = reply.arr()[1].i();
    assert!(cursor > 0);

    // The rest; with nothing left, the cursor is 0 and is no more.
    let reply = c.cmd(&["FT.CURSOR", "READ", "a3", &cursor.to_string()]);
    assert_eq!(titles(&reply), ["Heat", "Solaris"]);
    assert_eq!(reply.arr()[1].i(), 0);
    assert_eq!(
        c.cmd(&["FT.CURSOR", "READ", "a3", &cursor.to_string()])
            .err(),
        "Cursor not found"
    );

    // COUNT on a read overrides the cursor's own; DEL closes one early.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "a3",
        "*",
        "LOAD",
        "1",
        "@title",
        "SORTBY",
        "1",
        "@title",
        "WITHCURSOR",
        "COUNT",
        "1",
        "MAXIDLE",
        "10000",
    ]);
    assert_eq!(titles(&reply), ["Airplane"]);
    let cursor = reply.arr()[1].i().to_string();
    let reply = c.cmd(&["FT.CURSOR", "READ", "a3", &cursor, "COUNT", "3"]);
    assert_eq!(titles(&reply), ["Alien", "Arrival", "Fargo"]);
    assert_eq!(reply.arr()[1].i().to_string(), cursor);
    // Another index's name does not open it.
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "a3other",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "a3other:",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.CURSOR", "READ", "a3other", &cursor]).err(),
        "Cursor not found"
    );
    assert!(c.cmd(&["FT.CURSOR", "DEL", "a3", &cursor]).ok());
    assert_eq!(
        c.cmd(&["FT.CURSOR", "DEL", "a3", &cursor]).err(),
        "Cursor does not exist"
    );

    // Everything fits in the first read: there is no cursor to come back to.
    let reply = c.cmd(&["FT.AGGREGATE", "a3", "*", "WITHCURSOR"]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 6);
    assert_eq!(reply.arr()[1].i(), 0);

    // A cursor does not outlive its index.
    let reply = c.cmd(&["FT.AGGREGATE", "a3", "*", "WITHCURSOR", "COUNT", "1"]);
    let cursor = reply.arr()[1].i().to_string();
    assert!(c.cmd(&["FT.DROPINDEX", "a3"]).ok());
    assert_eq!(
        c.cmd(&["FT.CURSOR", "READ", "a3", &cursor]).err(),
        "SEARCH_INDEX_NOT_FOUND Index not found: a3"
    );
    // Asked of an index that is not there, as Redis answers: first.
    for sub in ["READ", "DEL", "GC"] {
        assert_eq!(
            c.cmd(&["FT.CURSOR", sub, "nosuch", "not-a-number"]).err(),
            "SEARCH_INDEX_NOT_FOUND Index not found: nosuch"
        );
    }
}

/// A cursor is found by the index's name and by an alias of it, whichever
/// the aggregation was run by. It was found only by the name the cursor was
/// opened with (#567).
#[test]
fn a_cursor_is_found_through_an_alias() {
    let mut c = conn();
    movies(&mut c, "a5", "a5:");
    assert!(c.cmd(&["FT.ALIASADD", "a5al", "a5"]).ok());
    let open = |c: &mut Conn, index: &str| -> String {
        let reply = c.cmd(&[
            "FT.AGGREGATE",
            index,
            "*",
            "LOAD",
            "1",
            "@title",
            "WITHCURSOR",
            "COUNT",
            "1",
        ]);
        let cursor = reply.arr()[1].i();
        assert!(cursor > 0, "{reply:?}");
        cursor.to_string()
    };
    for (opened_by, read_by) in [("a5al", "a5"), ("a5", "a5al"), ("a5al", "a5al")] {
        let cursor = open(&mut c, opened_by);
        let reply = c.cmd(&["FT.CURSOR", "READ", read_by, &cursor, "COUNT", "1"]);
        assert!(!reply.is_err_reply(), "{opened_by} {read_by}: {reply:?}");
        assert_eq!(reply.arr()[1].i().to_string(), cursor);
        assert!(
            c.cmd(&["FT.CURSOR", "DEL", read_by, &cursor]).ok(),
            "{opened_by} {read_by}"
        );
    }
}

/// `FT.CONFIG HELP` describes every setting, in RediSearch's words. The
/// descriptions were all empty (#567).
#[test]
fn the_query_engine_settings_are_described() {
    let mut c = conn();
    let reply = c.cmd(&["FT.CONFIG", "HELP", "TIMEOUT"]);
    let entry = reply.arr()[0].arr();
    assert_eq!(entry[0].s(), "TIMEOUT");
    assert_eq!(entry[1].s(), "Description");
    assert_eq!(entry[2].s(), "Query (search) timeout");
    assert_eq!(entry[3].s(), "Value");
    let all = c.cmd(&["FT.CONFIG", "HELP", "*"]);
    assert!(all.arr().len() > 10);
    for entry in all.arr() {
        let entry = entry.arr();
        assert!(
            !entry[2].s().is_empty(),
            "{} has no description",
            entry[0].s()
        );
    }
    // Byte for byte, the words RediSearch's C source runs together too
    // (#583).
    for (name, run_together) in [
        ("UNION_ITERATOR_HEAP", "the iterator willswitch to heap"),
        ("MULTI_TEXT_SLOP", "multi text values.Can control"),
        (
            "BM25STD_TANH_FACTOR",
            "BM25STD scorer.The default value is 4.",
        ),
    ] {
        let reply = c.cmd(&["FT.CONFIG", "HELP", name]);
        let text = reply.arr()[0].arr()[2].s().to_string();
        assert!(text.contains(run_together), "{name}: {text}");
    }
}

/// `FT.SPELLCHECK` writes a small score as RediSearch does, in scientific
/// notation (1 document of 1024 is `9.765625e-4`), divides by every
/// document of the index, including those with no word near the query,
/// and answers RESP3 with RediSearch's maps and doubles (#583).
#[test]
fn spellcheck_scores_as_redisearch_writes_them() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sp7",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sp7:",
            "SCHEMA",
            "body",
            "TEXT",
        ])
        .ok()
    );
    c.cmd(&["HSET", "sp7:0", "body", "zebra"]);
    for i in 1..1024 {
        c.cmd(&["HSET", &format!("sp7:{i}"), "body", "plain"]);
    }
    // A document with no TEXT value counts too.
    c.cmd(&["HSET", "sp7:none", "other", "x"]);
    thread::sleep(Duration::from_millis(50));

    let reply = c.cmd(&["FT.SPELLCHECK", "sp7", "zebrb"]);
    let term = reply.arr()[0].arr();
    assert_eq!(term[0].s(), "TERM");
    assert_eq!(term[1].s(), "zebrb");
    let suggestion = term[2].arr()[0].arr();
    assert_eq!(suggestion[0].s(), "9.75609756097561e-4", "{reply:?}");
    assert_eq!(suggestion[1].s(), "zebra");

    c.cmd(&["DEL", "sp7:none"]);
    let reply = c.cmd(&["FT.SPELLCHECK", "sp7", "zebrb"]);
    let suggestion = reply.arr()[0].arr()[2].arr()[0].arr().to_vec();
    assert_eq!(suggestion[0].s(), "9.765625e-4", "{reply:?}");

    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));
    let reply = c3.cmd(&["FT.SPELLCHECK", "sp7", "zebrb plain"]);
    let V::Map(results) = reply.get("results") else {
        panic!("{reply:?}");
    };
    assert_eq!(results.len(), 1, "{reply:?}");
    assert_eq!(results[0].0.s(), "zebrb");
    let V::Map(entry) = &results[0].1.arr()[0] else {
        panic!("{reply:?}");
    };
    assert_eq!(entry[0].0.s(), "zebra");
    assert_eq!(entry[0].1, V::Double(1.0 / 1024.0));
}

/// `FT.EXPLAIN` echoed the query back; `FT.PROFILE` returned an empty array.
#[test]
fn explain_and_profile_describe_the_query() {
    let mut c = conn();
    movies(&mut c, "a4", "a4:");
    assert_eq!(
        c.cmd(&[
            "FT.EXPLAIN",
            "a4",
            "(alien | heat) @genre:{scifi} @rating:[8 +inf]"
        ])
        .s(),
        // As Redis 8.10 has it: each word with its stem.
        "INTERSECT {\n  UNION {\n    UNION {\n      alien\n      +alien(expanded)\n    }\n    \
         UNION {\n      heat\n      +heat(expanded)\n    }\n  }\n  TAG:@genre {\n    scifi\n  }\n  \
         NUMERIC {8.000000 <= @rating <= inf}\n}\n"
    );
    assert_eq!(
        c.cmd(&["FT.EXPLAINCLI", "a4", "-@genre:{crime}"]),
        // As Redis 8.10 has it: `NOT{`, and an empty last line.
        strings(&["NOT{", "  TAG:@genre {", "    crime", "  }", "}", ""])
    );
    assert_eq!(c.cmd(&["FT.EXPLAIN", "a4", "*"]).s(), "<WILDCARD>\n");
    assert!(c.cmd(&["FT.EXPLAIN", "a4", "@nothere:x"]).is_err_reply());
    assert!(c.cmd(&["FT.EXPLAIN", "nothere", "*"]).is_err_reply());

    // The reply of the query itself, then how it went.
    let reply = c.cmd(&[
        "FT.PROFILE",
        "a4",
        "SEARCH",
        "QUERY",
        "@genre:{scifi}",
        "NOCONTENT",
    ]);
    let plain = c.cmd(&["FT.SEARCH", "a4", "@genre:{scifi}", "NOCONTENT"]);
    assert_eq!(reply.arr().len(), 2);
    assert_eq!(reply.arr()[0], plain);
    let shard = &reply.arr()[1].get("Shards").arr()[0];
    assert!(shard.get("Total profile time").s().parse::<f64>().is_ok());
    assert_eq!(shard.get("Warning").s(), "None");
    let iterators = shard.get("Iterators profile");
    assert_eq!(iterators.get("Type").s(), "TAG");
    assert_eq!(iterators.get("Term").s(), "scifi");
    assert_eq!(iterators.get("Number of reading operations").i(), 3);
    assert_eq!(
        shard.get("Result processors profile").arr()[0]
            .get("Type")
            .s(),
        "Index"
    );

    let reply = c.cmd(&[
        "FT.PROFILE",
        "a4",
        "AGGREGATE",
        "LIMITED",
        "QUERY",
        "*",
        "GROUPBY",
        "1",
        "@genre",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "n",
    ]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 3);
    assert_eq!(
        reply.arr()[1].get("Shards").arr()[0]
            .get("Iterators profile")
            .get("Type")
            .s(),
        "WILDCARD"
    );
    // The query's own error, if it has one.
    assert!(
        c.cmd(&["FT.PROFILE", "a4", "SEARCH", "QUERY", "@nothere:x"])
            .is_err_reply()
    );
    assert!(c.cmd(&["FT.PROFILE", "a4", "SEARCH", "*"]).is_err_reply());
}

/// `FT.CONFIG GET` returned nothing and `SET` accepted anything.
#[test]
fn the_query_engine_settings_can_be_read_and_set() {
    let mut c = conn();
    // No limit unless one is set: see `a_query_is_cut_short_when_it_runs_out_of_time`.
    let reply = c.cmd(&["FT.CONFIG", "GET", "TIMEOUT"]);
    assert_eq!(reply, V::Arr(vec![strings(&["TIMEOUT", "0"])]));
    assert!(c.cmd(&["FT.CONFIG", "GET", "*"]).arr().len() > 10);
    assert!(c.cmd(&["FT.CONFIG", "GET", "NOSUCH"]).arr().is_empty());

    assert!(c.cmd(&["FT.CONFIG", "SET", "MINPREFIX", "3"]).ok());
    assert_eq!(
        c.cmd(&["FT.CONFIG", "GET", "minprefix"]),
        V::Arr(vec![strings(&["MINPREFIX", "3"])])
    );
    assert!(c.cmd(&["FT.CONFIG", "SET", "MINPREFIX", "2"]).ok());
    assert_eq!(
        c.cmd(&["FT.CONFIG", "SET", "NOSUCH", "1"]).err(),
        "Invalid option"
    );
    assert!(
        c.cmd(&["FT.CONFIG", "SET", "TIMEOUT", "soon"])
            .is_err_reply()
    );
    assert!(
        c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "explode"])
            .is_err_reply()
    );
}

/// A hash is no less a document for one of its fields having a TTL. It used
/// to drop out of every query the moment a field was given one.
#[test]
fn a_hash_with_a_field_ttl_is_still_a_document() {
    let mut c = conn();
    catalogue(&mut c, "x1", "x1:");
    let hose = |c: &mut Conn| {
        c.cmd(&["FT.SEARCH", "x1", "@title:hose", "NOCONTENT"])
            .ids()
    };
    assert_eq!(hose(&mut c), ["x1:4"]);

    let reply = c.cmd(&["HEXPIRE", "x1:4", "1000", "FIELDS", "1", "body"]);
    assert_eq!(reply, V::Arr(vec![V::Int(1)]));
    assert_eq!(hose(&mut c), ["x1:4"]);
    let reply = c.cmd(&[
        "FT.SEARCH",
        "x1",
        "@colour:{dark green}",
        "SORTBY",
        "price",
        "RETURN",
        "1",
        "title",
    ]);
    assert_eq!(reply.ids(), ["x1:4", "x1:3"]);
    assert_eq!(
        reply.arr()[2].pairs(),
        [("title".to_string(), "Garden hose".to_string())]
    );
    assert_eq!(c.cmd(&["FT.INFO", "x1"]).get("num_docs").i(), 5);
    assert_eq!(c.cmd(&["FT.AGGREGATE", "x1", "*"]).arr().len(), 6);

    // And one written with a TTL from the start.
    let reply = c.cmd(&[
        "HSETEX",
        "x1:6",
        "EX",
        "1000",
        "FIELDS",
        "2",
        "title",
        "Garden hose reel",
        "price",
        "40",
    ]);
    assert_eq!(reply.i(), 1);
    assert_eq!(hose(&mut c), ["x1:4", "x1:6"]);
}

/// `TIMEOUT` was accepted as a skip-word; a value that is not a number is
/// refused now that the argument is acted on.
#[test]
fn search_timeout_must_be_a_non_negative_integer() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "tb1",
            "PREFIX",
            "1",
            "tb1:",
            "SCHEMA",
            "t",
            "TEXT",
        ])
        .ok()
    );
    assert!(
        c.cmd(&["FT.SEARCH", "tb1", "*", "TIMEOUT", "soon"])
            .err()
            .contains("TIMEOUT")
    );
    assert!(
        c.cmd(&["FT.AGGREGATE", "tb1", "*", "TIMEOUT", "soon"])
            .err()
            .contains("TIMEOUT")
    );
    assert!(c.cmd(&["FT.SEARCH", "tb1", "*", "TIMEOUT"]).is_err_reply());
}

/// Whether a RESP3 reply carries the timeout warning.
fn warned(reply: &V) -> bool {
    reply
        .get("warning")
        .arr()
        .iter()
        .any(|w| w.s().contains("Timeout limit was reached"))
}

/// The value of `name` in the first row of a RESP3 FT.AGGREGATE reply.
fn first_row(reply: &V, name: &str) -> String {
    reply.get("results").arr()[0]
        .get("extra_attributes")
        .get(name)
        .s()
        .to_string()
}

/// `TIMEOUT` / `ON_TIMEOUT` cut a query short. Documents are loaded until a
/// 1 ms RESP3 search reports the timeout warning, and then four times as
/// many again: what took longer than 1 ms then takes five times as long, so
/// that a fast host does not finish the queries below in time after all.
#[test]
fn a_query_is_cut_short_when_it_runs_out_of_time() {
    let _one = timeout_test();
    let mut c = own_conn();
    assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "to",
            "PREFIX",
            "1",
            "to:",
            "SCHEMA",
            "t",
            "TEXT",
        ])
        .ok()
    );

    let mut n = 0usize;
    let mut timed_out = false;
    while n < 200_000 {
        hset_many(&mut c, "to:", n, 8_000);
        n += 8_000;
        // Twice in a row: one search held up by the host, not by its
        // documents, is not the size to grow from.
        let mut late = || {
            let reply = c.cmd(&["FT.SEARCH", "to", "*", "NOCONTENT", "TIMEOUT", "1"]);
            warned(&reply)
        };
        if late() && late() {
            timed_out = true;
            break;
        }
    }
    assert!(timed_out, "TIMEOUT 1 still finished after {n} documents");
    hset_many(&mut c, "to:", n, 4 * n);
    n *= 5;
    let count = |c: &mut Conn, timeout: &str| -> V {
        c.cmd(&[
            "FT.AGGREGATE",
            "to",
            "*",
            "TIMEOUT",
            timeout,
            "GROUPBY",
            "0",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "c",
        ])
    };

    // `TIMEOUT 0` is no limit, for both commands.
    let all = c.cmd(&[
        "FT.SEARCH",
        "to",
        "*",
        "NOCONTENT",
        "LIMIT",
        "0",
        "0",
        "TIMEOUT",
        "0",
    ]);
    assert_eq!(all.get("total_results").i(), n as i64, "{all:?}");
    assert!(!warned(&all), "{all:?}");
    let all = count(&mut c, "0");
    assert_eq!(first_row(&all, "c"), n.to_string(), "{all:?}");
    assert!(!warned(&all), "{all:?}");

    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "fail"]).ok());
    let search = c.cmd(&["FT.SEARCH", "to", "*", "TIMEOUT", "1"]);
    let aggregate = count(&mut c, "1");
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).ok());
    for failed in [search, aggregate] {
        assert!(
            failed.err().contains("Timeout limit was reached"),
            "{failed:?}"
        );
    }

    // `return`, the default: what was found, and the warning.
    let reply = c.cmd(&[
        "FT.SEARCH",
        "to",
        "*",
        "NOCONTENT",
        "LIMIT",
        "0",
        "0",
        "TIMEOUT",
        "1",
    ]);
    assert!(warned(&reply), "{reply:?}");
    assert!(reply.get("total_results").i() < n as i64, "{reply:?}");
    let reply = count(&mut c, "1");
    assert!(warned(&reply), "{reply:?}");
    assert!(
        first_row(&reply, "c").parse::<usize>().unwrap() < n,
        "{reply:?}"
    );

    // `return-strict` (Redis spelling; `return_strict` is the same alias):
    // SEARCH and AGGREGATE reply like `return`, not like `fail`.
    assert!(
        c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return-strict"])
            .ok()
    );
    let reply = c.cmd(&[
        "FT.SEARCH",
        "to",
        "*",
        "NOCONTENT",
        "LIMIT",
        "0",
        "0",
        "TIMEOUT",
        "1",
    ]);
    assert!(warned(&reply), "{reply:?}");
    assert!(reply.get("total_results").i() < n as i64, "{reply:?}");
    let reply = count(&mut c, "1");
    assert!(warned(&reply), "{reply:?}");
    assert!(
        first_row(&reply, "c").parse::<usize>().unwrap() < n,
        "{reply:?}"
    );
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).ok());

    // A cursor over a partial result says so on every page, not only the
    // first.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "to",
        "*",
        "LOAD",
        "1",
        "@t",
        "TIMEOUT",
        "1",
        "WITHCURSOR",
        "COUNT",
        "10",
    ]);
    assert!(warned(&reply.arr()[0]), "{reply:?}");
    let cursor = reply.arr()[1].i();
    assert!(cursor > 0, "{reply:?}");
    let page = c.cmd(&["FT.CURSOR", "READ", "to", &cursor.to_string()]);
    assert!(warned(&page.arr()[0]), "{page:?}");
    assert_eq!(page.arr()[0].get("results").arr().len(), 10, "{page:?}");
    if page.arr()[1].i() != 0 {
        assert!(c.cmd(&["FT.CURSOR", "DEL", "to", &cursor.to_string()]).ok());
    }

    // Over RESP2 the same timeout is silent: a count short of the whole,
    // not an error.
    let _ = c.cmd(&["HELLO", "2"]);
    let reply = c.cmd(&[
        "FT.SEARCH",
        "to",
        "*",
        "NOCONTENT",
        "LIMIT",
        "0",
        "0",
        "TIMEOUT",
        "1",
    ]);
    assert!(matches!(reply, V::Arr(_)), "{reply:?}");
    assert!(reply.arr()[0].i() < n as i64, "{reply:?}");
}

/// A query that runs to the end is whole, however long it took: only one
/// that was cut short is reported as timed out. A few hundred large
/// documents take well over 1 ms to match and score, and are fewer than
/// the scan reads the clock for, so it does run to the end; it used to be
/// reported as timed out anyway, an error under `ON_TIMEOUT fail`.
#[test]
fn a_query_that_finishes_is_not_reported_as_timed_out() {
    let mut c = own_conn();
    assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "tf",
            "PREFIX",
            "1",
            "tf:",
            "SCHEMA",
            "t",
            "TEXT",
        ])
        .ok()
    );
    let text = "hello world ".repeat(10_000);
    for i in 0..300 {
        assert!(matches!(
            c.cmd(&["HSET", &format!("tf:{i}"), "t", &text]),
            V::Int(1)
        ));
    }

    let started = Instant::now();
    let reply = c.cmd(&["FT.SEARCH", "tf", "hello", "NOCONTENT", "TIMEOUT", "1"]);
    let took = started.elapsed();
    assert_eq!(reply.get("total_results").i(), 300, "{reply:?}");
    assert!(!warned(&reply), "after {took:?}: {reply:?}");

    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "tf",
        "hello",
        "TIMEOUT",
        "1",
        "GROUPBY",
        "0",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "c",
    ]);
    assert_eq!(first_row(&reply, "c"), "300", "{reply:?}");
    assert!(!warned(&reply), "{reply:?}");
}

/// A TAG filter has no candidates of its own: FT.SEARCH's KNN with one, and
/// FT.AGGREGATE with one, read every document, and the clock is read
/// between runs of documents rather than before each. They still stop at
/// `TIMEOUT`, and with `TIMEOUT 0` they are whole. Grown as in
/// `a_query_is_cut_short_when_it_runs_out_of_time`.
#[test]
fn a_tag_filtered_scan_is_cut_short_when_it_runs_out_of_time() {
    let _one = timeout_test();
    let mut c = own_conn();
    assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "tk",
            "PREFIX",
            "1",
            "tk:",
            "SCHEMA",
            "c",
            "TAG",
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
        .ok()
    );
    let q = [0.0f32, 1.0, 2.0, 3.0];
    let knn = |c: &mut Conn, timeout: &str| -> V {
        search_with_vector(
            c,
            "tk",
            "(@c:{red})=>[KNN 10 @v $q]",
            &q,
            &["NOCONTENT", "TIMEOUT", timeout],
        )
    };

    let mut n = 0usize;
    let mut timed_out = false;
    while n < 400_000 {
        hset_tagged_many(&mut c, "tk:", n, 8_000);
        n += 8_000;
        if warned(&knn(&mut c, "1")) && warned(&knn(&mut c, "1")) {
            timed_out = true;
            break;
        }
    }
    assert!(timed_out, "TIMEOUT 1 still finished after {n} documents");
    hset_tagged_many(&mut c, "tk:", n, 4 * n);
    n *= 5;

    // `TIMEOUT 0`: the ten nearest red documents, 0, 2, … 18, in order.
    let all = knn(&mut c, "0");
    assert!(!warned(&all), "{all:?}");
    let keys: Vec<String> = all
        .get("results")
        .arr()
        .iter()
        .map(|r| r.get("id").s().to_string())
        .collect();
    let nearest: Vec<String> = (0..10).map(|i| format!("tk:{}", 2 * i)).collect();
    assert_eq!(keys, nearest, "{all:?}");

    let cut = knn(&mut c, "1");
    assert!(warned(&cut), "{cut:?}");

    let count = |c: &mut Conn, timeout: &str| -> V {
        c.cmd(&[
            "FT.AGGREGATE",
            "tk",
            "@c:{red}",
            "TIMEOUT",
            timeout,
            "GROUPBY",
            "0",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "n",
        ])
    };
    let all = count(&mut c, "0");
    assert!(!warned(&all), "{all:?}");
    assert_eq!(first_row(&all, "n"), (n / 2).to_string(), "{all:?}");
    let cut = count(&mut c, "1");
    assert!(warned(&cut), "{cut:?}");
    assert!(
        first_row(&cut, "n").parse::<usize>().unwrap() < n / 2,
        "{cut:?}"
    );

    // Under `ON_TIMEOUT fail`, an error.
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "fail"]).ok());
    let search = knn(&mut c, "1");
    let aggregate = count(&mut c, "1");
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).ok());
    for failed in [search, aggregate] {
        assert!(
            failed.err().contains("Timeout limit was reached"),
            "{failed:?}"
        );
    }
}

/// Each way a filtered KNN query is answered keeps `TIMEOUT` and
/// `ON_TIMEOUT`, forced one by one rather than wherever a grown timeout
/// happens to land: from postings, each candidate measured (`HYBRID_POLICY
/// ADHOC_BF`); from postings, the graph searched (`BATCHES`, with a filter
/// that lets so few through that the walk covers the graph); with postings
/// off, every document tried; and FT.AGGREGATE's KNN step, with postings on
/// and off. Under `ON_TIMEOUT return`, the default, each is a partial reply,
/// with the warning in RESP3 and silent in RESP2; under `fail`, an error in
/// both. The default policy over a FLAT index (each candidate measured) is
/// `a_tag_filtered_scan_is_cut_short_when_it_runs_out_of_time`.
#[test]
fn a_filtered_knn_keeps_on_timeout_whichever_way_it_is_answered() {
    let _one = timeout_test();
    let mut c = own_conn();
    assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "tw",
            "PREFIX",
            "1",
            "tw:",
            "SCHEMA",
            "c",
            "TAG",
            "r",
            "TAG",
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
            "4",
            "EF_CONSTRUCTION",
            "16",
        ])
        .ok()
    );
    let blob = vector(&[0.0, 1.0, 2.0, 3.0]);

    struct Way {
        name: &'static str,
        filter: &'static str,
        attributes: &'static str,
        postings: bool,
        aggregate: bool,
    }
    let ways = [
        Way {
            name: "postings, each candidate measured (ADHOC_BF)",
            filter: "@c:{red}",
            attributes: " HYBRID_POLICY ADHOC_BF",
            postings: true,
            aggregate: false,
        },
        Way {
            name: "postings, the graph searched (BATCHES)",
            filter: "@r:{rare}",
            attributes: " HYBRID_POLICY BATCHES",
            postings: true,
            aggregate: false,
        },
        Way {
            name: "postings off, every document tried",
            filter: "@c:{red}",
            attributes: "",
            postings: false,
            aggregate: false,
        },
        Way {
            name: "FT.AGGREGATE from postings",
            filter: "@c:{red}",
            attributes: "",
            postings: true,
            aggregate: true,
        },
        Way {
            name: "FT.AGGREGATE, postings off",
            filter: "@c:{red}",
            attributes: "",
            postings: false,
            aggregate: true,
        },
    ];
    let ask = |c: &mut Conn, way: &Way, timeout: &str| -> V {
        if !way.postings {
            assert!(c.cmd(&["FT.DEBUG", "POSTINGS", "tw", "OFF"]).ok());
        }
        let query = format!("({})=>[KNN 10 @v $q{}]", way.filter, way.attributes);
        let mut args: Vec<&[u8]> = if way.aggregate {
            vec![b"FT.AGGREGATE", b"tw", query.as_bytes()]
        } else {
            vec![b"FT.SEARCH", b"tw", query.as_bytes(), b"NOCONTENT"]
        };
        args.extend([
            &b"TIMEOUT"[..],
            timeout.as_bytes(),
            b"PARAMS",
            b"2",
            b"q",
            &blob,
            b"DIALECT",
            b"2",
        ]);
        let reply = c.raw(&args);
        if !way.postings {
            assert!(c.cmd(&["FT.DEBUG", "POSTINGS", "tw", "ON"]).ok());
        }
        reply
    };

    // Grown until every way reports the timeout twice in a row, then five
    // times as large, as in `a_query_is_cut_short_when_it_runs_out_of_time`.
    let mut n = 0usize;
    let mut late = [false; 5];
    while n < 400_000 && !late.iter().all(|&l| l) {
        hset_tagged_many(&mut c, "tw:", n, 8_000);
        n += 8_000;
        for (way, late) in ways.iter().zip(&mut late) {
            if !*late {
                *late = warned(&ask(&mut c, way, "1")) && warned(&ask(&mut c, way, "1"));
            }
        }
    }
    for (way, late) in ways.iter().zip(late) {
        assert!(
            late,
            "{}: TIMEOUT 1 still finished after {n} documents",
            way.name
        );
    }
    hset_tagged_many(&mut c, "tw:", n, 4 * n);

    let ids = |reply: &V| -> Vec<String> {
        reply
            .get("results")
            .arr()
            .iter()
            .map(|r| r.get("id").s().to_string())
            .collect()
    };
    let red: Vec<String> = (0..10).map(|i| format!("tw:{}", 2 * i)).collect();
    for way in &ways {
        // `TIMEOUT 0`: whole. Measured and tried, the ten nearest red
        // documents exactly; the graph search is approximate.
        let all = ask(&mut c, way, "0");
        assert!(!warned(&all), "{}: {all:?}", way.name);
        let results = all.get("results").arr().len();
        if way.aggregate {
            assert_eq!(results, 10, "{}: {all:?}", way.name);
        } else if way.filter == "@c:{red}" {
            assert_eq!(ids(&all), red, "{}: {all:?}", way.name);
        } else {
            assert!(results > 0 && results <= 10, "{}: {all:?}", way.name);
            for id in ids(&all) {
                let j: usize = id["tw:".len()..].parse().unwrap();
                assert_eq!(j % 8192, 1, "{}: {id} is not rare: {all:?}", way.name);
            }
        }

        // `TIMEOUT 1`, `return`: what was found, and the warning.
        let cut = ask(&mut c, way, "1");
        assert!(warned(&cut), "{}: {cut:?}", way.name);
        assert!(
            cut.get("results").arr().len() <= 10,
            "{}: {cut:?}",
            way.name
        );
    }
    // RESP2: the same partial reply, without a warning to put it in.
    assert!(matches!(c.cmd(&["HELLO", "2"]), V::Arr(_)));
    for way in &ways {
        let cut = ask(&mut c, way, "1");
        assert!(matches!(cut, V::Arr(_)), "{} (RESP2): {cut:?}", way.name);
    }

    // `fail`: an error, in both protocols.
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "fail"]).ok());
    let mut failed = Vec::new();
    for resp in ["2", "3"] {
        let _ = c.cmd(&["HELLO", resp]);
        for way in &ways {
            failed.push((way.name, resp, ask(&mut c, way, "1")));
        }
    }
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).ok());
    for (name, resp, reply) in failed {
        assert!(
            matches!(&reply, V::Err(e) if e.contains("Timeout limit was reached")),
            "{name} (RESP{resp}): {reply:?}"
        );
    }
}

/// FT.HYBRID's `TIMEOUT` under each `ON_TIMEOUT`, as Redis 8.10.2 answers:
/// `return` and `return_strict` reply with what was found and a warning
/// naming the part cut short, and `fail` with an error. Documents are loaded
/// until a 1 ms query is cut short, then four times as many again.
#[test]
fn hybrid_search_keeps_on_timeout() {
    let _one = timeout_test();
    let mut c = own_conn();
    assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "hyt",
            "PREFIX",
            "1",
            "hyt:",
            "SCHEMA",
            "t",
            "TEXT",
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
        ])
        .ok()
    );
    // `AAAAAAAA` is eight bytes: two FLOAT32s.
    let hybrid = |c: &mut Conn, timeout: &str| -> V {
        c.cmd(&[
            "FT.HYBRID",
            "hyt",
            "SEARCH",
            "hello",
            "VSIM",
            "@v",
            "$b",
            "PARAMS",
            "2",
            "b",
            "AAAAAAAA",
            "TIMEOUT",
            timeout,
        ])
    };
    let cut_short = |reply: &V| -> bool {
        reply
            .get("warnings")
            .arr()
            .iter()
            .any(|w| w.s() == "Timeout limit was reached (SEARCH)")
    };

    let mut n = 0usize;
    let mut timed_out = false;
    while n < 200_000 {
        hset_many(&mut c, "hyt:", n, 8_000);
        n += 8_000;
        let mut late = || cut_short(&hybrid(&mut c, "1"));
        if late() && late() {
            timed_out = true;
            break;
        }
    }
    assert!(timed_out, "TIMEOUT 1 still finished after {n} documents");
    hset_many(&mut c, "hyt:", n, 4 * n);

    // No limit: no warning, a full page.
    let all = hybrid(&mut c, "0");
    assert!(all.get("warnings").arr().is_empty(), "{all:?}");
    assert_eq!(all.get("results").arr().len(), 10, "{all:?}");

    let mut replies = Vec::new();
    for mode in ["return", "return_strict", "fail"] {
        assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", mode]).ok());
        replies.push((mode, hybrid(&mut c, "1")));
    }
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).ok());
    for (mode, reply) in replies {
        if mode == "fail" {
            assert_eq!(
                reply.err(),
                "SEARCH_TIMEOUT Timeout limit was reached",
                "{mode}"
            );
        } else {
            assert!(cut_short(&reply), "{mode}: {reply:?}");
            assert!(reply.get("results").arr().len() <= 10, "{mode}: {reply:?}");
        }
    }
}

/// FT.AGGREGATE's `TIMEOUT` is the option where an option can be, not a word
/// of another clause: an `APPLY … AS TIMEOUT`, or a parameter of that name,
/// was taken for it, and the word after it for the milliseconds.
#[test]
fn an_aggregate_word_named_timeout_is_not_the_option() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "tn",
            "PREFIX",
            "1",
            "tn:",
            "SCHEMA",
            "n",
            "NUMERIC",
            "c",
            "TAG",
        ])
        .ok()
    );
    c.cmd(&["HSET", "tn:1", "n", "1", "c", "red"]);
    c.cmd(&["HSET", "tn:2", "n", "2", "c", "blue"]);

    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "tn",
        "*",
        "LOAD",
        "1",
        "@n",
        "APPLY",
        "@n*10",
        "AS",
        "TIMEOUT",
        "SORTBY",
        "2",
        "@n",
        "ASC",
    ]);
    assert_eq!(reply.arr()[0].i(), 2, "{reply:?}");
    assert_eq!(
        reply.arr()[1].pairs(),
        [
            ("n".to_string(), "1".to_string()),
            ("TIMEOUT".to_string(), "10".to_string())
        ],
        "{reply:?}"
    );

    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "tn",
        "@c:{$TIMEOUT}",
        "PARAMS",
        "2",
        "TIMEOUT",
        "red",
        "LOAD",
        "1",
        "@n",
        "DIALECT",
        "2",
    ]);
    assert_eq!(reply.arr()[0].i(), 1, "{reply:?}");
    assert_eq!(
        reply.arr()[1].pairs(),
        [("n".to_string(), "1".to_string())],
        "{reply:?}"
    );

    // The option itself, after them, is still read, and checked.
    assert!(
        c.cmd(&[
            "FT.AGGREGATE",
            "tn",
            "*",
            "APPLY",
            "@n",
            "AS",
            "TIMEOUT",
            "TIMEOUT",
            "soon",
        ])
        .err()
        .contains("TIMEOUT")
    );
}

/// `SCORE` and `SCORE_FIELD`, by the values Redis 8.10.2 gives the same
/// index and documents.
#[test]
fn score_field_multiplies_scores_as_redis_does() {
    let mut c = conn();

    for bad in ["-1", "1.1", "2", "inf", "abc"] {
        assert_eq!(
            c.cmd(&["FT.CREATE", "bad", "SCORE", bad, "SCHEMA", "title", "TEXT"])
                .err(),
            "Invalid score",
            "SCORE {bad}"
        );
    }

    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sf",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sf:",
            "SCORE_FIELD",
            "rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    let info = c.cmd(&["FT.INFO", "sf"]);
    let definition = info
        .arr()
        .chunks(2)
        .find(|pair| matches!(&pair[0], V::Str(k) if k == "index_definition"))
        .map(|pair| &pair[1])
        .unwrap();
    assert!(definition.has("default_score", "0.25"), "{definition:?}");
    assert!(definition.has("score_field", "rank"), "{definition:?}");

    for (id, rank) in [("4", "4"), ("2.5", "2.5"), ("0.5", "0.5")] {
        c.cmd(&["HSET", &format!("sf:{id}"), "title", "hello", "rank", rank]);
    }
    c.cmd(&["HSET", "sf:missing", "title", "hello"]);

    let cases: [(&str, &[(&str, f64)]); 8] = [
        (
            "BM25STD",
            &[
                ("sf:4", 0.4214420626313054),
                ("sf:2.5", 0.2634012891445659),
                ("sf:0.5", 0.052680257828913175),
                ("sf:missing", 0.026340128914456588),
            ],
        ),
        (
            "BM25STD.TANH",
            &[
                ("sf:4", 0.10497237569060779),
                ("sf:2.5", 0.06575530560834844),
                ("sf:0.5", 0.013169303058203206),
                ("sf:missing", 0.00658493704878366),
            ],
        ),
        (
            "BM25",
            &[
                ("sf:4", 1.8181817787737895),
                ("sf:2.5", 1.1363636117336184),
                ("sf:0.5", 0.2272727223467237),
                ("sf:missing", 0.11363636117336184),
            ],
        ),
        (
            "TFIDF",
            &[
                ("sf:4", 4.0),
                ("sf:2.5", 2.5),
                ("sf:0.5", 0.5),
                ("sf:missing", 0.25),
            ],
        ),
        (
            "TFIDF.DOCNORM",
            &[
                ("sf:4", 4.0),
                ("sf:2.5", 2.5),
                ("sf:0.5", 0.5),
                ("sf:missing", 0.25),
            ],
        ),
        (
            "DOCSCORE",
            &[
                ("sf:4", 4.0),
                ("sf:2.5", 2.5),
                ("sf:0.5", 0.5),
                ("sf:missing", 0.25),
            ],
        ),
        (
            "DISMAX",
            &[
                ("sf:4", 1.0),
                ("sf:2.5", 1.0),
                ("sf:0.5", 1.0),
                ("sf:missing", 1.0),
            ],
        ),
        (
            "HAMMING",
            &[
                ("sf:4", 0.0),
                ("sf:2.5", 0.0),
                ("sf:0.5", 0.0),
                ("sf:missing", 0.0),
            ],
        ),
    ];
    for (scorer, want) in cases {
        assert_scores(&mut c, "sf", "hello", &["SCORER", scorer], want);
    }
    c.cmd(&["FT.DROPINDEX", "sf", "DD"]);

    // `SCORE` alone applies to every document; a field that is not a number
    // is the default, and is not trimmed or otherwise read.
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sfs",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sfs:",
            "SCORE",
            "0.5",
            "SCORE_FIELD",
            "rank",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    for (id, rank) in [
        ("plain", None),
        ("+2", Some("+2")),
        ("-2", Some("-2")),
        ("space", Some(" 5 ")),
        ("text", Some("abc")),
    ] {
        let key = format!("sfs:{id}");
        let mut hset = vec!["HSET", key.as_str(), "title", "hello"];
        if let Some(rank) = rank {
            hset.extend_from_slice(&["rank", rank]);
        }
        c.cmd(&hset);
    }
    assert_scores(
        &mut c,
        "sfs",
        "hello",
        &["SCORER", "DOCSCORE"],
        &[
            ("sfs:plain", 0.5),
            ("sfs:+2", 2.0),
            ("sfs:-2", -2.0),
            ("sfs:space", 0.5),
            ("sfs:text", 0.5),
        ],
    );
    c.cmd(&["FT.DROPINDEX", "sfs", "DD"]);
}

/// `SCORE` without `SCORE_FIELD` applies to every document, and a field it
/// does not name is not read.
#[test]
fn score_alone_applies_to_every_document() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "so",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "so:",
            "SCORE",
            "0.5",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    c.cmd(&["HSET", "so:1", "title", "hello", "rank", "10"]);
    assert_scores(
        &mut c,
        "so",
        "hello",
        &["SCORER", "DOCSCORE"],
        &[("so:1", 0.5)],
    );
    assert_scores(&mut c, "so", "hello", &[], &[("so:1", 0.14384103622589042)]);
    c.cmd(&["FT.DROPINDEX", "so", "DD"]);
}

/// `SCORE` is read as a 32-bit float too, by the values Redis 8.10.2 gives
/// the same indexes.
#[test]
fn a_default_score_is_read_as_a_f32() {
    let mut c = conn();
    for (name, score, want) in [
        ("sd01", "0.1", 0.10000000149011612),
        ("sd02", "0.123456789", 0.12345679104328156),
        ("sd03", "1e-7", 1.0000000116860974e-7),
    ] {
        let prefix = format!("{name}:");
        assert!(
            c.cmd(&[
                "FT.CREATE",
                name,
                "ON",
                "HASH",
                "PREFIX",
                "1",
                &prefix,
                "SCORE",
                score,
                "SCHEMA",
                "title",
                "TEXT",
            ])
            .ok(),
            "SCORE {score:?}"
        );
        let key = format!("{name}:1");
        c.cmd(&["HSET", &key, "title", "hello"]);
        assert_scores(
            &mut c,
            name,
            "hello",
            &["SCORER", "DOCSCORE"],
            &[(key.as_str(), want)],
        );
        c.cmd(&["FT.DROPINDEX", name, "DD"]);
    }
}

/// `SCORE_FIELD` reads a hash field as a 32-bit float, by the values Redis
/// 8.10.2 gives the same documents.
#[test]
fn a_score_field_is_read_as_a_f32() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sf32",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sf32:",
            "SCORE_FIELD",
            "rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    for (id, rank) in [
        ("a", "0.1"),
        ("b", "123456.789"),
        ("c", "1e-20"),
        ("d", "1e-45"),
        ("e", "1e-46"),
        ("f", "3.4e38"),
        ("g", "3.5e38"),
        ("h", "1.0000001788139343261718749"),
    ] {
        c.cmd(&[
            "HSET",
            &format!("sf32:{id}"),
            "title",
            "hello",
            "rank",
            rank,
        ]);
    }
    let mut got = c
        .cmd(&[
            "FT.SEARCH",
            "sf32",
            "hello",
            "SCORER",
            "DOCSCORE",
            "WITHSCORES",
            "NOCONTENT",
            "DIALECT",
            "2",
        ])
        .scores();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let score = |id: &str| got.iter().find(|(name, _)| name == id).unwrap().1;
    assert_eq!(score("sf32:a"), 0.10000000149011612);
    assert_eq!(score("sf32:b"), 1.234567890625e+5);
    assert_eq!(score("sf32:c"), 9.999999682655225e-21);
    assert_eq!(score("sf32:d"), 1.401298464324817e-45);
    assert_eq!(score("sf32:e"), 0.0);
    assert_eq!(score("sf32:f"), 3.3999999521443642e+38);
    assert!(score("sf32:g").is_infinite() && score("sf32:g").is_sign_positive());
    // Redis reads the field as f64 and narrows to f32. The decimal is just
    // below a float midpoint, so a direct f32 parse rounds down instead.
    assert_eq!(score("sf32:h"), 1.000000238418579);
    c.cmd(&["FT.DROPINDEX", "sf32", "DD"]);
}

/// `SCORE_FIELD` reads the hash field it names; a schema alias does not
/// redirect it.
#[test]
fn a_hash_score_field_is_read_by_its_raw_name() {
    let mut c = conn();

    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sfa",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sfa:",
            "SCORE_FIELD",
            "salias",
            "SCORE",
            "0.25",
            "SCHEMA",
            "rank",
            "AS",
            "salias",
            "NUMERIC",
        ])
        .ok()
    );
    c.cmd(&["HSET", "sfa:raw", "rank", "2"]);
    c.cmd(&["HSET", "sfa:alias", "rank", "2", "salias", "5"]);
    assert_scores(
        &mut c,
        "sfa",
        "*",
        &["SCORER", "DOCSCORE"],
        &[("sfa:raw", 0.25), ("sfa:alias", 5.0)],
    );

    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sfr",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sfr:",
            "SCORE_FIELD",
            "rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "rank",
            "AS",
            "salias",
            "NUMERIC",
        ])
        .ok()
    );
    c.cmd(&["HSET", "sfr:1", "rank", "2"]);
    assert_scores(
        &mut c,
        "sfr",
        "*",
        &["SCORER", "DOCSCORE"],
        &[("sfr:1", 2.0)],
    );
    c.cmd(&["FT.DROPINDEX", "sfa", "DD"]);
    c.cmd(&["FT.DROPINDEX", "sfr", "DD"]);
}

#[test]
fn score_option_trims_whitespace_and_info_omits_zero() {
    let mut c = conn();
    for (name, score, want) in [
        ("sw1", " 0.5 ", Some("0.5")),
        ("sw2", " 0.5", Some("0.5")),
        ("sw3", "0.5 ", Some("0.5")),
        ("szero", "0", None),
        ("snegzero", "-0", None),
        ("sone", "1", Some("1")),
        ("snan", "nan", Some("nan")),
        ("ssci", "0.0000001", Some("1e-7")),
    ] {
        let prefix = format!("{name}:");
        assert!(
            c.cmd(&[
                "FT.CREATE",
                name,
                "ON",
                "HASH",
                "PREFIX",
                "1",
                &prefix,
                "SCORE",
                score,
                "SCHEMA",
                "title",
                "TEXT",
            ])
            .ok(),
            "SCORE {score:?}"
        );
        let info = c.cmd(&["FT.INFO", name]);
        let definition = info
            .arr()
            .chunks(2)
            .find(|pair| matches!(&pair[0], V::Str(k) if k == "index_definition"))
            .map(|pair| &pair[1])
            .unwrap();
        match want {
            Some(value) => assert!(
                definition.has("default_score", value),
                "SCORE {score:?}: {definition:?}"
            ),
            None => assert!(
                !definition
                    .arr()
                    .chunks(2)
                    .any(|pair| matches!(&pair[0], V::Str(k) if k == "default_score")),
                "SCORE {score:?}: {definition:?}"
            ),
        }
        c.cmd(&["FT.DROPINDEX", name, "DD"]);
    }
}

#[test]
fn score_field_special_values_match_redis() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sp",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sp:",
            "SCORE_FIELD",
            "rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "title",
            "TEXT",
            "n",
            "NUMERIC",
            "SORTABLE",
        ])
        .ok()
    );
    for (id, rank) in [
        ("a", Some("2")),
        ("b", Some("-inf")),
        ("c", Some("inf")),
        ("d", None),
        ("e", Some("nan")),
        ("f", Some("NaN")),
        ("g", Some("-0")),
    ] {
        let key = format!("sp:{id}");
        let mut hset = vec!["HSET", key.as_str(), "title", "hello", "n", "1"];
        if let Some(rank) = rank {
            hset.extend_from_slice(&["rank", rank]);
        }
        c.cmd(&hset);
    }

    let reply = c.cmd(&[
        "FT.SEARCH",
        "sp",
        "hello",
        "SCORER",
        "DOCSCORE",
        "WITHSCORES",
        "NOCONTENT",
        "DIALECT",
        "2",
    ]);
    let mut got = reply.scores();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["sp:a", "sp:c", "sp:d", "sp:e", "sp:f", "sp:g"]
    );
    let score = |id: &str| got.iter().find(|(name, _)| name == id).unwrap().1;
    assert_eq!(score("sp:a"), 2.0);
    assert!(score("sp:c").is_infinite() && score("sp:c").is_sign_positive());
    assert_eq!(score("sp:d"), 0.25);
    assert_eq!(score("sp:e"), 0.25);
    assert_eq!(score("sp:f"), 0.25);
    assert!(score("sp:g") == 0.0 && score("sp:g").is_sign_negative());

    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "sp",
            "hello",
            "SCORER",
            "DOCSCORE",
            "SORTBY",
            "n",
            "ASC",
            "NOCONTENT",
            "DIALECT",
            "2",
        ])
        .arr()[0]
            .i(),
        7
    );
    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "sp",
            "hello",
            "SCORER",
            "DOCSCORE",
            "SORTBY",
            "n",
            "ASC",
            "WITHSCORES",
            "NOCONTENT",
            "DIALECT",
            "2",
        ])
        .arr()[0]
            .i(),
        6
    );
    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "sp",
            "hello",
            "SCORER",
            "DOCSCORE",
            "LIMIT",
            "0",
            "0",
            "DIALECT",
            "2",
        ])
        .arr()[0]
            .i(),
        7
    );
    assert_eq!(
        c.cmd(&[
            "FT.SEARCH",
            "sp",
            "hello",
            "SCORER",
            "DOCSCORE",
            "LIMIT",
            "0",
            "0",
            "WITHSCORES",
            "DIALECT",
            "2",
        ])
        .arr()[0]
            .i(),
        6
    );

    let aggregate = |c: &mut Conn, args: &[&str]| -> i64 {
        let mut all = vec!["FT.AGGREGATE", "sp", "hello", "SCORER", "DOCSCORE"];
        all.extend_from_slice(args);
        all.push("DIALECT");
        all.push("2");
        c.cmd(&all).arr()[0].i()
    };
    assert_eq!(aggregate(&mut c, &["LOAD", "1", "@n"]), 7);
    assert_eq!(aggregate(&mut c, &["ADDSCORES", "LOAD", "1", "@n"]), 6);

    let tfidf = c
        .cmd(&[
            "FT.SEARCH",
            "sp",
            "hello",
            "SCORER",
            "TFIDF",
            "WITHSCORES",
            "NOCONTENT",
            "DIALECT",
            "2",
        ])
        .scores();
    assert!(
        tfidf
            .iter()
            .any(|(id, score)| id == "sp:b" && *score == 0.0)
    );
    let tanh = c
        .cmd(&[
            "FT.SEARCH",
            "sp",
            "hello",
            "SCORER",
            "BM25STD.TANH",
            "WITHSCORES",
            "NOCONTENT",
            "DIALECT",
            "2",
        ])
        .scores();
    assert!(
        tanh.iter()
            .any(|(id, score)| id == "sp:b" && *score == -1.0)
    );
    c.cmd(&["FT.DROPINDEX", "sp", "DD"]);
}

#[test]
fn negative_document_scores_clamp_for_bm25_and_tfidf() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "sn",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "sn:",
            "SCORE_FIELD",
            "rank",
            "SCORE",
            "0.25",
            "SCHEMA",
            "title",
            "TEXT",
        ])
        .ok()
    );
    for (id, rank) in [("p", "2"), ("n", "-2"), ("z", "0"), ("m", "-inf")] {
        c.cmd(&["HSET", &format!("sn:{id}"), "title", "hello", "rank", rank]);
    }

    let scores = |c: &mut Conn, scorer: &str| {
        let mut got = c
            .cmd(&[
                "FT.SEARCH",
                "sn",
                "hello",
                "SCORER",
                scorer,
                "WITHSCORES",
                "NOCONTENT",
                "DIALECT",
                "2",
            ])
            .scores();
        got.sort_by(|a, b| a.0.cmp(&b.0));
        got
    };
    let raw = scores(&mut c, "DOCSCORE");
    assert_eq!(
        raw.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["sn:n", "sn:p", "sn:z"]
    );
    assert_eq!(raw.iter().find(|(id, _)| id == "sn:n").unwrap().1, -2.0);

    for scorer in ["BM25", "TFIDF"] {
        let got = scores(&mut c, scorer);
        assert_eq!(
            got.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            ["sn:m", "sn:n", "sn:p", "sn:z"],
            "{scorer}"
        );
        for id in ["sn:m", "sn:n", "sn:z"] {
            let score = got.iter().find(|(name, _)| name == id).unwrap().1;
            assert_eq!(score, 0.0, "{scorer} {id}");
            assert!(!score.is_sign_negative(), "{scorer} {id}");
        }
    }

    let std = scores(&mut c, "BM25STD");
    assert_eq!(
        std.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["sn:n", "sn:p", "sn:z"]
    );
    assert!(std.iter().find(|(id, _)| id == "sn:n").unwrap().1 < 0.0);

    let tanh = scores(&mut c, "BM25STD.TANH");
    assert_eq!(
        tanh.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["sn:m", "sn:n", "sn:p", "sn:z"]
    );
    assert_eq!(tanh.iter().find(|(id, _)| id == "sn:m").unwrap().1, -1.0);

    c.cmd(&["FT.DROPINDEX", "sn", "DD"]);
}

/// A grouped aggregation reports how many groups there are, not how many
/// are on the page: a client pages through the groups by that number
/// (redis-py's `AggregateResult.total`). It reported the page, 10 for a
/// `LIMIT 0 10` over a thousand groups, where Redis 8.10 reports the
/// thousand. Redis's total is the groups the last `GROUPBY` made, before
/// `LIMIT` or `SORTBY ... MAX` cut them down.
#[test]
fn a_grouped_aggregation_reports_the_number_of_groups() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "gtot",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "gtot:",
            "SCHEMA",
            "f",
            "NUMERIC",
            "SORTABLE",
        ])
        .ok()
    );
    // 28 documents in 7 groups of 4.
    for i in 0..28 {
        c.cmd(&["HSET", &format!("gtot:{i}"), "f", &(i % 7).to_string()]);
    }
    let group = ["*", "GROUPBY", "1", "@f", "REDUCE", "COUNT", "0", "AS", "n"];
    let run = |c: &mut Conn, tail: &[&str]| -> V {
        let mut cmd = vec!["FT.AGGREGATE", "gtot"];
        cmd.extend_from_slice(&group);
        cmd.extend_from_slice(tail);
        c.cmd(&cmd)
    };
    // (the clauses after the GROUPBY, the rows on the page); the total of
    // every one of them is 7.
    let cases: &[(&[&str], usize)] = &[
        (&[], 7),
        (&["LIMIT", "0", "3"], 3),
        (&["LIMIT", "2", "3"], 3),
        (&["LIMIT", "0", "0"], 0),
        (&["LIMIT", "50", "3"], 0),
        (&["LIMIT", "0", "100"], 7),
        (&["SORTBY", "2", "@n", "DESC", "MAX", "3"], 3),
        (
            &["SORTBY", "2", "@n", "DESC", "MAX", "3", "LIMIT", "1", "1"],
            1,
        ),
        (&["APPLY", "@n*2", "AS", "d", "LIMIT", "0", "2"], 2),
        (
            &["LIMIT", "0", "3", "SORTBY", "2", "@n", "DESC", "MAX", "2"],
            2,
        ),
    ];
    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));
    for (tail, page) in cases {
        let reply = run(&mut c, tail);
        assert_eq!(reply.arr()[0].i(), 7, "RESP2 {tail:?}");
        assert_eq!(reply.arr().len() - 1, *page, "RESP2 page {tail:?}");
        let reply = run(&mut c3, tail);
        assert_eq!(reply.get("total_results").i(), 7, "RESP3 {tail:?}");
        assert_eq!(
            reply.get("results").arr().len(),
            *page,
            "RESP3 page {tail:?}"
        );
    }

    // A later GROUPBY counts its own groups: one, here.
    let reply = run(
        &mut c,
        &[
            "LIMIT", "0", "3", "GROUPBY", "0", "REDUCE", "COUNT", "0", "AS", "c",
        ],
    );
    assert_eq!(reply.arr()[0].i(), 1);

    // A FILTER after the GROUPBY and no LIMIT: the groups that pass (f is
    // 5 and 6), which is what Redis reports. With a LIMIT Redis's total
    // depends on how much it read and differs between RESP2 and RESP3, so it
    // is left as it was: the page.
    let reply = run(&mut c, &["FILTER", "@f>4"]);
    assert_eq!(reply.arr()[0].i(), 2);

    // No GROUPBY: unchanged, the rows of the page.
    let reply = c3.cmd(&[
        "FT.AGGREGATE",
        "gtot",
        "*",
        "LOAD",
        "1",
        "@f",
        "LIMIT",
        "0",
        "10",
    ]);
    assert_eq!(reply.get("total_results").i(), 10);

    // `WITHCURSOR`: the groups with the first page, 0 with the pages after
    // it, as Redis answers.
    let reply = run(&mut c, &["WITHCURSOR", "COUNT", "3"]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 7);
    assert_eq!(reply.arr()[0].arr().len() - 1, 3);
    let cursor = reply.arr()[1].i().to_string();
    let reply = c.cmd(&["FT.CURSOR", "READ", "gtot", &cursor, "COUNT", "3"]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 0);
    assert_eq!(reply.arr()[0].arr().len() - 1, 3);
    let cursor = reply.arr()[1].i().to_string();
    let reply = c.cmd(&["FT.CURSOR", "READ", "gtot", &cursor, "COUNT", "3"]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 0);
    assert_eq!(reply.arr()[0].arr().len() - 1, 1);
    assert_eq!(reply.arr()[1].i(), 0);
    let reply = run(&mut c, &["LIMIT", "0", "2", "WITHCURSOR", "COUNT", "3"]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 7);
    assert_eq!(reply.arr()[0].arr().len() - 1, 2);

    c.cmd(&["FT.DROPINDEX", "gtot", "DD"]);
}

/// A sorted aggregation with no `GROUPBY` reports the rows that reached the
/// sort as `total_results`, whatever `LIMIT` or `MAX` keep of them, as Redis
/// 8.10 does: a client pages through it by that number. A `FILTER` or `APPLY`
/// before the `SORTBY` changes what reaches it; after a `GROUPBY` the total
/// is still the number of groups; a `SORTBY` with no keys, a `FILTER` after
/// the `SORTBY`, and a query with no `SORTBY` report their page.
#[test]
fn a_sorted_aggregation_reports_the_rows_that_reached_the_sort() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "stot",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "stot:",
            "SCHEMA",
            "n",
            "NUMERIC",
            "SORTABLE",
            "t",
            "TAG",
        ])
        .ok()
    );
    for i in 1..=5 {
        let t = if i % 2 == 1 { "red" } else { "blue" };
        c.cmd(&["HSET", &format!("stot:{i}"), "n", &i.to_string(), "t", t]);
    }
    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));
    // (the query after the index name, the total, the rows on the page)
    let cases: &[(&str, usize, usize)] = &[
        ("* SORTBY 2 @n ASC", 5, 5),
        ("* SORTBY 2 @n ASC MAX 2", 5, 2),
        ("* SORTBY 2 @n ASC LIMIT 0 2", 5, 2),
        ("* SORTBY 2 @n ASC LIMIT 3 2", 5, 2),
        ("* LOAD 1 @n SORTBY 2 @n DESC LIMIT 0 1", 5, 1),
        ("* APPLY @n*2 AS m SORTBY 2 @m ASC LIMIT 0 1", 5, 1),
        ("* FILTER @n>2 SORTBY 2 @n ASC LIMIT 0 1", 3, 1),
        ("@n:[2~4] SORTBY 2 @n ASC LIMIT 0 1", 3, 1),
        // After a GROUPBY: the groups (2), and those that reach the sort
        // after a FILTER.
        (
            "* GROUPBY 1 @t REDUCE COUNT 0 AS c SORTBY 2 @c DESC LIMIT 0 1",
            2,
            1,
        ),
        (
            "* GROUPBY 1 @t REDUCE COUNT 0 AS c SORTBY 2 @c DESC MAX 1",
            2,
            1,
        ),
        (
            "* GROUPBY 1 @t REDUCE COUNT 0 AS c FILTER @c>2 SORTBY 2 @c DESC LIMIT 0 1",
            1,
            1,
        ),
        // Not counted: the page.
        ("* SORTBY 0 LIMIT 0 2", 2, 2),
        ("* SORTBY 2 @n ASC FILTER @n>2", 3, 3),
    ];
    for (query, total, page) in cases {
        let words: Vec<String> = query.split(' ').map(|w| w.replace('~', " ")).collect();
        let mut cmd = vec!["FT.AGGREGATE", "stot"];
        cmd.extend(words.iter().map(|w| w.as_str()));
        let reply = c.cmd(&cmd);
        assert_eq!(reply.arr()[0].i(), *total as i64, "RESP2 {query}");
        assert_eq!(reply.arr().len() - 1, *page, "RESP2 page {query}");
        let reply = c3.cmd(&cmd);
        assert_eq!(
            reply.get("total_results").i(),
            *total as i64,
            "RESP3 {query}"
        );
        assert_eq!(
            reply.get("results").arr().len(),
            *page,
            "RESP3 page {query}"
        );
    }
    // `WITHCURSOR`: the first chunk of a sorted aggregation reports the rows
    // of the chunk, a grouped one its groups.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "stot",
        "*",
        "SORTBY",
        "2",
        "@n",
        "ASC",
        "WITHCURSOR",
        "COUNT",
        "2",
    ]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 2);
    assert_eq!(reply.arr()[0].arr().len() - 1, 2);
    let cursor = reply.arr()[1].i().to_string();
    let reply = c.cmd(&["FT.CURSOR", "READ", "stot", &cursor, "COUNT", "2"]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 2);
    assert_eq!(reply.arr()[0].arr().len() - 1, 2);
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "stot",
        "*",
        "GROUPBY",
        "1",
        "@t",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "c",
        "SORTBY",
        "2",
        "@c",
        "DESC",
        "WITHCURSOR",
        "COUNT",
        "1",
    ]);
    assert_eq!(reply.arr()[0].arr()[0].i(), 2);
    assert_eq!(reply.arr()[0].arr().len() - 1, 1);

    // No SORTBY: the page, as it was.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "stot",
        "*",
        "LOAD",
        "1",
        "@n",
        "LIMIT",
        "0",
        "2",
    ]);
    assert_eq!(reply.arr()[0].i(), 2);

    c.cmd(&["FT.DROPINDEX", "stot", "DD"]);
}

/// An aggregation over hashes that begins with a `GROUPBY` whose reducers
/// keep a running value groups the documents as it reads them, without
/// making each one a row first (#761). What it answers is what grouping the
/// rows answers: the same query with an `APPLY` ahead of its `GROUPBY`,
/// which keeps the rows, gives the same reply, for hashes and hashes with
/// fields that have a TTL (and JSON documents, still grouped from their
/// rows), with reducers that keep a running value and some that do not,
/// and the steps after the `GROUPBY`.
#[test]
fn a_groupby_read_document_by_document_answers_as_grouping_rows_does() {
    let mut c = conn();
    let hash = [
        "FT.CREATE",
        "gstr",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "gstr:",
        "SCHEMA",
        "g",
        "NUMERIC",
        "h",
        "TAG",
        "n",
        "NUMERIC",
        "t",
        "TEXT",
    ];
    assert!(c.cmd(&hash).ok());
    let json = [
        "FT.CREATE",
        "gstj",
        "ON",
        "JSON",
        "PREFIX",
        "1",
        "gstj:",
        "SCHEMA",
        "$.g",
        "AS",
        "g",
        "NUMERIC",
        "$.h",
        "AS",
        "h",
        "TAG",
        "$.n",
        "AS",
        "n",
        "NUMERIC",
        "$.t",
        "AS",
        "t",
        "TEXT",
    ];
    assert!(c.cmd(&json).ok());
    for i in 0..400 {
        let (g, h, n) = (
            (i % 7).to_string(),
            ["a", "b", ""][i % 3],
            // The same number as text that differs: 1.50 and 1.5, 003 and 3.
            if i % 6 == 0 {
                format!("{}.{}0", i % 13, i % 4)
            } else if i % 10 == 3 {
                format!("00{}", i % 13)
            } else {
                format!("{}.{}", i % 13, i % 4)
            },
        );
        let key = format!("gstr:{i}");
        let mut args = vec!["HSET", &key, "g", &g, "h", h, "n", &n, "t", "some words"];
        let m = ((i * 31) % 17).to_string();
        if !i.is_multiple_of(5) {
            args.extend_from_slice(&["m", &m]);
        }
        if i.is_multiple_of(11) {
            args.extend_from_slice(&["n", "not a number"]);
        }
        c.cmd(&args);
        // Fields with a TTL: one far off, one that has passed.
        if i.is_multiple_of(9) {
            c.cmd(&["HPEXPIRE", &key, "100000", "FIELDS", "1", "h"]);
        }
        if i.is_multiple_of(23) {
            c.cmd(&["HPEXPIRE", &key, "1", "FIELDS", "1", "g"]);
        }
        let doc = if !i.is_multiple_of(5) {
            format!(
                r#"{{"g":{g},"h":"{h}","n":{},"m":{m},"t":"some words"}}"#,
                i % 13
            )
        } else {
            format!(r#"{{"g":{g},"h":"{h}","n":"{n}","t":"some words"}}"#)
        };
        c.cmd(&["JSON.SET", &format!("gstj:{i}"), "$", &doc]);
    }
    thread::sleep(Duration::from_millis(50));
    let tails: &[&[&str]] = &[
        &["GROUPBY", "1", "@g", "REDUCE", "COUNT", "0", "AS", "c"],
        &[
            "GROUPBY", "2", "@g", "@h", "REDUCE", "SUM", "1", "@n", "AS", "s", "REDUCE", "AVG",
            "1", "@n", "AS", "a", "REDUCE", "MIN", "1", "@m", "AS", "lo", "REDUCE", "MAX", "1",
            "@m",
        ],
        &[
            "GROUPBY",
            "1",
            "@h",
            "REDUCE",
            "COUNT_DISTINCT",
            "1",
            "@m",
            "AS",
            "d",
            "REDUCE",
            "TOLIST",
            "1",
            "@g",
            "AS",
            "l",
            "REDUCE",
            "STDDEV",
            "1",
            "@n",
            "REDUCE",
            "QUANTILE",
            "2",
            "@m",
            "0.5",
            "AS",
            "q",
        ],
        &[
            "GROUPBY", "1", "@__key", "REDUCE", "COUNT", "0", "LIMIT", "0", "5",
        ],
        &[
            "GROUPBY", "1", "@g", "REDUCE", "SUM", "1", "@m", "AS", "s", "SORTBY", "2", "@s",
            "DESC", "LIMIT", "1", "3",
        ],
        // By a NUMERIC field whose values are the same number as different
        // text (`1.50`, `1.5`, `003`).
        &[
            "GROUPBY", "1", "@n", "REDUCE", "COUNT", "0", "AS", "c", "SORTBY", "2", "@n", "ASC",
            "LIMIT", "0", "100",
        ],
        &[
            "GROUPBY",
            "1",
            "@h",
            "REDUCE",
            "COUNT_DISTINCT",
            "1",
            "@n",
            "AS",
            "d",
            "REDUCE",
            "SUM",
            "1",
            "@n",
            "AS",
            "s",
        ],
        &[
            "GROUPBY", "1", "@g", "REDUCE", "SUM", "1", "@m", "AS", "s", "FILTER", "@s>200",
        ],
        &[
            "GROUPBY", "1", "@h", "REDUCE", "COUNT", "0", "AS", "c", "GROUPBY", "1", "@c",
            "REDUCE", "COUNT", "0", "AS", "cc",
        ],
        &[
            "GROUPBY",
            "1",
            "@g",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "c",
            "WITHCURSOR",
            "COUNT",
            "2",
        ],
    ];
    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));
    for index in ["gstr", "gstj"] {
        for query in ["*", "@t:words"] {
            for tail in tails {
                let mut streamed = vec!["FT.AGGREGATE", index, query];
                streamed.extend_from_slice(tail);
                let mut rows = vec!["FT.AGGREGATE", index, query, "APPLY", "1", "AS", "zz"];
                rows.extend_from_slice(tail);
                for c in [&mut c, &mut c3] {
                    let (a, b) = (c.cmd(&streamed), c.cmd(&rows));
                    // A cursor's id differs; its first page does not.
                    let (a, b) = if tail.contains(&"WITHCURSOR") {
                        (a.arr()[0].clone(), b.arr()[0].clone())
                    } else {
                        (a, b)
                    };
                    assert_eq!(a, b, "{index} {query} {tail:?}");
                    assert!(!matches!(a, V::Err(_)), "{a:?}");
                }
            }
        }
    }
    c.cmd(&["FT.DROPINDEX", "gstr", "DD"]);
    c.cmd(&["FT.DROPINDEX", "gstj", "DD"]);
}

// ── Scores and replies as Redis gives them (#247) ─────────────────────────────
//
// The values below are what Redis 8.10.2 (the `redis:8.10.2` image) replied
// to the same commands on the same index and documents, to the last digit.

/// A query, the options after it, and the (id, score) pairs Redis gave.
type ScoreCase<'a> = (&'a str, &'a [&'a str], &'a [(&'a str, f64)]);
/// A query, its dialect, and the pairs Redis gave.
type DialectCase<'a> = (&'a str, u8, &'a [(&'a str, f64)]);
/// A query, its dialect, the pairs Redis gave, and the scorer.
type ScorerCase<'a> = (&'a str, u8, &'a [(&'a str, f64)], &'a str);

/// FT.SEARCH . WITHSCORES NOCONTENT in `dialect`: the (id, score) pairs
/// against what Redis gave (order apart: ties have no fixed order).
fn assert_scores_in(
    c: &mut Conn,
    index: &str,
    query: &str,
    dialect: u8,
    extra: &[&str],
    want: &[(&str, f64)],
) {
    let dialect = dialect.to_string();
    let mut args = vec![
        "FT.SEARCH",
        index,
        query,
        "WITHSCORES",
        "NOCONTENT",
        "LIMIT",
        "0",
        "100",
        "DIALECT",
        &dialect,
    ];
    args.extend_from_slice(extra);
    let reply = c.cmd(&args);
    let mut got = reply.scores();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let mut want: Vec<(String, f64)> = want.iter().map(|(k, s)| (k.to_string(), *s)).collect();
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got.iter().map(|g| &g.0).collect::<Vec<_>>(),
        want.iter().map(|w| &w.0).collect::<Vec<_>>(),
        "{query} (dialect {dialect}) {extra:?}: {reply:?}"
    );
    for ((id, g), (_, w)) in got.iter().zip(&want) {
        assert!(
            (g - w).abs() <= 1e-9 * w.abs().max(1.0),
            "{query} (dialect {dialect}) {extra:?}: {id} scored {g}, Redis {w}"
        );
    }
}

/// `NOFREQS`: a word counts once in a document, however often it is in it
/// (the document's length, and the most frequent word's frequency of
/// TFIDF's norm, are the real ones).
#[test]
fn nofreqs_counts_each_word_once_as_redis_does() {
    let mut c = conn();
    for (index, prefix, nofreqs) in [("nf247", "nf:", true), ("wf247", "wf:", false)] {
        let mut create = vec!["FT.CREATE", index, "ON", "HASH", "PREFIX", "1", prefix];
        if nofreqs {
            create.push("NOFREQS");
        }
        create.extend(["SCHEMA", "t", "TEXT", "u", "TEXT"]);
        assert!(c.cmd(&create).ok());
        for (id, t, u) in [
            ("1", "apple apple apple banana", "apple cherry"),
            ("2", "apple banana banana banana banana", "banana banana"),
            ("3", "cherry cherry apple", "apple apple apple apple"),
            ("4", "banana", "cherry cherry cherry"),
            ("5", "apple apple", "zzz"),
            ("6", "plum plum plum plum plum plum", "plum"),
        ] {
            c.cmd(&["HSET", &format!("{prefix}{id}"), "t", t, "u", u]);
        }
    }
    let info = c.cmd(&["FT.INFO", "nf247"]);
    assert!(
        matches!(info.get("index_options"), V::Arr(o) if o.len() == 1 && o[0].s() == "NOFREQS"),
        "{info:?}"
    );
    let info = c.cmd(&["FT.INFO", "wf247"]);
    assert!(
        matches!(info.get("index_options"), V::Arr(o) if o.is_empty()),
        "{info:?}"
    );

    #[rustfmt::skip]
    let nofreqs: &[ScoreCase] = &[
        ("apple", &[], &[("nf:5", 1.0943407289002423), ("nf:1", 0.8629005184450389), ("nf:2", 0.8060753614160611), ("nf:3", 0.8060753614160611)]),
        ("banana", &[], &[("nf:4", 0.7879545476287585), ("nf:1", 0.6768591264213853), ("nf:2", 0.632285475898261)]),
        ("apple banana", &[], &[("nf:1", 1.5397596448664244), ("nf:2", 1.4383608373143222)]),
        ("apple | cherry", &[], &[("nf:1", 2.2166187712878096), ("nf:3", 2.070646313212583), ("nf:4", 1.575909095257517), ("nf:5", 1.0943407289002423), ("nf:2", 0.8060753614160611)]),
        ("@t:apple", &[], &[("nf:5", 1.0943407289002423), ("nf:1", 0.8629005184450389), ("nf:2", 0.8060753614160611), ("nf:3", 0.8060753614160611)]),
        ("@u:apple", &[], &[("nf:1", 0.8629005184450389), ("nf:3", 0.8060753614160611)]),
        ("@t:apple @u:apple", &[], &[("nf:1", 1.7258010368900778), ("nf:3", 1.6121507228321221)]),
        ("plum", &[], &[("nf:6", 1.4051864497574047)]),
        ("ap*", &[], &[("nf:5", 0.5471703644501211), ("nf:1", 0.43145025922251945), ("nf:2", 0.40303768070803053), ("nf:3", 0.40303768070803053)]),
        ("\"apple banana\"", &[], &[("nf:1", 1.1083093856439048), ("nf:2", 1.0353231566062915)]),
        ("apple", &["SCORER", "TFIDF"], &[("nf:5", 1.0), ("nf:1", 0.5), ("nf:3", 0.4), ("nf:2", 0.3333333333333333)]),
        ("apple", &["SCORER", "TFIDF.DOCNORM"], &[("nf:5", 0.6666666666666666), ("nf:1", 0.3333333333333333), ("nf:2", 0.2857142857142857), ("nf:3", 0.2857142857142857)]),
        ("apple", &["SCORER", "BM25"], &[("nf:1", 0.39999998728434283), ("nf:2", 0.39999998728434283), ("nf:3", 0.39999998728434283), ("nf:5", 0.39999998728434283)]),
        ("apple", &["SCORER", "DISMAX"], &[("nf:1", 1.0), ("nf:2", 1.0), ("nf:3", 1.0), ("nf:5", 1.0)]),
        ("apple banana", &["SCORER", "TFIDF"], &[("nf:1", 0.75), ("nf:2", 0.5)]),
        ("plum", &["SCORER", "BM25"], &[("nf:6", 0.5999999809265143)]),
    ];
    for (query, extra, want) in nofreqs {
        assert_scores_in(&mut c, "nf247", query, 2, extra, want);
    }
    // The same documents in an index without it: frequencies count.
    #[rustfmt::skip]
    let counted: &[ScoreCase] = &[
        ("apple", &[], &[("wf:3", 1.5160133164052878), ("wf:1", 1.480362386273343), ("wf:5", 1.4003851787934847), ("wf:2", 0.8060753614160611)]),
        ("plum", &[], &[("wf:6", 2.820199424975209)]),
        ("apple", &["SCORER", "TFIDF"], &[("wf:1", 2.0), ("wf:3", 2.0), ("wf:5", 2.0), ("wf:2", 0.3333333333333333)]),
    ];
    for (query, extra, want) in counted {
        assert_scores_in(&mut c, "wf247", query, 2, extra, want);
    }
}

/// Dialect 1: `~` and `-` take the rest of the query as their operand (up to
/// a `)`; a later `~` starts a clause of its own), as in Redis; dialects 2
/// and later take the next clause only.
#[test]
fn dialect_1_prefix_operators_take_the_rest_of_the_query_as_redis_does() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "op247",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "op:",
            "SCHEMA",
            "t",
            "TEXT",
            "n",
            "NUMERIC",
            "g",
            "TAG",
        ])
        .ok()
    );
    for (id, t, n, g) in [
        ("1", "red apple pie", "1", "a"),
        ("2", "green apple tart", "2", "b"),
        ("3", "red cherry pie", "3", "a"),
        ("4", "blue plum cake", "4", "b"),
        ("5", "apple", "5", "a"),
        ("6", "red green blue", "6", "c"),
        ("7", "pie", "7", "c"),
    ] {
        c.cmd(&["HSET", &format!("op:{id}"), "t", t, "n", n, "g", g]);
    }

    #[rustfmt::skip]
    let cases: &[DialectCase] = &[
        ("~red apple", 1, &[("op:1", 2.262276482053579), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("red ~apple pie", 1, &[("op:1", 3.016368642738105), ("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262)]),
        ("~red apple pie", 1, &[("op:1", 3.016368642738105), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("apple ~red pie", 1, &[("op:1", 3.016368642738105), ("op:5", 2.1773083671879347), ("op:2", 1.5081843213690524)]),
        ("~red ~apple pie", 1, &[("op:1", 3.016368642738105), ("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)]),
        ("~green blue plum", 1, &[("op:1", 0.0), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~cherry pie", 1, &[("op:3", 3.8080784297718657), ("op:1", 0.0), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~zzz apple", 1, &[("op:1", 0.0), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("red pie ~zzz", 1, &[("op:1", 1.5081843213690524), ("op:3", 1.5081843213690524)]),
        ("~red apple | pie", 1, &[("op:1", 3.016368642738105), ("op:7", 1.0886541835939674), ("op:3", 0.7540921606845262), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0)]),
        ("(~red apple) pie", 1, &[("op:1", 3.016368642738105), ("op:7", 1.0886541835939674), ("op:3", 0.7540921606845262)]),
        ("~(red apple) pie", 1, &[("op:1", 3.016368642738105), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~red -apple", 1, &[("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262), ("op:1", 0.0), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)]),
        ("-apple ~red", 1, &[("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262), ("op:4", 0.0), ("op:7", 0.0)]),
        ("-apple red", 1, &[("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("red -apple pie", 1, &[("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262)]),
        ("~@t:red apple", 1, &[("op:1", 2.262276482053579), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~@n:[1 3] apple", 1, &[("op:1", 1.5081843213690524), ("op:2", 1.5081843213690524), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("@g:{a} ~red pie", 1, &[("op:1", 2.262276482053579), ("op:3", 2.262276482053579), ("op:5", 1.0886541835939674)]),
        ("apple ~red ~pie cake", 1, &[("op:1", 2.262276482053579), ("op:5", 2.1773083671879347), ("op:2", 1.5081843213690524)]),
        ("~red apple ~pie", 1, &[("op:1", 3.016368642738105), ("op:7", 1.0886541835939674), ("op:3", 0.7540921606845262), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0)]),
        ("~~red apple", 1, &[("op:1", 2.262276482053579), ("op:5", 1.3169014159884864), ("op:7", 1.3169014159884864), ("op:2", 0.9121951205045392), ("op:3", 0.9121951205045392), ("op:4", 0.9121951205045392), ("op:6", 0.9121951205045392)]),
        ("~the apple", 1, &[("op:5", 2.1773083671879347), ("op:1", 1.5081843213690524), ("op:2", 1.5081843213690524), ("op:3", 0.0), ("op:4", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~red the", 1, &[("op:1", 0.7540921606845262), ("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)]),
        ("~red apple", 2, &[("op:1", 2.262276482053579), ("op:5", 2.1773083671879347), ("op:2", 1.5081843213690524)]),
        ("red ~apple pie", 2, &[("op:1", 3.016368642738105), ("op:3", 1.5081843213690524)]),
        ("~red apple pie", 2, &[("op:1", 3.016368642738105)]),
        ("~red apple | pie", 2, &[("op:1", 3.016368642738105), ("op:5", 2.1773083671879347), ("op:2", 1.5081843213690524), ("op:7", 1.0886541835939674), ("op:3", 0.7540921606845262)]),
        ("-apple red", 2, &[("op:3", 0.7540921606845262), ("op:6", 0.7540921606845262)]),
        ("~~red apple", 2, &[("op:5", 3.494209783176421), ("op:2", 2.4203794418735916), ("op:1", 2.262276482053579)]),
        ("-(red -apple)", 1, &[("op:1", 0.0), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)]),
        ("-(@g:{a} -@g:{b})", 1, &[("op:2", 0.0), ("op:4", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~red (apple ~pie)", 1, &[("op:1", 3.016368642738105), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("-red (apple ~pie)", 1, &[("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~red @t:(apple ~pie)", 1, &[("op:1", 3.016368642738105), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("~(red ~apple) pie", 1, &[("op:1", 3.016368642738105), ("op:3", 1.5081843213690524), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("-(red | ~apple) pie", 1, &[("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0)]),
        ("~(red -apple) pie", 1, &[("op:3", 1.5081843213690524), ("op:1", 0.0), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
        ("-red (apple -pie)", 1, &[("op:1", 0.0), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)]),
    ];
    for (query, dialect, want) in cases {
        assert_scores_in(&mut c, "op247", query, *dialect, &[], want);
    }
    #[rustfmt::skip]
    let scorers: &[ScorerCase] = &[
        ("~red apple", 1, &[("op:1", 3.0), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)], "TFIDF"),
        ("red ~apple pie", 1, &[("op:1", 4.0), ("op:3", 1.0), ("op:6", 1.0)], "TFIDF"),
        ("~red ~apple pie", 1, &[("op:1", 4.0), ("op:3", 1.0), ("op:6", 1.0), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)], "TFIDF"),
        ("~red apple", 1, &[("op:1", 0.9813083849762074), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)], "BM25"),
        ("red ~apple pie", 1, &[("op:1", 1.3084111799682765), ("op:3", 0.3271027949920691), ("op:6", 0.3271027949920691)], "BM25"),
        ("~red ~apple pie", 1, &[("op:1", 1.3084111799682765), ("op:3", 0.3271027949920691), ("op:6", 0.3271027949920691), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)], "BM25"),
        ("~red apple", 1, &[("op:1", 2.0), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)], "DISMAX"),
        ("red ~apple pie", 1, &[("op:1", 3.0), ("op:3", 1.0), ("op:6", 1.0)], "DISMAX"),
        ("~red ~apple pie", 1, &[("op:1", 3.0), ("op:3", 1.0), ("op:6", 1.0), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)], "DISMAX"),
        ("~red apple", 1, &[("op:1", 1.0), ("op:2", 0.0), ("op:3", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:6", 0.0), ("op:7", 0.0)], "TFIDF.DOCNORM"),
        ("red ~apple pie", 1, &[("op:1", 1.3333333333333333), ("op:3", 0.3333333333333333), ("op:6", 0.3333333333333333)], "TFIDF.DOCNORM"),
        ("~red ~apple pie", 1, &[("op:1", 1.3333333333333333), ("op:3", 0.3333333333333333), ("op:6", 0.3333333333333333), ("op:2", 0.0), ("op:4", 0.0), ("op:5", 0.0), ("op:7", 0.0)], "TFIDF.DOCNORM"),
    ];
    for (query, dialect, want, scorer) in scorers {
        assert_scores_in(&mut c, "op247", query, *dialect, &["SCORER", scorer], want);
    }
}

/// A query that names no `DIALECT` is read in the engine's default, 1 unless
/// `FT.CONFIG SET DEFAULT_DIALECT` says otherwise (a server of its own: the
/// setting is the process's).
#[test]
fn a_query_with_no_dialect_is_read_in_the_default_dialect() {
    let mut c = own_conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "dd",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "dd:",
            "SCHEMA",
            "t",
            "TEXT",
        ])
        .ok()
    );
    for (id, t) in [("1", "red apple"), ("2", "red cherry"), ("3", "apple")] {
        c.cmd(&["HSET", &format!("dd:{id}"), "t", t]);
    }
    let ids = |c: &mut Conn, extra: &[&str]| {
        let mut args = vec!["FT.SEARCH", "dd", "-apple red", "NOCONTENT"];
        args.extend_from_slice(extra);
        c.cmd(&args).id_set()
    };
    // Dialect 1: not (apple and red). Dialect 2: red, and not apple.
    assert_eq!(ids(&mut c, &[]), ["dd:2", "dd:3"]);
    assert_eq!(ids(&mut c, &["DIALECT", "1"]), ["dd:2", "dd:3"]);
    assert_eq!(ids(&mut c, &["DIALECT", "2"]), ["dd:2"]);
    assert!(c.cmd(&["FT.CONFIG", "SET", "DEFAULT_DIALECT", "2"]).ok());
    assert_eq!(ids(&mut c, &[]), ["dd:2"]);
    assert_eq!(ids(&mut c, &["DIALECT", "1"]), ["dd:2", "dd:3"]);
    // The server setting of Redis 8 is the same value.
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "search-default-dialect"]).arr()[1].s(),
        "2"
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "search-default-dialect", "1"])
            .ok()
    );
    assert_eq!(
        c.cmd(&["FT.CONFIG", "GET", "DEFAULT_DIALECT"]).arr()[0].arr()[1].s(),
        "1"
    );
    assert_eq!(ids(&mut c, &[]), ["dd:2", "dd:3"]);
    assert!(
        c.cmd(&["CONFIG", "SET", "search-default-dialect", "5"])
            .err()
            .contains("search-default-dialect")
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "search-default-dialect", "2"])
            .ok()
    );
    assert_eq!(ids(&mut c, &[]), ["dd:2"]);
}

/// The rows of an FT.AGGREGATE reply, RESP2 or RESP3: each as its name and
/// value pairs, flat.
fn aggregate_rows(reply: &V) -> Vec<Vec<String>> {
    match reply {
        V::Map(_) => reply
            .get("results")
            .arr()
            .iter()
            .map(|row| match row.get("extra_attributes") {
                V::Map(pairs) => pairs
                    .iter()
                    .flat_map(|(k, v)| [k.s().to_string(), v.s().to_string()])
                    .collect(),
                other => panic!("not a map: {other:?}"),
            })
            .collect(),
        V::Arr(rows) => rows[1..]
            .iter()
            .map(|row| row.arr().iter().map(|v| v.s().to_string()).collect())
            .collect(),
        other => panic!("not an FT.AGGREGATE reply: {other:?}"),
    }
}

/// Numbers an FT.AGGREGATE computes, or reads from a NUMERIC field, are
/// written as Redis writes a double: an integer when it is one, else with 12
/// significant digits. Under RESP2 and RESP3 alike (Redis sends strings in
/// both).
#[test]
fn aggregate_numbers_are_written_as_redis_writes_them() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "ag247",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "ag:",
            "SCHEMA",
            "t",
            "TEXT",
            "SORTABLE",
            "g",
            "TAG",
            "n",
            "NUMERIC",
            "m",
            "NUMERIC",
            "SORTABLE",
            "s",
            "TEXT",
        ])
        .ok()
    );
    let values = [
        "1",
        "2",
        "3.5",
        "-7.25",
        "1.20376952202345",
        "123456789012345",
        "0.000001234567",
        "1e20",
        "-1e-7",
        "1234567.891",
        "0",
        "-0.5",
        "100",
        "0.1",
        "3.14159265358979",
        "99999999999.5",
        "12345678901234567890",
        "0.30000000000000004",
    ];
    for (i, v) in values.iter().enumerate() {
        let (key, t, g) = (format!("ag:{i}"), format!("w{i:02}"), ["b", "a"][i % 2]);
        c.cmd(&["HSET", &key, "t", &t, "g", g, "n", v, "m", v, "s", v]);
    }

    #[rustfmt::skip]
    let cases: &[(&str, &[&[&str]])] = &[
        ("LOAD 2 @n @m SORTBY 2 @t ASC LIMIT 0 6", &[&["n", "1", "m", "1", "t", "w00"], &["n", "2", "m", "2", "t", "w01"], &["n", "3.5", "m", "3.5", "t", "w02"], &["n", "-7.25", "m", "-7.25", "t", "w03"], &["n", "1.20376952202", "m", "1.20376952202", "t", "w04"], &["n", "123456789012345", "m", "123456789012345", "t", "w05"]]),
        ("LOAD 3 @t @n @s SORTBY 2 @t ASC LIMIT 6 4", &[&["t", "w06", "n", "1.234567e-06", "s", "0.000001234567"], &["t", "w07", "n", "1e+20", "s", "1e20"], &["t", "w08", "n", "-1e-07", "s", "-1e-7"], &["t", "w09", "n", "1234567.891", "s", "1234567.891"]]),
        ("LOAD 2 @t @n APPLY \"@n*1\" AS x APPLY \"@x*3\" AS y SORTBY 2 @t ASC LIMIT 0 18", &[&["t", "w00", "n", "1", "x", "1", "y", "3"], &["t", "w01", "n", "2", "x", "2", "y", "6"], &["t", "w02", "n", "3.5", "x", "3.5", "y", "10.5"], &["t", "w03", "n", "-7.25", "x", "-7.25", "y", "-21.75"], &["t", "w04", "n", "1.20376952202", "x", "1.20376952202", "y", "3.61130856607"], &["t", "w05", "n", "123456789012345", "x", "123456789012345", "y", "370370367037035"], &["t", "w06", "n", "1.234567e-06", "x", "1.234567e-06", "y", "3.703701e-06"], &["t", "w07", "n", "1e+20", "x", "1e+20", "y", "3e+20"], &["t", "w08", "n", "-1e-07", "x", "-1e-07", "y", "-3e-07"], &["t", "w09", "n", "1234567.891", "x", "1234567.891", "y", "3703703.673"], &["t", "w10", "n", "0", "x", "0", "y", "0"], &["t", "w11", "n", "-0.5", "x", "-0.5", "y", "-1.5"], &["t", "w12", "n", "100", "x", "100", "y", "300"], &["t", "w13", "n", "0.1", "x", "0.1", "y", "0.3"], &["t", "w14", "n", "3.14159265359", "x", "3.14159265359", "y", "9.42477796077"], &["t", "w15", "n", "99999999999.5", "x", "99999999999.5", "y", "299999999998"], &["t", "w16", "n", "1.23456789012e+19", "x", "1.23456789012e+19", "y", "3.70370367037e+19"], &["t", "w17", "n", "0.3", "x", "0.3", "y", "0.9"]]),
        ("LOAD 2 @t @n APPLY \"@n/3\" AS x APPLY \"@x*3\" AS y SORTBY 2 @t ASC LIMIT 0 18", &[&["t", "w00", "n", "1", "x", "0.333333333333", "y", "1"], &["t", "w01", "n", "2", "x", "0.666666666667", "y", "2"], &["t", "w02", "n", "3.5", "x", "1.16666666667", "y", "3.5"], &["t", "w03", "n", "-7.25", "x", "-2.41666666667", "y", "-7.25"], &["t", "w04", "n", "1.20376952202", "x", "0.401256507341", "y", "1.20376952202"], &["t", "w05", "n", "123456789012345", "x", "41152263004115", "y", "123456789012345"], &["t", "w06", "n", "1.234567e-06", "x", "4.11522333333e-07", "y", "1.234567e-06"], &["t", "w07", "n", "1e+20", "x", "3.33333333333e+19", "y", "1e+20"], &["t", "w08", "n", "-1e-07", "x", "-3.33333333333e-08", "y", "-1e-07"], &["t", "w09", "n", "1234567.891", "x", "411522.630333", "y", "1234567.891"], &["t", "w10", "n", "0", "x", "0", "y", "0"], &["t", "w11", "n", "-0.5", "x", "-0.166666666667", "y", "-0.5"], &["t", "w12", "n", "100", "x", "33.3333333333", "y", "100"], &["t", "w13", "n", "0.1", "x", "0.0333333333333", "y", "0.1"], &["t", "w14", "n", "3.14159265359", "x", "1.0471975512", "y", "3.14159265359"], &["t", "w15", "n", "99999999999.5", "x", "33333333333.2", "y", "99999999999.5"], &["t", "w16", "n", "1.23456789012e+19", "x", "4115226300411522560", "y", "1.23456789012e+19"], &["t", "w17", "n", "0.3", "x", "0.1", "y", "0.3"]]),
        ("LOAD 2 @t @n APPLY \"abs(@n)\" AS a APPLY \"floor(@n)\" AS f APPLY \"ceil(@n)\" AS c SORTBY 2 @t ASC LIMIT 0 18", &[&["t", "w00", "n", "1", "a", "1", "f", "1", "c", "1"], &["t", "w01", "n", "2", "a", "2", "f", "2", "c", "2"], &["t", "w02", "n", "3.5", "a", "3.5", "f", "3", "c", "4"], &["t", "w03", "n", "-7.25", "a", "7.25", "f", "-8", "c", "-7"], &["t", "w04", "n", "1.20376952202", "a", "1.20376952202", "f", "1", "c", "2"], &["t", "w05", "n", "123456789012345", "a", "123456789012345", "f", "123456789012345", "c", "123456789012345"], &["t", "w06", "n", "1.234567e-06", "a", "1.234567e-06", "f", "0", "c", "1"], &["t", "w07", "n", "1e+20", "a", "1e+20", "f", "1e+20", "c", "1e+20"], &["t", "w08", "n", "-1e-07", "a", "1e-07", "f", "-1", "c", "0"], &["t", "w09", "n", "1234567.891", "a", "1234567.891", "f", "1234567", "c", "1234568"], &["t", "w10", "n", "0", "a", "0", "f", "0", "c", "0"], &["t", "w11", "n", "-0.5", "a", "0.5", "f", "-1", "c", "0"], &["t", "w12", "n", "100", "a", "100", "f", "100", "c", "100"], &["t", "w13", "n", "0.1", "a", "0.1", "f", "0", "c", "1"], &["t", "w14", "n", "3.14159265359", "a", "3.14159265359", "f", "3", "c", "4"], &["t", "w15", "n", "99999999999.5", "a", "99999999999.5", "f", "99999999999", "c", "100000000000"], &["t", "w16", "n", "1.23456789012e+19", "a", "1.23456789012e+19", "f", "1.23456789012e+19", "c", "1.23456789012e+19"], &["t", "w17", "n", "0.3", "a", "0.3", "f", "0", "c", "1"]]),
        ("LOAD 2 @t @n APPLY \"sqrt(@n)\" AS r SORTBY 2 @n DESC LIMIT 0 8", &[&["t", "w07", "n", "1e+20", "r", "10000000000"], &["t", "w16", "n", "1.23456789012e+19", "r", "3513641828.82"], &["t", "w05", "n", "123456789012345", "r", "11111111.0611"], &["t", "w15", "n", "99999999999.5", "r", "316227.766016"], &["t", "w09", "n", "1234567.891", "r", "1111.11110651"], &["t", "w12", "n", "100", "r", "10"], &["t", "w02", "n", "3.5", "r", "1.87082869339"], &["t", "w14", "n", "3.14159265359", "r", "1.77245385091"]]),
        ("LOAD 2 @t @n APPLY \"exp(@n)\" AS r SORTBY 2 @n DESC LIMIT 0 8", &[&["t", "w07", "n", "1e+20", "r", "inf"], &["t", "w16", "n", "1.23456789012e+19", "r", "inf"], &["t", "w05", "n", "123456789012345", "r", "inf"], &["t", "w15", "n", "99999999999.5", "r", "inf"], &["t", "w09", "n", "1234567.891", "r", "inf"], &["t", "w12", "n", "100", "r", "2.68811714182e+43"], &["t", "w02", "n", "3.5", "r", "33.1154519587"], &["t", "w14", "n", "3.14159265359", "r", "23.1406926328"]]),
        ("LOAD 2 @t @n APPLY \"log(@n)\" AS r SORTBY 2 @n DESC LIMIT 0 8", &[&["t", "w07", "n", "1e+20", "r", "46.0517018599"], &["t", "w16", "n", "1.23456789012e+19", "r", "43.9598377892"], &["t", "w05", "n", "123456789012345", "r", "32.4469123242"], &["t", "w15", "n", "99999999999.5", "r", "25.3284360229"], &["t", "w09", "n", "1234567.891", "r", "14.026231581"], &["t", "w12", "n", "100", "r", "4.60517018599"], &["t", "w02", "n", "3.5", "r", "1.2527629685"], &["t", "w14", "n", "3.14159265359", "r", "1.14472988585"]]),
        ("LOAD 2 @t @n APPLY \"log2(@n)\" AS r SORTBY 2 @n DESC LIMIT 0 8", &[&["t", "w07", "n", "1e+20", "r", "66.4385618977"], &["t", "w16", "n", "1.23456789012e+19", "r", "63.4206399768"], &["t", "w05", "n", "123456789012345", "r", "46.8109995023"], &["t", "w15", "n", "99999999999.5", "r", "36.5412090438"], &["t", "w09", "n", "1234567.891", "r", "20.2355747443"], &["t", "w12", "n", "100", "r", "6.64385618977"], &["t", "w02", "n", "3.5", "r", "1.80735492206"], &["t", "w14", "n", "3.14159265359", "r", "1.65149612947"]]),
        ("LOAD 2 @t @n APPLY \"@n/0\" AS r SORTBY 2 @n DESC LIMIT 0 10", &[&["t", "w07", "n", "1e+20", "r", "inf"], &["t", "w16", "n", "1.23456789012e+19", "r", "inf"], &["t", "w05", "n", "123456789012345", "r", "inf"], &["t", "w15", "n", "99999999999.5", "r", "inf"], &["t", "w09", "n", "1234567.891", "r", "inf"], &["t", "w12", "n", "100", "r", "inf"], &["t", "w02", "n", "3.5", "r", "inf"], &["t", "w14", "n", "3.14159265359", "r", "inf"], &["t", "w01", "n", "2", "r", "inf"], &["t", "w04", "n", "1.20376952202", "r", "inf"]]),
        ("LOAD 2 @t @n APPLY \"@n*@n\" AS r SORTBY 2 @n DESC LIMIT 0 18", &[&["t", "w07", "n", "1e+20", "r", "1e+40"], &["t", "w16", "n", "1.23456789012e+19", "r", "1.52415787532e+38"], &["t", "w05", "n", "123456789012345", "r", "1.52415787532e+28"], &["t", "w15", "n", "99999999999.5", "r", "9.9999999999e+21"], &["t", "w09", "n", "1234567.891", "r", "1.52415787749e+12"], &["t", "w12", "n", "100", "r", "10000"], &["t", "w02", "n", "3.5", "r", "12.25"], &["t", "w14", "n", "3.14159265359", "r", "9.86960440109"], &["t", "w01", "n", "2", "r", "4"], &["t", "w04", "n", "1.20376952202", "r", "1.44906106215"], &["t", "w00", "n", "1", "r", "1"], &["t", "w17", "n", "0.3", "r", "0.09"], &["t", "w13", "n", "0.1", "r", "0.01"], &["t", "w06", "n", "1.234567e-06", "r", "1.52415567749e-12"], &["t", "w10", "n", "0", "r", "0"], &["t", "w08", "n", "-1e-07", "r", "1e-14"], &["t", "w11", "n", "-0.5", "r", "0.25"], &["t", "w03", "n", "-7.25", "r", "52.5625"]]),
        ("LOAD 2 @t @s APPLY \"@s*2\" AS r SORTBY 2 @t ASC LIMIT 0 18", &[&["t", "w00", "s", "1", "r", "2"], &["t", "w01", "s", "2", "r", "4"], &["t", "w02", "s", "3.5", "r", "7"], &["t", "w03", "s", "-7.25", "r", "-14.5"], &["t", "w04", "s", "1.20376952202345", "r", "2.40753904405"], &["t", "w05", "s", "123456789012345", "r", "246913578024690"], &["t", "w06", "s", "0.000001234567", "r", "2.469134e-06"], &["t", "w07", "s", "1e20", "r", "2e+20"], &["t", "w08", "s", "-1e-7", "r", "-2e-07"], &["t", "w09", "s", "1234567.891", "r", "2469135.782"], &["t", "w10", "s", "0", "r", "0"], &["t", "w11", "s", "-0.5", "r", "-1"], &["t", "w12", "s", "100", "r", "200"], &["t", "w13", "s", "0.1", "r", "0.2"], &["t", "w14", "s", "3.14159265358979", "r", "6.28318530718"], &["t", "w15", "s", "99999999999.5", "r", "199999999999"], &["t", "w16", "s", "12345678901234567890", "r", "2.46913578025e+19"], &["t", "w17", "s", "0.30000000000000004", "r", "0.6"]]),
        ("LOAD 2 @t @s APPLY \"to_number(@s)\" AS r SORTBY 2 @t ASC LIMIT 0 18", &[&["t", "w00", "s", "1", "r", "1"], &["t", "w01", "s", "2", "r", "2"], &["t", "w02", "s", "3.5", "r", "3.5"], &["t", "w03", "s", "-7.25", "r", "-7.25"], &["t", "w04", "s", "1.20376952202345", "r", "1.20376952202"], &["t", "w05", "s", "123456789012345", "r", "123456789012345"], &["t", "w06", "s", "0.000001234567", "r", "1.234567e-06"], &["t", "w07", "s", "1e20", "r", "1e+20"], &["t", "w08", "s", "-1e-7", "r", "-1e-07"], &["t", "w09", "s", "1234567.891", "r", "1234567.891"], &["t", "w10", "s", "0", "r", "0"], &["t", "w11", "s", "-0.5", "r", "-0.5"], &["t", "w12", "s", "100", "r", "100"], &["t", "w13", "s", "0.1", "r", "0.1"], &["t", "w14", "s", "3.14159265358979", "r", "3.14159265359"], &["t", "w15", "s", "99999999999.5", "r", "99999999999.5"], &["t", "w16", "s", "12345678901234567890", "r", "1.23456789012e+19"], &["t", "w17", "s", "0.30000000000000004", "r", "0.3"]]),
        ("LOAD 2 @t @s APPLY \"to_str(@s)\" AS r SORTBY 2 @t ASC LIMIT 0 18", &[&["t", "w00", "s", "1", "r", "1"], &["t", "w01", "s", "2", "r", "2"], &["t", "w02", "s", "3.5", "r", "3.5"], &["t", "w03", "s", "-7.25", "r", "-7.25"], &["t", "w04", "s", "1.20376952202345", "r", "1.20376952202345"], &["t", "w05", "s", "123456789012345", "r", "123456789012345"], &["t", "w06", "s", "0.000001234567", "r", "0.000001234567"], &["t", "w07", "s", "1e20", "r", "1e20"], &["t", "w08", "s", "-1e-7", "r", "-1e-7"], &["t", "w09", "s", "1234567.891", "r", "1234567.891"], &["t", "w10", "s", "0", "r", "0"], &["t", "w11", "s", "-0.5", "r", "-0.5"], &["t", "w12", "s", "100", "r", "100"], &["t", "w13", "s", "0.1", "r", "0.1"], &["t", "w14", "s", "3.14159265358979", "r", "3.14159265358979"], &["t", "w15", "s", "99999999999.5", "r", "99999999999.5"], &["t", "w16", "s", "12345678901234567890", "r", "12345678901234567890"], &["t", "w17", "s", "0.30000000000000004", "r", "0.30000000000000004"]]),
        ("GROUPBY 0 REDUCE SUM 1 @n AS sum", &[&["sum", "1.12345802458e+20"]]),
        ("GROUPBY 0 REDUCE AVG 1 @n AS avg", &[&["avg", "6241433469890267136"]]),
        ("GROUPBY 0 REDUCE MIN 1 @n AS min REDUCE MAX 1 @n AS max", &[&["min", "-7.25", "max", "1e+20"]]),
        ("GROUPBY 0 REDUCE STDDEV 1 @n AS dev", &[&["dev", "2.35786754803e+19"]]),
        ("GROUPBY 0 REDUCE QUANTILE 2 @n 0.5 AS q50 REDUCE QUANTILE 2 @n 0.9 AS q90", &[&["q50", "1.20376952202", "q90", "1.23456789012e+19"]]),
        ("GROUPBY 1 @g REDUCE SUM 1 @n AS sum REDUCE AVG 1 @n AS avg REDUCE COUNT 0 AS count SORTBY 2 @g ASC", &[&["g", "a", "sum", "1.00000123557e+20", "avg", "1.11111248396e+19", "count", "9"], &["g", "b", "sum", "1.23456789012e+19", "avg", "1371742100137174016", "count", "9"]]),
        ("GROUPBY 1 @g REDUCE MIN 1 @s AS lo REDUCE MAX 1 @s AS hi REDUCE STDDEV 1 @s AS dev SORTBY 2 @g ASC", &[&["g", "a", "lo", "-7.25", "hi", "1e+20", "dev", "3.33333281852e+19"], &["g", "b", "lo", "-1e-07", "hi", "1.23456789012e+19", "dev", "4115226300411522048"]]),
        ("GROUPBY 1 @g REDUCE QUANTILE 2 @n 0.25 AS q1 REDUCE QUANTILE 2 @n 0.75 AS q3 SORTBY 2 @g ASC", &[&["g", "a", "q1", "0.1", "q3", "99999999999.5"], &["g", "b", "q1", "1.234567e-06", "q3", "3.5"]]),
        ("GROUPBY 1 @g REDUCE FIRST_VALUE 1 @n AS first REDUCE FIRST_VALUE 1 @s AS text SORTBY 2 @g ASC", &[&["g", "a", "first", "2", "text", "2"], &["g", "b", "first", "1", "text", "1"]]),
        ("GROUPBY 1 @g REDUCE SUM 1 @n AS total APPLY \"@total/7\" AS share SORTBY 2 @g ASC", &[&["g", "a", "total", "1.00000123557e+20", "share", "1.42857319367e+19"], &["g", "b", "total", "1.23456789012e+19", "share", "1763668414462081024"]]),
        ("LOAD 1 @n GROUPBY 1 @n REDUCE COUNT 0 AS count SORTBY 2 @n ASC LIMIT 0 20", &[&["n", "-7.25", "count", "1"], &["n", "-0.5", "count", "1"], &["n", "-1e-07", "count", "1"], &["n", "0", "count", "1"], &["n", "1.234567e-06", "count", "1"], &["n", "0.1", "count", "1"], &["n", "0.3", "count", "1"], &["n", "1", "count", "1"], &["n", "1.20376952202", "count", "1"], &["n", "2", "count", "1"], &["n", "3.14159265359", "count", "1"], &["n", "3.5", "count", "1"], &["n", "100", "count", "1"], &["n", "1234567.891", "count", "1"], &["n", "99999999999.5", "count", "1"], &["n", "123456789012345", "count", "1"], &["n", "1.23456789012e+19", "count", "1"], &["n", "1e+20", "count", "1"]]),
        ("ADDSCORES LOAD 1 @t SORTBY 2 @t ASC LIMIT 0 2", &[&["__score", "1.10588235506", "t", "w00"], &["__score", "1.10588235506", "t", "w01"]]),
    ];
    let mut c3 = conn();
    assert!(matches!(c3.cmd(&["HELLO", "3"]), V::Map(_)));
    for (tail, want) in cases {
        let mut args = vec!["FT.AGGREGATE", "ag247", "*"];
        let words = split_words(tail);
        args.extend(words.iter().map(String::as_str));
        for (version, c) in [(2, &mut c), (3, &mut c3)] {
            let rows = aggregate_rows(&c.cmd(&args));
            let want: Vec<Vec<String>> = want
                .iter()
                .map(|row| row.iter().map(|s| s.to_string()).collect())
                .collect();
            assert_eq!(rows, want, "RESP{version}: {tail}");
        }
    }

    // A number that is not a number (text in a TEXT field) is left as it is,
    // and a reducer with no number to work on says so as Redis does.
    let rows = aggregate_rows(&c.cmd(&[
        "FT.AGGREGATE",
        "ag247",
        "@t:w01",
        "GROUPBY",
        "0",
        "REDUCE",
        "SUM",
        "1",
        "@t",
        "AS",
        "sum",
        "REDUCE",
        "AVG",
        "1",
        "@t",
        "AS",
        "avg",
        "REDUCE",
        "MIN",
        "1",
        "@t",
        "AS",
        "min",
        "REDUCE",
        "MAX",
        "1",
        "@t",
        "AS",
        "max",
    ]));
    assert_eq!(
        rows,
        [["sum", "nan", "avg", "nan", "min", "inf", "max", "-inf"]]
    );
}

/// The words of an argument list written as one line, `"` quoting a word
/// (and `\"` a quote in it), for the cases above.
fn split_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut chars) = (false, line.chars().peekable());
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if quoted && chars.peek() == Some(&'"') => {
                word.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            other => word.push(other),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// A stored value that looks like a number a row holds (a marker byte and 16
/// hex digits), or starts with one of the markers, is text, and comes back
/// as it was stored.
#[test]
fn a_stored_value_that_looks_like_a_held_number_is_text() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "hn247",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "hn:",
            "SCHEMA",
            "t",
            "TEXT",
            "s",
            "TEXT",
        ])
        .ok()
    );
    let values = [
        "\u{2}4008000000000000",
        "\u{2}",
        "\u{1}[\"x\"]",
        "\u{3}\u{2}4008000000000000",
        "plain",
    ];
    for (i, v) in values.iter().enumerate() {
        c.cmd(&["HSET", &format!("hn:{i}"), "t", &format!("w{i}"), "s", v]);
    }
    let want: Vec<Vec<String>> = values
        .iter()
        .enumerate()
        .map(|(i, v)| vec!["t".into(), format!("w{i}"), "s".into(), (*v).into()])
        .collect();
    let rows = aggregate_rows(&c.cmd(&[
        "FT.AGGREGATE",
        "hn247",
        "*",
        "LOAD",
        "2",
        "@t",
        "@s",
        "SORTBY",
        "2",
        "@t",
        "ASC",
    ]));
    assert_eq!(rows, want);
    // Grouped (read as the documents are), and with a step that makes rows.
    for extra in [&[][..], &["APPLY", "1", "AS", "one"][..]] {
        let mut args = vec!["FT.AGGREGATE", "hn247", "*"];
        args.extend_from_slice(extra);
        args.extend_from_slice(&[
            "GROUPBY", "1", "@s", "REDUCE", "COUNT", "0", "AS", "c", "SORTBY", "2", "@s", "ASC",
        ]);
        let rows = aggregate_rows(&c.cmd(&args));
        let mut got: Vec<String> = rows.iter().map(|r| r[1].clone()).collect();
        got.sort();
        let mut sorted: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        sorted.sort();
        assert_eq!(got, sorted, "{extra:?}");
    }
}

/// `PHONETIC`: a field made with it indexes a term `<CODE` (Double Metaphone)
/// with each word of three bytes or more, and a query word on it is looked
/// for as the word, as `<CODE` and as its stem. Scores and `FT.EXPLAIN` as
/// Redis 8.10.2 gives them.
#[test]
fn phonetic_fields_match_and_score_as_redis_does() {
    let mut c = conn();
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "ph247",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "ph:",
            "SCHEMA",
            "p",
            "TEXT",
            "PHONETIC",
            "dm:en",
            "q",
            "TEXT",
            "t",
            "TEXT",
            "WEIGHT",
            "2",
        ])
        .ok()
    );
    let names = [
        "john",
        "jon",
        "jonathan",
        "smith",
        "smyth",
        "schmidt",
        "catherine",
        "katherine",
        "stephen",
        "steven",
        "philip",
        "filip",
        "knight",
        "night",
        "thomas",
        "tomas",
        "wright",
        "right",
        "mary",
        "marie",
        "meyer",
        "myers",
        "cohen",
        "cohn",
        "zhang",
        "ab",
        "app",
        "abc",
    ];
    for (i, n) in names.iter().enumerate() {
        let said = format!("the {n} says hello to {}", names[(i * 7 + 3) % names.len()]);
        c.cmd(&["HSET", &format!("ph:{i:02}"), "p", n, "q", n, "t", &said]);
    }
    for (id, p, q, t) in [
        ("90", "john smith john", "smyth", "x y"),
        ("91", "jon and mary", "jon", "plain words here"),
        ("93", "Smith Smyth Schmidt", "none", "none"),
    ] {
        c.cmd(&["HSET", &format!("ph:{id}"), "p", p, "q", q, "t", t]);
    }
    // The attribute is not in FT.INFO, as in Redis.
    let info = c.cmd(&["FT.INFO", "ph247"]);
    assert!(!format!("{info:?}").contains("PHONETIC"), "{info:?}");

    #[rustfmt::skip]
    let scores: &[ScoreCase] = &[
        ("@p:john", &[], &[("ph:90", 6.536467200173622), ("ph:00", 6.240555774592154), ("ph:91", 2.0273512572188883), ("ph:01", 1.9432925544569841)]),
        ("@q:john", &[], &[("ph:00", 4.29726322013517)]),
        ("john", &[], &[("ph:90", 6.536467200173622), ("ph:00", 6.240555774592154), ("ph:91", 2.0273512572188883), ("ph:01", 1.9432925544569841)]),
        ("@p:jon", &[], &[("ph:01", 6.240555774592154), ("ph:91", 5.612710251757983), ("ph:90", 2.84239011133434), ("ph:00", 1.9432925544569841)]),
        ("@q:jon", &[], &[("ph:01", 4.29726322013517), ("ph:91", 3.585358994539095)]),
        ("jon", &[], &[("ph:01", 6.240555774592154), ("ph:91", 5.612710251757983), ("ph:90", 2.84239011133434), ("ph:00", 1.9432925544569841)]),
        ("@p:smith", &[], &[("ph:93", 4.3493123721351035), ("ph:03", 3.8216232089343283), ("ph:90", 3.3227586606176214), ("ph:04", 1.9432925544569841)]),
        ("@q:smith", &[], &[("ph:03", 1.878330654477344)]),
        ("smith", &[], &[("ph:93", 4.3493123721351035), ("ph:03", 3.8216232089343283), ("ph:04", 3.4656469171855915), ("ph:90", 3.3227586606176214), ("ph:00", 1.5223543627286074), ("ph:08", 1.5223543627286074), ("ph:12", 1.5223543627286074), ("ph:16", 1.5223543627286074), ("ph:20", 1.5223543627286074), ("ph:24", 1.5223543627286074)]),
        ("@p:smyth", &[], &[("ph:04", 5.673408936716044), ("ph:93", 5.6540245654499675), ("ph:90", 2.1190107956729483), ("ph:03", 1.9432925544569841)]),
        ("@q:smyth", &[], &[("ph:04", 3.7301163822590597), ("ph:90", 2.390484135706603)]),
        ("smyth", &[], &[("ph:04", 5.673408936716044), ("ph:93", 5.6540245654499675), ("ph:90", 4.509494931379551), ("ph:03", 1.9432925544569841)]),
        ("@p:schmidt", &[], &[("ph:05", 6.822839309675367), ("ph:93", 6.055443280589705)]),
        ("@q:schmidt", &[], &[("ph:05", 4.29726322013517)]),
        ("schmidt", &[], &[("ph:05", 6.822839309675367), ("ph:93", 6.055443280589705)]),
        ("@p:katherine", &[], &[("ph:07", 12.469178010732534), ("ph:06", 2.5255760895401975)]),
        ("@q:katherine", &[], &[("ph:07", 9.943601921192336)]),
        ("katherine", &[], &[("ph:07", 12.469178010732534), ("ph:06", 2.5255760895401975)]),
        ("@p:stefan", &[], &[("ph:08", 2.5255760895401975), ("ph:09", 2.5255760895401975)]),
        ("@q:stefan", &[], &[]),
        ("stefan", &[], &[("ph:08", 2.5255760895401975), ("ph:09", 2.5255760895401975)]),
        ("@p:philip", &[], &[("ph:10", 4.760082592257698), ("ph:11", 2.5255760895401975)]),
        ("@q:philip", &[], &[("ph:10", 2.2345065027175006)]),
        ("philip", &[], &[("ph:10", 4.760082592257698), ("ph:11", 2.5255760895401975), ("ph:01", 1.8110286997919303), ("ph:05", 1.8110286997919303), ("ph:09", 1.8110286997919303), ("ph:13", 1.8110286997919303), ("ph:17", 1.8110286997919303), ("ph:21", 1.8110286997919303), ("ph:25", 1.8110286997919303)]),
        ("@p:night", &[], &[("ph:13", 7.68387063913724), ("ph:12", 2.5255760895401975)]),
        ("@q:night", &[], &[("ph:13", 5.158294549597042)]),
        ("night", &[], &[("ph:13", 7.68387063913724), ("ph:12", 2.5255760895401975)]),
        ("@p:thomas", &[], &[("ph:14", 12.469178010732534), ("ph:15", 2.5255760895401975)]),
        ("@q:thomas", &[], &[("ph:14", 9.943601921192336)]),
        ("thomas", &[], &[("ph:14", 12.469178010732534), ("ph:15", 2.5255760895401975)]),
        ("@p:mary", &[], &[("ph:18", 9.700954022367096), ("ph:91", 6.949254994996408), ("ph:19", 5.403690802231926), ("ph:20", 1.9432925544569841)]),
        ("@q:mary", &[], &[("ph:18", 7.757661467910112), ("ph:19", 3.4603982477749424)]),
        ("mary", &[], &[("ph:18", 9.700954022367096), ("ph:91", 6.949254994996408), ("ph:19", 5.403690802231926), ("ph:20", 1.9432925544569841)]),
        ("@p:meyer", &[], &[("ph:20", 7.101587104054026), ("ph:91", 2.0273512572188883), ("ph:18", 1.9432925544569841), ("ph:19", 1.9432925544569841)]),
        ("@q:meyer", &[], &[("ph:20", 5.158294549597042)]),
        ("meyer", &[], &[("ph:20", 7.101587104054026), ("ph:91", 2.0273512572188883), ("ph:18", 1.9432925544569841), ("ph:19", 1.9432925544569841)]),
        ("@p:cohen", &[], &[("ph:22", 8.189913677842585)]),
        ("@q:cohen", &[], &[("ph:22", 5.158294549597042)]),
        ("cohen", &[], &[("ph:22", 8.189913677842585)]),
        ("@p:zhang", &[], &[("ph:24", 5.266125630963042)]),
        ("@q:zhang", &[], &[("ph:24", 2.2345065027175006)]),
        ("zhang", &[], &[("ph:24", 5.266125630963042), ("ph:03", 1.8110286997919303), ("ph:07", 1.8110286997919303), ("ph:11", 1.8110286997919303), ("ph:15", 1.8110286997919303), ("ph:19", 1.8110286997919303), ("ph:23", 1.8110286997919303), ("ph:27", 1.8110286997919303)]),
        ("@p:ab", &[], &[("ph:25", 5.158294549597042), ("ph:26", 3.031619128245542)]),
        ("@q:ab", &[], &[("ph:25", 5.158294549597042)]),
        ("ab", &[], &[("ph:25", 5.158294549597042), ("ph:26", 3.031619128245542)]),
        ("@p:app", &[], &[("ph:26", 8.189913677842585)]),
        ("@q:app", &[], &[("ph:26", 5.158294549597042)]),
        ("app", &[], &[("ph:26", 8.189913677842585)]),
        ("@p:abc", &[], &[("ph:27", 8.189913677842585)]),
        ("@q:abc", &[], &[("ph:27", 5.158294549597042)]),
        ("abc", &[], &[("ph:27", 8.189913677842585)]),
        ("@p:jonathan", &[], &[("ph:02", 8.189913677842585)]),
        ("@q:jonathan", &[], &[("ph:02", 5.158294549597042)]),
        ("jonathan", &[], &[("ph:02", 8.189913677842585)]),
        ("@p:(john smith)", &[], &[("ph:90", 9.859225860791243)]),
        ("@p:(john smith)", &["SCORER", "TFIDF"], &[("ph:90", 9.5)]),
        ("@p:(john smith)", &["SCORER", "BM25"], &[("ph:90", 2.3237991235847537)]),
        ("@p:(john smith)", &["SCORER", "DISMAX"], &[("ph:90", 3.0)]),
        ("@p:(john smith)", &["SCORER", "TFIDF.DOCNORM"], &[("ph:90", 2.375)]),
        ("@p:(john smith)", &["SCORER", "BM25STD.TANH"], &[("ph:90", 0.9856451733969455)]),
        ("@p:(jon | smyth)", &[], &[("ph:01", 6.240555774592154), ("ph:04", 5.673408936716044), ("ph:93", 5.6540245654499675), ("ph:91", 5.612710251757983), ("ph:90", 4.961400907007288), ("ph:00", 1.9432925544569841), ("ph:03", 1.9432925544569841)]),
        ("@p:(jon | smyth)", &["SCORER", "TFIDF"], &[("ph:91", 5.5), ("ph:01", 4.75), ("ph:90", 4.5), ("ph:04", 3.75), ("ph:93", 3.0), ("ph:00", 0.75), ("ph:03", 0.75)]),
        ("@p:(jon | smyth)", &["SCORER", "BM25"], &[("ph:01", 1.930877990087295), ("ph:04", 1.5486338564371072), ("ph:91", 1.3470233780239806), ("ph:90", 1.1107428973896212), ("ph:93", 1.1107428973896212), ("ph:00", 0.40190145548654344), ("ph:03", 0.40190145548654344)]),
        ("@p:(jon | smyth)", &["SCORER", "DISMAX"], &[("ph:01", 4.0), ("ph:04", 4.0), ("ph:90", 2.0), ("ph:91", 2.0), ("ph:93", 2.0), ("ph:00", 1.0), ("ph:03", 1.0)]),
        ("@p:(jon | smyth)", &["SCORER", "TFIDF.DOCNORM"], &[("ph:01", 1.9), ("ph:04", 1.5), ("ph:93", 1.5), ("ph:91", 1.2222222222222223), ("ph:90", 1.125), ("ph:00", 0.3), ("ph:03", 0.3)]),
        ("@p:(jon | smyth)", &["SCORER", "BM25STD.TANH"], &[("ph:01", 0.915442963072744), ("ph:04", 0.8892546735121925), ("ph:93", 0.8882363639451106), ("ph:91", 0.8860365571129476), ("ph:90", 0.8455554525180802), ("ph:00", 0.4508950282438057), ("ph:03", 0.4508950282438057)]),
        ("@p:john @q:jon", &[], &[("ph:01", 6.240555774592154), ("ph:91", 5.612710251757983)]),
        ("@p:john @q:jon", &["SCORER", "TFIDF"], &[("ph:91", 5.5), ("ph:01", 4.75)]),
        ("@p:john @q:jon", &["SCORER", "BM25"], &[("ph:01", 1.930877990087295), ("ph:91", 1.3470233780239806)]),
        ("@p:john @q:jon", &["SCORER", "DISMAX"], &[("ph:01", 5.0), ("ph:91", 3.0)]),
        ("@p:john @q:jon", &["SCORER", "TFIDF.DOCNORM"], &[("ph:01", 1.9), ("ph:91", 1.2222222222222223)]),
        ("@p:john @q:jon", &["SCORER", "BM25STD.TANH"], &[("ph:01", 0.915442963072744), ("ph:91", 0.8860365571129476)]),
        ("@p:(smith) @q:smyth", &[], &[("ph:90", 5.7132427963242245), ("ph:04", 5.673408936716044)]),
        ("@p:(smith) @q:smyth", &["SCORER", "TFIDF"], &[("ph:04", 3.75), ("ph:90", 2.0)]),
        ("@p:(smith) @q:smyth", &["SCORER", "BM25"], &[("ph:04", 1.5486338564371072), ("ph:90", 0.5358686073153913)]),
        ("@p:(smith) @q:smyth", &["SCORER", "DISMAX"], &[("ph:04", 5.0), ("ph:90", 2.0)]),
        ("@p:(smith) @q:smyth", &["SCORER", "TFIDF.DOCNORM"], &[("ph:04", 1.5), ("ph:90", 0.5)]),
        ("@p:(smith) @q:smyth", &["SCORER", "BM25STD.TANH"], &[("ph:90", 0.8913198875386024), ("ph:04", 0.8892546735121925)]),
        ("@p:\"john smith\"", &[], &[("ph:90", 4.897824953783956)]),
        ("@p:\"john smith\"", &["SCORER", "TFIDF"], &[("ph:90", 5.0)]),
        ("@p:\"john smith\"", &["SCORER", "BM25"], &[("ph:90", 1.2130562261951328)]),
        ("@p:\"john smith\"", &["SCORER", "DISMAX"], &[("ph:90", 3.0)]),
        ("@p:\"john smith\"", &["SCORER", "TFIDF.DOCNORM"], &[("ph:90", 1.25)]),
        ("@p:\"john smith\"", &["SCORER", "BM25STD.TANH"], &[("ph:90", 0.8409637719431037)]),
        ("@p:john*", &[], &[("ph:00", 4.29726322013517), ("ph:90", 3.694077088839282)]),
        ("@p:john*", &["SCORER", "TFIDF"], &[("ph:00", 4.0), ("ph:90", 4.0)]),
        ("@p:john*", &["SCORER", "BM25"], &[("ph:00", 1.5289765346007516), ("ph:90", 0.9451219225374371)]),
        ("@p:john*", &["SCORER", "DISMAX"], &[("ph:00", 4.0), ("ph:90", 2.0)]),
        ("@p:john*", &["SCORER", "TFIDF.DOCNORM"], &[("ph:00", 1.6), ("ph:90", 1.0)]),
        ("@p:john*", &["SCORER", "BM25STD.TANH"], &[("ph:00", 0.7910816735302957), ("ph:90", 0.7275580381760854)]),
        ("@p:john=>{$phonetic:false}", &[], &[("ph:00", 4.29726322013517), ("ph:90", 3.694077088839282)]),
        ("@p:john=>{$phonetic:false}", &["SCORER", "TFIDF"], &[("ph:00", 4.0), ("ph:90", 4.0)]),
        ("@p:john=>{$phonetic:false}", &["SCORER", "BM25"], &[("ph:00", 1.5289765346007516), ("ph:90", 0.9451219225374371)]),
        ("@p:john=>{$phonetic:false}", &["SCORER", "DISMAX"], &[("ph:00", 4.0), ("ph:90", 2.0)]),
        ("@p:john=>{$phonetic:false}", &["SCORER", "TFIDF.DOCNORM"], &[("ph:00", 1.6), ("ph:90", 1.0)]),
        ("@p:john=>{$phonetic:false}", &["SCORER", "BM25STD.TANH"], &[("ph:00", 0.7910816735302957), ("ph:90", 0.7275580381760854)]),
        ("@p:john", &[], &[("ph:90", 6.536467200173622), ("ph:00", 6.240555774592154), ("ph:91", 2.0273512572188883), ("ph:01", 1.9432925544569841)]),
        ("@p:john", &["SCORER", "TFIDF"], &[("ph:90", 7.0), ("ph:00", 4.75), ("ph:91", 1.5), ("ph:01", 0.75)]),
        ("@p:john", &["SCORER", "BM25"], &[("ph:00", 1.930877990087295), ("ph:90", 1.6539633644405147), ("ph:01", 0.40190145548654344), ("ph:91", 0.40190145548654344)]),
        ("@p:john", &["SCORER", "DISMAX"], &[("ph:00", 4.0), ("ph:90", 2.0), ("ph:01", 1.0), ("ph:91", 1.0)]),
        ("@p:john", &["SCORER", "TFIDF.DOCNORM"], &[("ph:00", 1.9), ("ph:90", 1.75), ("ph:91", 0.3333333333333333), ("ph:01", 0.3)]),
        ("@p:john", &["SCORER", "BM25STD.TANH"], &[("ph:90", 0.9266456247720228), ("ph:00", 0.915442963072744), ("ph:91", 0.4674777185891131), ("ph:01", 0.4508950282438057)]),
        ("@p:john", &["VERBATIM"], &[("ph:00", 4.29726322013517), ("ph:90", 3.694077088839282)]),
    ];
    for (query, extra, want) in scores {
        assert_scores_in(&mut c, "ph247", query, 2, extra, want);
    }
    #[rustfmt::skip]
    let plans: &[(&str, &str)] = &[
        ("@p:john", "@p:UNION {\n  @p:john\n  @p:<JN(expanded)\n  @p:+john(expanded)\n}\n"),
        ("@q:john", "@q:UNION {\n  @q:john\n  @q:+john(expanded)\n}\n"),
        ("john | mary", "UNION {\n  UNION {\n    john\n    <JN(expanded)\n    +john(expanded)\n  }\n  UNION {\n    mary\n    <MR(expanded)\n    +mari(expanded)\n    mari(expanded)\n  }\n}\n"),
        ("@p:john=>{$phonetic:false}", "@p:UNION {\n  @p:john\n  @p:+john(expanded)\n}\n"),
        ("ab", "UNION {\n  ab\n  <AP(expanded)\n  +ab(expanded)\n}\n"),
        ("x", "UNION {\n  x\n  <S(expanded)\n  +x(expanded)\n}\n"),
    ];
    for (query, want) in plans {
        assert_eq!(c.cmd(&["FT.EXPLAIN", "ph247", query]).s(), *want, "{query}");
    }

    // A document written again, or deleted, is in the index as it is now.
    c.cmd(&["HSET", "ph:00", "p", "zzz yyy"]);
    c.cmd(&["DEL", "ph:90"]);
    let ids = |c: &mut Conn, q: &str| {
        c.cmd(&["FT.SEARCH", "ph247", q, "NOCONTENT", "DIALECT", "2"])
            .id_set()
    };
    assert_eq!(ids(&mut c, "@p:john"), ["ph:01", "ph:91"]);
    assert_eq!(ids(&mut c, "@p:zzz"), ["ph:00"]);
    // The shortest word given a code is `MIN_PHONETIC_TERM_LEN` bytes (3).
    c.cmd(&["HSET", "ph:94", "p", "ab", "q", "zz"]);
    assert_eq!(ids(&mut c, "@p:app"), ["ph:26"]);
}

// `search-flat-int8` is one switch for every server in this process: this keeps the int8 tests
// apart, and other tests' FLAT indexes of 256+ dimensions may get a `flat_int8_indexes` entry.
static FLAT_INT8: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn flat_int8_skipped(c: &mut Conn, index: &str) -> Option<u64> {
    let info = c.cmd(&["FT.INFO", index]);
    match info
        .arr()
        .chunks(2)
        .find(|p| matches!(&p[0], V::Str(k) if k == "flat_int8_indexes"))
        .map(|p| p[1].clone())
    {
        Some(V::Arr(copies)) => copies[0].get("skipped").s().parse().ok(),
        _ => None,
    }
}

#[test]
fn the_flat_int8_pass_gives_the_same_replies() {
    let _one = FLAT_INT8.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = own_conn();
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "i8",
            "PREFIX",
            "1",
            "i8:",
            "SCHEMA",
            "c",
            "TAG",
            "v",
            "VECTOR",
            "FLAT",
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "300",
            "DISTANCE_METRIC",
            "COSINE",
        ])
        .ok()
    );
    let mut seed = 0x1033u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let centers: Vec<Vec<f32>> = (0..6)
        .map(|_| {
            (0..300)
                .map(|_| (next() % 2001) as f32 / 1000.0 - 1.0)
                .collect()
        })
        .collect();
    let mut near = move |i: usize| -> Vec<f32> {
        centers[i % 6]
            .iter()
            .map(|x| x + ((next() % 2001) as f32 - 1000.0) / 5000.0)
            .collect()
    };
    for i in 0..3_000 {
        let tag = if i % 3 == 0 { "red" } else { "blue" };
        hset_vector(&mut c, &format!("i8:{i}"), &[("c", tag)], "v", &near(i));
    }
    let queries: Vec<Vec<f32>> = (0..12).map(&mut near).collect();
    let run = |c: &mut Conn| -> Vec<V> {
        let mut out = Vec::new();
        for q in &queries {
            for query in [
                "*=>[KNN 10 @v $q]",
                "*=>[KNN 100 @v $q]",
                "(@c:{blue})=>[KNN 10 @v $q]",
            ] {
                out.push(search_with_vector(c, "i8", query, q, &["NOCONTENT"]));
            }
        }
        out
    };
    let exact = run(&mut c);
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "yes"]).ok());
    let until = Instant::now() + Duration::from_secs(30);
    let skipped = loop {
        let with_pass = run(&mut c);
        assert_eq!(with_pass, exact);
        let info = c.cmd(&["FT.INFO", "i8"]);
        if let Some(V::Arr(copies)) = info
            .arr()
            .chunks(2)
            .find(|p| matches!(&p[0], V::Str(k) if k == "flat_int8_indexes"))
            .map(|p| p[1].clone())
        {
            let skipped: u64 = copies[0].get("skipped").s().parse().unwrap();
            if skipped > 0 {
                break skipped;
            }
        }
        assert!(Instant::now() < until, "the pass never skipped: {info:?}");
        thread::sleep(Duration::from_millis(50));
    };
    assert!(skipped > 0);
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "search-flat-int8"]).arr()[1].s(),
        "yes"
    );
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
    assert_eq!(run(&mut c), exact);
}

#[test]
fn the_flat_int8_pass_keeps_the_order_of_exact_duplicates() {
    let _one = FLAT_INT8.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = own_conn();
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
    let mut seed = 0x1033_d0d0u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let distinct: Vec<Vec<f32>> = (0..40)
        .map(|_| {
            (0..256)
                .map(|_| (next() % 2001) as f32 / 1000.0 - 1.0)
                .collect()
        })
        .collect();
    let mut order: Vec<usize> = (0..2_000).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    let metrics = ["L2", "IP", "COSINE"];
    for metric in metrics {
        let index = format!("dup{metric}");
        assert!(
            c.cmd(&[
                "FT.CREATE",
                &index,
                "PREFIX",
                "1",
                &format!("{index}:"),
                "SCHEMA",
                "v",
                "VECTOR",
                "FLAT",
                "6",
                "TYPE",
                "FLOAT32",
                "DIM",
                "256",
                "DISTANCE_METRIC",
                metric,
            ])
            .ok()
        );
        for &i in &order {
            hset_vector(&mut c, &format!("{index}:{i}"), &[], "v", &distinct[i % 40]);
        }
    }
    let run = |c: &mut Conn| -> Vec<V> {
        let mut out = Vec::new();
        for metric in metrics {
            for q in distinct.iter().take(4) {
                for k in [1, 10, 100] {
                    out.push(search_with_vector(
                        c,
                        &format!("dup{metric}"),
                        &format!("*=>[KNN {k} @v $q]"),
                        q,
                        &["NOCONTENT", "LIMIT", "0", "100"],
                    ));
                }
            }
        }
        out
    };
    let exact = run(&mut c);
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "yes"]).ok());
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        assert_eq!(run(&mut c), exact);
        if metrics
            .iter()
            .all(|m| flat_int8_skipped(&mut c, &format!("dup{m}")).is_some_and(|s| s > 0))
        {
            break;
        }
        assert!(Instant::now() < until, "the pass never skipped");
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(run(&mut c), exact);
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
}

#[test]
fn drops_flushes_and_switching_right_after_the_flat_int8_build_is_set_off() {
    let _one = FLAT_INT8.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = own_conn();
    let mut seed = 0x1033_f1f1u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut vectors = |n: usize| -> Vec<Vec<f32>> {
        (0..n)
            .map(|_| {
                (0..512)
                    .map(|_| (next() % 2001) as f32 / 1000.0 - 1.0)
                    .collect()
            })
            .collect()
    };
    let create = |c: &mut Conn| {
        let _ = c.cmd(&["FT.DROPINDEX", "busy"]);
        assert!(
            c.cmd(&[
                "FT.CREATE",
                "busy",
                "PREFIX",
                "1",
                "busy:",
                "SCHEMA",
                "v",
                "VECTOR",
                "FLAT",
                "6",
                "TYPE",
                "FLOAT32",
                "DIM",
                "512",
                "DISTANCE_METRIC",
                "L2",
            ])
            .ok()
        );
    };
    let data = vectors(6_000);
    let queries = vectors(4);
    let load = |c: &mut Conn| {
        for (i, v) in data.iter().enumerate() {
            hset_vector(c, &format!("busy:{i}"), &[], "v", v);
        }
    };
    let search = |c: &mut Conn| -> Vec<V> {
        queries
            .iter()
            .map(|q| search_with_vector(c, "busy", "*=>[KNN 10 @v $q]", q, &["NOCONTENT"]))
            .collect()
    };
    for step in 0..3 {
        assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
        create(&mut c);
        load(&mut c);
        assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "yes"]).ok());
        let _ = search(&mut c);
        match step {
            0 => assert!(c.cmd(&["FT.DROPINDEX", "busy", "DD"]).ok()),
            1 => assert!(c.cmd(&["FLUSHALL"]).ok()),
            _ => {
                for on in ["no", "yes", "no", "yes"] {
                    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", on]).ok());
                }
                assert!(c.cmd(&["FT.DROPINDEX", "busy", "DD"]).ok());
            }
        }
        assert_eq!(c.cmd(&["DBSIZE"]), V::Int(0));
    }
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
    create(&mut c);
    load(&mut c);
    let exact = search(&mut c);
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "yes"]).ok());
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        assert_eq!(search(&mut c), exact);
        if flat_int8_skipped(&mut c, "busy").is_some_and(|s| s > 0) {
            break;
        }
        assert!(Instant::now() < until, "the pass never skipped");
        thread::sleep(Duration::from_millis(50));
    }
    assert!(c.cmd(&["CONFIG", "SET", "search-flat-int8", "no"]).ok());
    assert_eq!(search(&mut c), exact);
}

#[test]
fn ft_create_filter_hash_and_json_and_vector_only() {
    let mut c = own_conn();

    // Validation errors (strict expression parsing)
    assert!(matches!(
        c.cmd(&["FT.CREATE", "f_bad1", "ON", "HASH", "FILTER"]),
        V::Err(_)
    ));
    for bad_expr in [
        "   ",
        "@status = \"x\"",
        "@a == 1 2",
        "@a ==",
        "(@a == 1",
        "@a == 1)",
    ] {
        let reply = c.cmd(&[
            "FT.CREATE",
            "f_bad2",
            "ON",
            "HASH",
            "FILTER",
            bad_expr,
            "SCHEMA",
            "title",
            "TEXT",
        ]);
        assert_eq!(
            reply,
            V::Err("Invalid filter expression".into()),
            "expr={bad_expr}"
        );
    }

    // Pre-existing hashes: only matching documents should be backfilled.
    assert_eq!(
        c.cmd(&[
            "HSET",
            "flt_doc:1",
            "title",
            "rust guide",
            "status",
            "published",
            "views",
            "100"
        ]),
        V::Int(3)
    );
    assert_eq!(
        c.cmd(&[
            "HSET",
            "flt_doc:2",
            "title",
            "rust draft",
            "status",
            "draft",
            "views",
            "200"
        ]),
        V::Int(3)
    );
    assert_eq!(
        c.cmd(&[
            "HSET",
            "flt_doc:3",
            "title",
            "rust low",
            "status",
            "published",
            "views",
            "5"
        ]),
        V::Int(3)
    );

    assert!(
        c.cmd(&[
            "FT.CREATE",
            "idx_flt_hash",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "flt_doc:",
            "FILTER",
            "@status == \"published\" && @views >= 50",
            "SCHEMA",
            "title",
            "TEXT",
            "views",
            "NUMERIC",
        ])
        .ok()
    );

    // FT.INFO reports num_docs = 1 and index_definition.filter
    let info = c.cmd(&["FT.INFO", "idx_flt_hash"]);
    let info_text = format!("{info:?}");
    assert!(
        info_text.contains("filter"),
        "FT.INFO missing filter: {info_text}"
    );
    assert!(
        info_text.contains("@status == \\\"published\\\" && @views >= 50")
            || info_text.contains("@status == \"published\" && @views >= 50"),
        "FT.INFO missing filter expr: {info_text}"
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_doc:1".into())])
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "@title:rust", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_doc:1".into())])
    );

    // Partial HSET makes flt_doc:2 match -> enters index
    assert_eq!(
        c.cmd(&["HSET", "flt_doc:2", "status", "published"]),
        V::Int(0)
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"])
            .arr()[0],
        V::Int(2)
    );

    // Partial HSET makes flt_doc:1 stop matching -> leaves index
    assert_eq!(c.cmd(&["HSET", "flt_doc:1", "views", "10"]), V::Int(0));
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_doc:2".into())])
    );

    // ON JSON with alias and schema TAG boolean
    assert!(
        c.cmd(&[
            "JSON.SET",
            "flt_j:1",
            "$",
            r#"{"price": 25, "active": true}"#
        ])
        .ok()
    );
    assert!(
        c.cmd(&[
            "JSON.SET",
            "flt_j:2",
            "$",
            r#"{"price": 5, "active": true}"#
        ])
        .ok()
    );
    assert!(
        c.cmd(&[
            "JSON.SET",
            "flt_j:3",
            "$",
            r#"{"price": 30, "active": false}"#
        ])
        .ok()
    );
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "idx_flt_json",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "flt_j:",
            "FILTER",
            "@price > 10 && @active == 1",
            "SCHEMA",
            "$.price",
            "AS",
            "price",
            "NUMERIC",
            "$.active",
            "AS",
            "active",
            "TAG",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_json", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_j:1".into())])
    );
    // JSON document leaves the index when updated so it no longer matches.
    assert!(c.cmd(&["JSON.SET", "flt_j:1", "$.active", "false"]).ok());
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_json", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );

    // VECTOR-only index (no postings -> exercises scan_docs fallback)
    hset_vector(&mut c, "flt_v:1", &[("keep", "1")], "vec", &[1.0, 0.0]);
    hset_vector(&mut c, "flt_v:2", &[("keep", "0")], "vec", &[0.9, 0.1]);
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "idx_flt_vec",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "flt_v:",
            "FILTER",
            "@keep == 1",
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
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_vec", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_v:1".into())])
    );
    let agg = c.cmd(&["FT.AGGREGATE", "idx_flt_vec", "*"]);
    assert_eq!(agg.arr()[0], V::Int(1));

    // Missing field and non-numeric value in numeric comparison
    assert_eq!(
        c.cmd(&[
            "HSET",
            "flt_doc:4",
            "title",
            "no views",
            "status",
            "published"
        ]),
        V::Int(2)
    );
    assert_eq!(
        c.cmd(&[
            "HSET",
            "flt_doc:5",
            "title",
            "bad views",
            "status",
            "published",
            "views",
            "notanumber"
        ]),
        V::Int(3)
    );
    // Neither missing nor non-numeric matches @views >= 50 (0 >= 50 is false)
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_doc:2".into())])
    );

    // RENAME and COPY keep/remove based on filter
    assert!(c.cmd(&["RENAME", "flt_doc:2", "flt_doc:2_renamed"]).ok());
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_doc:2_renamed".into())])
    );
    assert_eq!(
        c.cmd(&["COPY", "flt_doc:2_renamed", "flt_doc:2_copy"]),
        V::Int(1)
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"])
            .arr()[0],
        V::Int(2)
    );

    // FT.ALTER respects the index filter (TAG + NUMERIC + VECTOR)
    assert!(
        c.cmd(&["FT.ALTER", "idx_flt_hash", "SCHEMA", "ADD", "extra", "TAG"])
            .ok()
    );
    assert!(
        c.cmd(&[
            "FT.ALTER",
            "idx_flt_hash",
            "SCHEMA",
            "ADD",
            "score",
            "NUMERIC"
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_hash", "*", "NOCONTENT"])
            .arr()[0],
        V::Int(2)
    );

    // FT.ALTER ... SCHEMA ADD <field> VECTOR respects FILTER
    hset_vector(&mut c, "flt_av:1", &[("keep", "1")], "v", &[1.0, 0.0]);
    hset_vector(&mut c, "flt_av:2", &[("keep", "0")], "v", &[0.9, 0.1]);
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "idx_flt_alter_vec",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "flt_av:",
            "FILTER",
            "@keep == 1",
            "SCHEMA",
            "keep",
            "NUMERIC",
        ])
        .ok()
    );
    assert!(
        c.cmd(&[
            "FT.ALTER",
            "idx_flt_alter_vec",
            "SCHEMA",
            "ADD",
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
        ])
        .ok()
    );
    assert_eq!(
        search_with_vector(
            &mut c,
            "idx_flt_alter_vec",
            "*=>[KNN 5 @v $q]",
            &[1.0, 0.0],
            &["NOCONTENT"],
        ),
        V::Arr(vec![V::Int(1), V::Str("flt_av:1".into())])
    );
    // Document stops matching -> leaves KNN results too
    assert_eq!(c.cmd(&["HSET", "flt_av:1", "keep", "0"]), V::Int(0));
    assert_eq!(
        search_with_vector(
            &mut c,
            "idx_flt_alter_vec",
            "*=>[KNN 5 @v $q]",
            &[1.0, 0.0],
            &["NOCONTENT"],
        ),
        V::Arr(vec![V::Int(0)])
    );

    // HDEL, HINCRBY, and HEXPIRE moving a document in and out
    assert_eq!(
        c.cmd(&["HSET", "flt_mut:1", "n", "10", "tag", "ok"]),
        V::Int(2)
    );
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "idx_flt_mut",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "flt_mut:",
            "FILTER",
            "@n >= 15 && @tag == \"ok\"",
            "SCHEMA",
            "n",
            "NUMERIC",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_mut", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );
    // HINCRBY pushes n to 15 -> enters index
    assert_eq!(c.cmd(&["HINCRBY", "flt_mut:1", "n", "5"]), V::Int(15));
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_mut", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("flt_mut:1".into())])
    );
    // HDEL removes tag -> leaves index
    assert_eq!(c.cmd(&["HDEL", "flt_mut:1", "tag"]), V::Int(1));
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_mut", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );
    // Re-add tag with short HEXPIRE -> enters then expires out
    assert_eq!(c.cmd(&["HSET", "flt_mut:1", "tag", "ok"]), V::Int(1));
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_mut", "*", "NOCONTENT"]).arr()[0],
        V::Int(1)
    );
    assert_eq!(
        c.cmd(&["HEXPIRE", "flt_mut:1", "1", "FIELDS", "1", "tag"]),
        V::Arr(vec![V::Int(1)])
    );
    thread::sleep(Duration::from_millis(1200));
    assert_eq!(
        c.cmd(&["FT.SEARCH", "idx_flt_mut", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );

    // RESP3 FT.INFO: check exact values for index_definition.filter and num_docs
    assert!(matches!(c.cmd(&["HELLO", "3"]), V::Map(_)));
    let info3 = c.cmd(&["FT.INFO", "idx_flt_hash"]);
    let V::Map(entries) = info3 else {
        panic!("expected RESP3 map, got {info3:?}");
    };
    fn find_key<'a>(map: &'a [(V, V)], k: &str) -> Option<&'a V> {
        map.iter()
            .find(|(key, _)| matches!(key, V::Str(s) if s == k))
            .map(|(_, v)| v)
    }
    assert_eq!(find_key(&entries, "num_docs"), Some(&V::Int(2)));
    let Some(V::Map(def_map)) = find_key(&entries, "index_definition") else {
        panic!("missing index_definition map");
    };
    assert_eq!(
        find_key(def_map, "filter"),
        Some(&V::Str("@status == \"published\" && @views >= 50".into()))
    );
    assert!(matches!(c.cmd(&["HELLO", "2"]), V::Arr(_)));
}

#[test]
fn ft_create_filter_redis_8_10_3_edge_cases() {
    let mut c = own_conn();

    assert_eq!(
        c.cmd(&[
            "HSET",
            "r8:1",
            "status",
            "published",
            "views",
            "100",
            "title",
            "a"
        ]),
        V::Int(3)
    );
    assert!(
        c.cmd(&["JSON.SET", "rj:1", "$", r#"{"active": true, "n": 5}"#])
            .ok()
    );

    let check_hash = |c: &mut Conn, idx: &str, filter: &str, expected: &[&str]| {
        assert!(
            c.cmd(&[
                "FT.CREATE",
                idx,
                "ON",
                "HASH",
                "PREFIX",
                "1",
                "r8:",
                "FILTER",
                filter,
                "SCHEMA",
                "title",
                "TEXT",
            ])
            .ok(),
            "create {idx}"
        );
        let res = c.cmd(&["FT.SEARCH", idx, "*", "NOCONTENT"]);
        let mut want = vec![V::Int(expected.len() as i64)];
        want.extend(expected.iter().map(|k| V::Str((*k).into())));
        assert_eq!(res, V::Arr(want), "filter={filter}");
    };

    // 1. @x != 1 when no document has x -> 0 documents; exists / !exists still work.
    check_hash(&mut c, "r8_ne_missing", "@x != 1", &[]);
    check_hash(&mut c, "r8_exists_missing", "exists(@x)", &[]);
    check_hash(&mut c, "r8_not_exists_missing", "!exists(@x)", &["r8:1"]);

    // 2. @status <= 50 when status holds text -> 0 documents
    check_hash(&mut c, "r8_text_le_num", "@status <= 50", &[]);

    // 3. @views > "abc" -> 0 documents
    check_hash(&mut c, "r8_num_gt_text", "@views > \"abc\"", &[]);

    // 8. @__key == "r8:1" -> r8:1
    check_hash(&mut c, "r8_key", "@__key == \"r8:1\"", &["r8:1"]);

    // 4. JSON, @active == 1, active not in the schema -> 0
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "rj_no_schema",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "rj:",
            "FILTER",
            "@active == 1",
            "SCHEMA",
            "$.n",
            "AS",
            "n",
            "NUMERIC",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "rj_no_schema", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );

    // 5. JSON, @active == 1, $.active AS active TAG -> rj:1
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "rj_tag_one",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "rj:",
            "FILTER",
            "@active == 1",
            "SCHEMA",
            "$.active",
            "AS",
            "active",
            "TAG",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "rj_tag_one", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(1), V::Str("rj:1".into())])
    );

    // 6. JSON, @active == "true", active as TAG -> 0
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "rj_tag_true_str",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "rj:",
            "FILTER",
            "@active == \"true\"",
            "SCHEMA",
            "$.active",
            "AS",
            "active",
            "TAG",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "rj_tag_true_str", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );

    // 7. JSON, @n > 2, n not in the schema -> 0
    assert!(
        c.cmd(&[
            "FT.CREATE",
            "rj_n_no_schema",
            "ON",
            "JSON",
            "PREFIX",
            "1",
            "rj:",
            "FILTER",
            "@n > 2",
            "SCHEMA",
            "$.active",
            "AS",
            "active",
            "TAG",
        ])
        .ok()
    );
    assert_eq!(
        c.cmd(&["FT.SEARCH", "rj_n_no_schema", "*", "NOCONTENT"]),
        V::Arr(vec![V::Int(0)])
    );
}

// ── The distance a VECTOR_RANGE clause yields, in FT.AGGREGATE ───────────────
//
// `$YIELD_DISTANCE_AS` names a number each row holds for the steps after
// the query, as RedisVL's SemanticRouter reads it: the replies are Redis
// 8.10.2's for the same commands.

/// Three routes' references: `greeting` at distance 0 and 0.292893230915
/// (cosine, from the query `[1, 0]`), `farewell` at 1.
fn route_index(c: &mut Conn, index: &str, prefix: &str) {
    let reply = c.cmd(&[
        "FT.CREATE",
        index,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        prefix,
        "SCHEMA",
        "route_name",
        "TAG",
        "vector",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "2",
        "DISTANCE_METRIC",
        "COSINE",
    ]);
    assert!(reply.ok(), "{reply:?}");
    for (id, route, v) in [
        ("1", "greeting", [1.0f32, 0.0]),
        ("2", "greeting", [1.0, 1.0]),
        ("3", "farewell", [0.0, 1.0]),
    ] {
        hset_vector(
            c,
            &format!("{prefix}{id}"),
            &[("route_name", route)],
            "vector",
            &v,
        );
    }
}

/// FT.AGGREGATE over `route_index` with the range clause RedisVL sends,
/// then `steps`: each row as its fields, by their names.
fn aggregate_routes(c: &mut Conn, index: &str, steps: &[&str]) -> Vec<Vec<(String, V)>> {
    aggregate_routes_by(
        c,
        index,
        "@vector:[VECTOR_RANGE $distance_threshold $vector]=>{$YIELD_DISTANCE_AS: vector_distance}",
        steps,
    )
}

/// FT.AGGREGATE over `route_index` with `query`, its `$vector` `[1, 0]`.
fn aggregate_routes_by(
    c: &mut Conn,
    index: &str,
    query: &str,
    steps: &[&str],
) -> Vec<Vec<(String, V)>> {
    let blob = vector(&[1.0, 0.0]);
    let mut args: Vec<&[u8]> = vec![b"FT.AGGREGATE", index.as_bytes(), query.as_bytes()];
    args.extend(steps.iter().map(|s| s.as_bytes()));
    args.extend([
        b"PARAMS".as_slice(),
        b"4",
        b"vector",
        &blob,
        b"distance_threshold",
        b"2",
        b"DIALECT",
        b"2",
    ]);
    let reply = c.raw(&args);
    reply.arr()[1..]
        .iter()
        .map(|row| {
            row.arr()
                .chunks(2)
                .map(|pair| (pair[0].s().to_string(), pair[1].clone()))
                .collect()
        })
        .collect()
}

/// The text of `name` in `row`.
fn field<'a>(row: &'a [(String, V)], name: &str) -> &'a str {
    row.iter()
        .find(|(k, _)| k == name)
        .unwrap_or_else(|| panic!("no {name} in {row:?}"))
        .1
        .s()
}

/// The row whose `route_name` is `route`.
fn route<'a>(rows: &'a [Vec<(String, V)>], route: &str) -> &'a [(String, V)] {
    rows.iter()
        .find(|row| row.iter().any(|(k, v)| k == "route_name" && v.s() == route))
        .unwrap_or_else(|| panic!("no {route} in {rows:?}"))
}

/// The names of a row's fields, in the order the reply gives them.
fn names(row: &[(String, V)]) -> Vec<&str> {
    row.iter().map(|(k, _)| k.as_str()).collect()
}

#[test]
fn aggregate_rows_show_the_range_distance_first_under_its_yielded_name() {
    let mut c = conn();
    route_index(&mut c, "yd_rows", "yd_rows:");
    let rows = aggregate_routes(&mut c, "yd_rows", &[]);
    let mut distances: Vec<&str> = rows
        .iter()
        .map(|row| field(row, "vector_distance"))
        .collect();
    distances.sort();
    assert_eq!(distances, ["0", "0.292893230915", "1"]);
    assert!(
        rows.iter().all(|row| names(row) == ["vector_distance"]),
        "{rows:?}"
    );

    let rows = aggregate_routes(&mut c, "yd_rows", &["LOAD", "1", "@route_name"]);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(names(row), ["vector_distance", "route_name"]);
    }
    let rows = aggregate_routes(&mut c, "yd_rows", &["ADDSCORES"]);
    for row in &rows {
        assert_eq!(names(row), ["vector_distance", "__score"]);
    }
    let rows = aggregate_routes(&mut c, "yd_rows", &["LOAD", "*"]);
    for row in &rows {
        assert_eq!(names(row)[0], "vector_distance", "{row:?}");
        assert!(names(row).contains(&"route_name"), "{row:?}");
    }
}

#[test]
fn aggregate_rows_show_the_knn_distance_first_under_its_name() {
    let mut c = conn();
    route_index(&mut c, "yd_knn", "yd_knn:");
    let query = "*=>[KNN 2 @vector $vector AS d]";
    let rows = aggregate_routes_by(&mut c, "yd_knn", query, &[]);
    let distances: Vec<&str> = rows.iter().map(|row| field(row, "d")).collect();
    assert_eq!(distances, ["0", "0.292893230915"]);
    assert!(rows.iter().all(|row| names(row) == ["d"]), "{rows:?}");

    let rows = aggregate_routes_by(&mut c, "yd_knn", query, &["LOAD", "1", "@route_name"]);
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert_eq!(names(row), ["d", "route_name"]);
    }
    let rows = aggregate_routes_by(
        &mut c,
        "yd_knn",
        query,
        &[
            "GROUPBY",
            "1",
            "@route_name",
            "REDUCE",
            "AVG",
            "1",
            "@d",
            "AS",
            "x",
        ],
    );
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(names(&rows[0]), ["route_name", "x"]);
    assert_eq!(field(&rows[0], "x"), "0.146446615458");
}

/// SemanticRouter's route match: the average distance of each route's
/// references, kept by a FILTER on it.
#[test]
fn avg_of_a_yielded_distance_is_its_mean_and_a_filter_keeps_it() {
    let mut c = conn();
    route_index(&mut c, "yd_avg", "yd_avg:");
    let group = [
        "GROUPBY",
        "1",
        "@route_name",
        "REDUCE",
        "AVG",
        "1",
        "vector_distance",
        "AS",
        "distance",
    ];
    let rows = aggregate_routes(&mut c, "yd_avg", &group);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        field(route(&rows, "greeting"), "distance"),
        "0.146446615458"
    );
    assert_eq!(field(route(&rows, "farewell"), "distance"), "1");

    let mut filtered = group.to_vec();
    filtered.extend([
        "FILTER",
        "(@route_name == 'greeting' && @distance <= 0.5) || (@route_name == 'farewell' && @distance <= 0.5)",
    ]);
    let rows = aggregate_routes(&mut c, "yd_avg", &filtered);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(field(&rows[0], "route_name"), "greeting");
    assert_eq!(field(&rows[0], "distance"), "0.146446615458");
}

#[test]
fn every_reducer_reads_a_yielded_distance_as_a_number() {
    let mut c = conn();
    route_index(&mut c, "yd_reduce", "yd_reduce:");
    for (reducer, args, greeting, farewell) in [
        ("SUM", &["@vector_distance"][..], "0.292893230915", "1"),
        ("MIN", &["@vector_distance"][..], "0", "1"),
        ("MAX", &["@vector_distance"][..], "0.292893230915", "1"),
        ("STDDEV", &["@vector_distance"][..], "0.207106789744", "0"),
        ("QUANTILE", &["@vector_distance", "0.5"][..], "0", "1"),
        ("COUNT_DISTINCT", &["@vector_distance"][..], "2", "1"),
    ] {
        let count = args.len().to_string();
        let mut steps = vec!["GROUPBY", "1", "@route_name", "REDUCE", reducer, &count];
        steps.extend(args);
        steps.extend(["AS", "x"]);
        let rows = aggregate_routes(&mut c, "yd_reduce", &steps);
        assert_eq!(field(route(&rows, "greeting"), "x"), greeting, "{reducer}");
        assert_eq!(field(route(&rows, "farewell"), "x"), farewell, "{reducer}");
    }
    let rows = aggregate_routes(
        &mut c,
        "yd_reduce",
        &[
            "GROUPBY",
            "1",
            "@route_name",
            "REDUCE",
            "TOLIST",
            "1",
            "@vector_distance",
            "AS",
            "x",
        ],
    );
    let listed = route(&rows, "greeting")
        .iter()
        .find(|(k, _)| k == "x")
        .map(|(_, v)| {
            v.arr()
                .iter()
                .map(|v| v.s().to_string())
                .collect::<Vec<_>>()
        })
        .unwrap();
    let mut listed = listed;
    listed.sort();
    assert_eq!(listed, ["0", "0.292893230915"]);
}

#[test]
fn apply_filter_sortby_and_groupby_read_a_yielded_distance() {
    let mut c = conn();
    route_index(&mut c, "yd_steps", "yd_steps:");

    let rows = aggregate_routes(
        &mut c,
        "yd_steps",
        &["APPLY", "@vector_distance * 2", "AS", "x"],
    );
    let mut doubled: Vec<&str> = rows.iter().map(|row| field(row, "x")).collect();
    doubled.sort();
    assert_eq!(doubled, ["0", "0.58578646183", "2"]);
    assert!(
        rows.iter()
            .all(|row| names(row) == ["vector_distance", "x"]),
        "{rows:?}"
    );

    let rows = aggregate_routes(&mut c, "yd_steps", &["FILTER", "@vector_distance < 0.5"]);
    let mut kept: Vec<&str> = rows
        .iter()
        .map(|row| field(row, "vector_distance"))
        .collect();
    kept.sort();
    assert_eq!(kept, ["0", "0.292893230915"]);

    let rows = aggregate_routes(
        &mut c,
        "yd_steps",
        &["SORTBY", "2", "@vector_distance", "DESC"],
    );
    let order: Vec<&str> = rows
        .iter()
        .map(|row| field(row, "vector_distance"))
        .collect();
    assert_eq!(order, ["1", "0.292893230915", "0"]);

    let rows = aggregate_routes(
        &mut c,
        "yd_steps",
        &[
            "GROUPBY",
            "1",
            "@vector_distance",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "c",
        ],
    );
    let mut groups: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (field(row, "vector_distance"), field(row, "c")))
        .collect();
    groups.sort();
    assert_eq!(groups, [("0", "1"), ("0.292893230915", "1"), ("1", "1")]);
}

/// A write that names a field more than once gives the hash the last value, and
/// the index has that one too, whatever the field's type.
#[test]
fn a_field_written_twice_in_a_command_is_found_by_its_last_value() {
    let mut c = conn();
    let made = c.cmd(&[
        "FT.CREATE",
        "twice",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "twice:",
        "SCHEMA",
        "n",
        "NUMERIC",
        "t",
        "TAG",
        "x",
        "TEXT",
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
    assert!(made.ok(), "{made:?}");
    let (far, near) = (vector(&[9.0, 9.0]), vector(&[1.0, 1.0]));
    // More fields than are compared one with another, the third time.
    let others: Vec<String> = (0..20).map(|i| format!("other{i}")).collect();
    for (command, key, more) in [
        ("HSET", "twice:1", 0),
        ("HMSET", "twice:2", 0),
        ("HSET", "twice:3", 20),
    ] {
        let mut args: Vec<&[u8]> = vec![command.as_bytes(), key.as_bytes()];
        for other in &others[..more] {
            args.extend([other.as_bytes(), b"1"]);
        }
        args.extend([&b"n"[..], b"77", b"n", b"52", b"t", b"a", b"t", b"b"]);
        args.extend([&b"x"[..], b"red", b"x", b"blue", b"v", &far, b"v", &near]);
        c.raw(&args);
        assert_eq!(c.cmd(&["HGET", key, "n"]).s(), "52");
    }
    let all = ["twice:1", "twice:2", "twice:3"];
    for (query, found) in [
        ("@n:[52 52]", &all[..]),
        ("@n:[77 77]", &[]),
        ("@t:{b}", &all),
        ("@t:{a}", &[]),
        ("@x:blue", &all),
        ("@x:red", &[]),
    ] {
        let got = c.cmd(&["FT.SEARCH", "twice", query, "NOCONTENT"]).arr()[1..]
            .iter()
            .map(|id| id.s().to_owned())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(got.into_iter().collect::<Vec<_>>(), found, "{query}");
    }
    let range = "@v:[VECTOR_RANGE 0.5 $q]";
    let got = search_with_vector(&mut c, "twice", range, &[1.0, 1.0], &["NOCONTENT"]);
    assert_eq!(got.arr()[0].i(), 3);
}

/// A value of another length written over a vector takes the document out of the
/// vector field's index, and of no other's.
#[test]
fn a_value_that_is_no_vector_takes_the_place_of_one() {
    let mut c = conn();
    for kind in ["FLAT", "HNSW"] {
        let (index, prefix) = (format!("novec{kind}"), format!("novec{kind}:"));
        let made = c.cmd(&[
            "FT.CREATE",
            &index,
            "ON",
            "HASH",
            "PREFIX",
            "1",
            &prefix,
            "SCHEMA",
            "n",
            "NUMERIC",
            "v",
            "VECTOR",
            kind,
            "6",
            "TYPE",
            "FLOAT32",
            "DIM",
            "2",
            "DISTANCE_METRIC",
            "L2",
        ]);
        assert!(made.ok(), "{made:?}");
        let (one, two) = (format!("{prefix}1"), format!("{prefix}2"));
        for key in [&one, &two] {
            hset_vector(&mut c, key, &[("n", "1")], "v", &[1.0, 1.0]);
        }
        let knn = "*=>[KNN 5 @v $q AS d]";
        let found =
            |c: &mut Conn| search_with_vector(c, &index, knn, &[1.0, 1.0], &["NOCONTENT"]).id_set();
        assert_eq!(found(&mut c), [one.as_str(), two.as_str()], "{kind}");
        assert_eq!(c.cmd(&["HSET", &one, "v", "short"]).i(), 0);
        assert_eq!(found(&mut c), [two.as_str()], "{kind}");
        let all = c.cmd(&["FT.SEARCH", &index, "@n:[1 1]", "NOCONTENT"]);
        assert_eq!(all.arr()[0].i(), 2, "{kind}");
        hset_vector(&mut c, &one, &[], "v", &[1.0, 1.0]);
        assert_eq!(found(&mut c), [one.as_str(), two.as_str()], "{kind}");
    }
}

/// What the steps of an aggregation read of a JSON document is what their
/// expressions name, however it is written: a minus that ends a name, an
/// escaped dot, a name next to an operator, and a property without its `@`.
/// Redis refuses a field that is not loaded, and the property without `@`.
#[test]
fn steps_over_json_read_every_field_they_name() {
    let mut c = conn();
    let create = "FT.CREATE jread ON JSON PREFIX 1 jread: SCHEMA $.p AS p NUMERIC $.q AS q NUMERIC $.o.b AS o.b NUMERIC $.name AS name TAG";
    assert!(c.cmd(&create.split(' ').collect::<Vec<_>>()).ok());
    for (key, doc) in [
        ("jread:1", r#"{"p":10,"q":1,"o":{"b":5},"name":"x"}"#),
        ("jread:2", r#"{"p":9,"q":2,"o":{"b":6},"name":"x"}"#),
    ] {
        assert!(c.cmd(&["JSON.SET", key, "$", doc]).ok());
    }
    for dialect in ["2", "3"] {
        let mut last = |steps: &[&str]| -> Vec<String> {
            let mut args = vec!["FT.AGGREGATE", "jread", "*"];
            args.extend(steps);
            args.extend(["DIALECT", dialect]);
            let reply = c.cmd(&args);
            reply.arr()[1..]
                .iter()
                .map(|row| row.arr().last().unwrap().s().to_string())
                .collect()
        };
        assert_eq!(last(&["APPLY", "@p- 1", "AS", "m"]), ["9", "8"]);
        assert_eq!(last(&["APPLY", "@o\\.b*2", "AS", "m"]), ["10", "12"]);
        assert_eq!(last(&["APPLY", "@p-@q", "AS", "m"]), ["9", "7"]);
        assert_eq!(
            last(&["GROUPBY", "1", "name", "REDUCE", "SUM", "1", "p", "AS", "s"]),
            ["19"]
        );
    }
}
