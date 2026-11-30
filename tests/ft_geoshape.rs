#![allow(clippy::disallowed_methods)]
// GEOSHAPE fields of an index (#1096): values, the four predicates, their
// errors, FT.INFO and FT.EXPLAIN, JSON, FT.ALTER, writes over and deletes of
// documents, a restart from a snapshot and from the AOF, a replica, and the
// limits on a query's work. Every expected reply is the one Redis 8.10.3
// gives for the same documents and command, unless a comment says why not.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

// ── Minimal RESP client ───────────────────────────────────────────────────────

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
            .expect("could not connect to test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    fn cmds(&mut self, args: &[&str]) -> R {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for arg in args {
            buf.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            buf.extend_from_slice(arg.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf).unwrap();
        self.read_value()
    }

    fn read_value(&mut self) -> R {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches("\r\n");
        match line.as_bytes().first() {
            Some(b'+') => R::Str(line[1..].to_string()),
            Some(b'-') => R::Error(line[1..].to_string()),
            Some(b':') => R::Int(line[1..].parse().unwrap()),
            Some(b'$') => {
                let len: i64 = line[1..].parse().unwrap();
                if len == -1 {
                    return R::Nil;
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                R::Str(String::from_utf8_lossy(&data).into_owned())
            }
            Some(b'*') => {
                let count: i64 = line[1..].parse().unwrap();
                if count == -1 {
                    return R::Nil;
                }
                R::Array((0..count).map(|_| self.read_value()).collect())
            }
            _ => panic!("unexpected RESP line: {line:?}"),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
enum R {
    Str(String),
    Error(String),
    Int(i64),
    Array(Vec<R>),
    Nil,
}

impl R {
    fn s(&self) -> &str {
        match self {
            R::Str(s) => s,
            _ => "",
        }
    }

    fn int(&self) -> i64 {
        match self {
            R::Int(n) => *n,
            R::Str(s) => s.parse().unwrap_or(0),
            _ => 0,
        }
    }

    fn arr(&self) -> &[R] {
        match self {
            R::Array(v) => v,
            _ => &[],
        }
    }

    fn err(&self) -> &str {
        match self {
            R::Error(e) => e,
            other => panic!("not an error: {other:?}"),
        }
    }
}

// ── Servers ───────────────────────────────────────────────────────────────────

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
/// outgoing connections.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        let from = (std::process::id() as u16).wrapping_mul(43);
        let port = 10_000 + from.wrapping_add(step) % 20_000;
        if port_is_free(port) {
            return port;
        }
    }
}

struct Server {
    port: u16,
    dir: PathBuf,
    child: Child,
}

impl Server {
    fn start(extra: &[&str]) -> Self {
        Self::start_in(tempfile::tempdir().unwrap().keep(), extra)
    }

    /// A server working in `dir`, which keeps its files there.
    fn start_in(dir: PathBuf, extra: &[&str]) -> Self {
        let port = free_port();
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("server.log"))
            .unwrap();
        let port_text = port.to_string();
        let mut args = vec!["--port", &port_text, "--bind", "127.0.0.1"];
        args.extend_from_slice(extra);
        let child = Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(&dir)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .expect("could not start kividb");
        let server = Server { port, dir, child };
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let reply = server.conn().cmds(&["PING"]);
            if reply == R::Str("PONG".into()) {
                break;
            }
            assert!(Instant::now() < deadline, "not ready: {reply:?}");
            thread::sleep(Duration::from_millis(100));
        }
        server
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    /// Stopped at once, as by a power cut: what it wrote stays.
    fn kill(mut self) -> PathBuf {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let dir = self.dir.clone();
        std::mem::forget(self);
        dir
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// The keys of an `FT.SEARCH … NOCONTENT` reply, sorted, checked against
/// its count.
fn keys(r: &R) -> Vec<String> {
    let arr = r.arr();
    assert!(!arr.is_empty(), "not a search reply: {r:?}");
    let mut keys: Vec<String> = arr[1..].iter().map(|k| k.s().to_string()).collect();
    keys.sort();
    assert_eq!(arr[0].int(), keys.len() as i64, "{r:?}");
    keys
}

/// `FT.SEARCH index "@<field>:[<predicate> $q]"` with `$q` the shape.
fn shape_query(c: &mut Conn, index: &str, clause: &str, shape: &str) -> R {
    c.cmds(&[
        "FT.SEARCH",
        index,
        clause,
        "PARAMS",
        "2",
        "q",
        shape,
        "NOCONTENT",
        "DIALECT",
        "2",
        "LIMIT",
        "0",
        "10000",
    ])
}

fn found(c: &mut Conn, index: &str, predicate: &str, shape: &str) -> Vec<String> {
    let clause = format!("@g:[{predicate} $q]");
    keys(&shape_query(c, index, &clause, shape))
}

/// An `FT.INFO` entry.
fn info(c: &mut Conn, index: &str, name: &str) -> R {
    let reply = c.cmds(&["FT.INFO", index]);
    reply
        .arr()
        .chunks(2)
        .find(|pair| pair[0].s() == name)
        .map(|pair| pair[1].clone())
        .unwrap_or_else(|| panic!("no {name} in FT.INFO: {reply:?}"))
}

/// `num_docs`, `hash_indexing_failures` and the last indexing error.
fn failures(c: &mut Conn, index: &str) -> (i64, i64, String) {
    let errors = info(c, index, "Index Errors");
    let last = errors
        .arr()
        .chunks(2)
        .find(|pair| pair[0].s() == "last indexing error")
        .map(|pair| pair[1].s().to_string())
        .unwrap();
    (
        info(c, index, "num_docs").int(),
        info(c, index, "hash_indexing_failures").int(),
        last,
    )
}

fn names(list: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    out.sort();
    out
}

const SQUARE: &str = "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))";
const HOLED: &str = "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (4 4, 6 4, 6 6, 4 6, 4 4))";

/// The FLAT documents of the second set of replies taken from Redis.
fn flat_docs(c: &mut Conn) {
    assert_eq!(
        c.cmds(&[
            "FT.CREATE",
            "f",
            "ON",
            "HASH",
            "PREFIX",
            "1",
            "f:",
            "SCHEMA",
            "g",
            "GEOSHAPE",
            "FLAT"
        ]),
        R::Str("OK".into())
    );
    for (key, wkt) in [
        ("f:inner_touch", "POLYGON((0 0, 5 0, 5 5, 0 5, 0 0))"),
        ("f:outer_touch", "POLYGON((10 0, 20 0, 20 10, 10 10, 10 0))"),
        (
            "f:corner_touch",
            "POLYGON((10 10, 20 10, 20 20, 10 20, 10 10))",
        ),
        ("f:pt_in", "POINT(5 5)"),
        ("f:pt_edge", "POINT(10 5)"),
        ("f:pt_vertex", "POINT(0 0)"),
        ("f:pt_out", "POINT(11 5)"),
        ("f:big", "POLYGON((-1 -1, 11 -1, 11 11, -1 11, -1 -1))"),
        ("f:same", SQUARE),
        ("f:same_cw", "POLYGON((0 0, 0 10, 10 10, 10 0, 0 0))"),
    ] {
        c.cmds(&["HSET", key, "g", wkt]);
    }
}

// ── The predicates ────────────────────────────────────────────────────────────

#[test]
fn predicates_answer_as_redis_does() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    flat_docs(&mut c);
    let all_polygons_and_points = [
        "f:big",
        "f:corner_touch",
        "f:inner_touch",
        "f:outer_touch",
        "f:pt_edge",
        "f:pt_in",
        "f:pt_vertex",
        "f:same",
        "f:same_cw",
    ];
    let cases: Vec<(&str, &str, Vec<&str>)> = vec![
        (
            "WITHIN",
            SQUARE,
            vec!["f:inner_touch", "f:pt_in", "f:same", "f:same_cw"],
        ),
        (
            "WITHIN",
            "POLYGON((0 0, 10 0, 10 10, 0 10))",
            vec!["f:inner_touch", "f:pt_in", "f:same", "f:same_cw"],
        ),
        ("WITHIN", "POINT(5 5)", vec![]),
        ("WITHIN", "POINT(10 5)", vec![]),
        ("WITHIN", "POINT(0 0)", vec![]),
        ("WITHIN", HOLED, vec![]),
        ("CONTAINS", SQUARE, vec!["f:big", "f:same", "f:same_cw"]),
        (
            "CONTAINS",
            "POINT(5 5)",
            vec!["f:big", "f:same", "f:same_cw"],
        ),
        ("CONTAINS", "POINT(10 5)", vec!["f:big"]),
        ("CONTAINS", "POINT(0 0)", vec!["f:big"]),
        ("CONTAINS", HOLED, vec!["f:big", "f:same", "f:same_cw"]),
        ("INTERSECTS", SQUARE, all_polygons_and_points.to_vec()),
        (
            "INTERSECTS",
            "POINT(5 5)",
            vec!["f:big", "f:inner_touch", "f:pt_in", "f:same", "f:same_cw"],
        ),
        (
            "INTERSECTS",
            "POINT(10 5)",
            vec!["f:big", "f:outer_touch", "f:pt_edge", "f:same", "f:same_cw"],
        ),
        (
            "INTERSECTS",
            "POINT(0 0)",
            vec![
                "f:big",
                "f:inner_touch",
                "f:pt_vertex",
                "f:same",
                "f:same_cw",
            ],
        ),
        (
            "INTERSECTS",
            HOLED,
            vec![
                "f:big",
                "f:corner_touch",
                "f:inner_touch",
                "f:outer_touch",
                "f:pt_edge",
                "f:pt_vertex",
                "f:same",
                "f:same_cw",
            ],
        ),
        ("DISJOINT", SQUARE, vec!["f:pt_out"]),
        ("DISJOINT", HOLED, vec!["f:pt_in", "f:pt_out"]),
        (
            "DISJOINT",
            "POINT(5 5)",
            vec![
                "f:corner_touch",
                "f:outer_touch",
                "f:pt_edge",
                "f:pt_out",
                "f:pt_vertex",
            ],
        ),
        (
            "DISJOINT",
            "POINT(10 5)",
            vec![
                "f:corner_touch",
                "f:inner_touch",
                "f:pt_in",
                "f:pt_out",
                "f:pt_vertex",
            ],
        ),
    ];
    for (predicate, shape, expected) in &cases {
        assert_eq!(
            found(&mut c, "f", predicate, shape),
            names(expected),
            "{predicate} {shape}"
        );
        // Lower case, and with spaces inside the brackets, alike.
        let clause = format!("@g:[ {}  $q ]", predicate.to_lowercase());
        assert_eq!(
            keys(&shape_query(&mut c, "f", &clause, shape)),
            names(expected)
        );
    }
    // Combined with each other and with NOT, as clauses are.
    assert_eq!(
        keys(&shape_query(&mut c, "f", "-@g:[WITHIN $q]", SQUARE)),
        names(&[
            "f:big",
            "f:corner_touch",
            "f:outer_touch",
            "f:pt_edge",
            "f:pt_out",
            "f:pt_vertex"
        ])
    );
    let both = c.cmds(&[
        "FT.SEARCH",
        "f",
        "@g:[WITHIN $q] | @g:[CONTAINS $p]",
        "PARAMS",
        "4",
        "q",
        "POLYGON((0 0, 1 0, 1 1, 0 1, 0 0))",
        "p",
        "POINT(9 9)",
        "NOCONTENT",
        "DIALECT",
        "2",
    ]);
    assert_eq!(keys(&both), names(&["f:big", "f:same", "f:same_cw"]));
    // Dialect 3 alike.
    let three = c.cmds(&[
        "FT.SEARCH",
        "f",
        "@g:[WITHIN $q]",
        "PARAMS",
        "2",
        "q",
        SQUARE,
        "NOCONTENT",
        "DIALECT",
        "3",
    ]);
    assert_eq!(
        keys(&three),
        names(&["f:inner_touch", "f:pt_in", "f:same", "f:same_cw"])
    );
}

/// Near 1e9, a point one rounding step inside an edge is on it.
#[test]
fn large_flat_coordinates_keep_their_edges() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "big",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "big:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    c.cmds(&["HSET", "big:1", "g", "POINT(1000000000.5 1000000000.5)"]);
    c.cmds(&["HSET", "big:2", "g", "POINT(1000000001 1000000000.5)"]);
    c.cmds(&[
        "HSET",
        "big:3",
        "g",
        "POINT(1000000000.0000001 1000000000.5)",
    ]);
    let square = "POLYGON((1000000000 1000000000, 1000000001 1000000000, 1000000001 1000000001, 1000000000 1000000001, 1000000000 1000000000))";
    assert_eq!(found(&mut c, "big", "WITHIN", square), ["big:1"]);
    assert_eq!(
        found(&mut c, "big", "INTERSECTS", square),
        ["big:1", "big:2", "big:3"]
    );
}

/// A FLAT coordinate is 0 or between 1e-100 and 1e100 in magnitude: a
/// larger one keeps its document in the index without a shape, and a query's
/// is refused.
#[test]
fn flat_coordinates_are_bounded() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "b",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "b:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    c.cmds(&[
        "HSET",
        "b:1",
        "g",
        "POLYGON((0 0, 1e200 1e200, 0 1e200, 0 0))",
    ]);
    assert_eq!(failures(&mut c, "b").1, 1);
    c.cmds(&[
        "HSET",
        "b:2",
        "g",
        "POLYGON((0 0, 1e100 1e100, 0 1e100, 0 0))",
    ]);
    assert_eq!(
        found(&mut c, "b", "INTERSECTS", "POINT(1e99 9e99)"),
        ["b:2"]
    );
    assert!(found(&mut c, "b", "INTERSECTS", "POINT(9e99 1e99)").is_empty());
    let r = shape_query(&mut c, "b", "@g:[INTERSECTS $q]", "POINT(9e199 1e199)");
    assert!(
        format!("{r:?}").contains("a FLAT coordinate must be 0 or between 1e-100 and 1e100"),
        "{r:?}"
    );
}

/// SPHERICAL: Paris in its box, either way round, and a point north of a
/// long edge, inside on the sphere and outside in the plane.
#[test]
fn spherical_shapes_answer_on_the_sphere() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "s",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "s:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "SPHERICAL",
    ]);
    c.cmds(&[
        "FT.CREATE",
        "d",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "s:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
    ]);
    c.cmds(&[
        "FT.CREATE",
        "p",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "s:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    c.cmds(&["HSET", "s:in", "g", "POINT(2.35 48.85)"]);
    c.cmds(&["HSET", "s:out", "g", "POINT(3.5 48.85)"]);
    c.cmds(&[
        "HSET",
        "s:poly",
        "g",
        "POLYGON((2.3 48.8, 2.4 48.8, 2.4 48.9, 2.3 48.9, 2.3 48.8))",
    ]);
    c.cmds(&["HSET", "s:north", "g", "POINT(30 63)"]);
    c.cmds(&["HSET", "s:dl", "g", "POINT(179 15)"]);
    for box_ in [
        "POLYGON((2 48, 3 48, 3 49, 2 49, 2 48))",
        "POLYGON((2 48, 2 49, 3 49, 3 48, 2 48))",
    ] {
        for index in ["s", "d"] {
            assert_eq!(found(&mut c, index, "WITHIN", box_), ["s:in", "s:poly"]);
        }
    }
    assert_eq!(
        found(&mut c, "s", "CONTAINS", "POINT(2.35 48.85)"),
        ["s:poly"]
    );
    // The edge from (0 60) to (60 60) tops out at 63.43 at lon 30 on the
    // sphere. (Redis's own (0 0, 90 0, 90 60, 0 60) reaches farther from
    // its middle than a SPHERICAL shape may here.)
    let long = "POLYGON((0 0, 60 0, 60 60, 0 60, 0 0))";
    assert_eq!(
        found(&mut c, "s", "WITHIN", long),
        ["s:in", "s:north", "s:out", "s:poly"]
    );
    assert_eq!(
        found(&mut c, "p", "WITHIN", long),
        ["s:in", "s:out", "s:poly"]
    );
    let across = "POLYGON((-170 10, 170 10, 170 20, -170 20, -170 10))";
    assert_eq!(found(&mut c, "s", "WITHIN", across), ["s:dl"]);
    let bowtie = shape_query(
        &mut c,
        "s",
        "@g:[WITHIN $q]",
        "POLYGON((0 0, 10 10, 10 0, 0 10, 0 0))",
    );
    assert_eq!(
        bowtie.err(),
        "SEARCH_VALUE_BAD Error querying geoshape index: invalid geometry: Geometry has wrong orientation"
    );
    // No range check on spherical coordinates, as in Redis.
    c.cmds(&["HSET", "s:far", "g", "POINT(500 0)"]);
    assert_eq!(failures(&mut c, "s").1, 0);
}

// ── Errors and dialects ───────────────────────────────────────────────────────

#[test]
fn query_errors_and_dialects_are_redis_s() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    flat_docs(&mut c);
    c.cmds(&[
        "FT.CREATE",
        "n",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "n:",
        "SCHEMA",
        "x",
        "NUMERIC",
        "t",
        "TAG",
        "geo",
        "GEO",
    ]);
    let dialect = |c: &mut Conn, extra: &[&str]| {
        let mut args = vec![
            "FT.SEARCH",
            "f",
            "@g:[WITHIN $q]",
            "PARAMS",
            "2",
            "q",
            SQUARE,
        ];
        args.extend_from_slice(extra);
        c.cmds(&args)
    };
    // Dialect 1, given or the default: a syntax error at the predicate
    // (Redis: `@geom:[WITHIN $q]` is `Syntax error at offset 7 near WITHIN`).
    for extra in [&["DIALECT", "1"][..], &[]] {
        let reply = dialect(&mut c, extra);
        assert!(
            reply
                .err()
                .starts_with("Syntax error at offset 4 near WITHIN"),
            "{reply:?}"
        );
    }
    assert_eq!(
        keys(&dialect(&mut c, &["DIALECT", "2", "NOCONTENT"])).len(),
        4
    );
    // The shape is a parameter; written in the query it is a syntax error.
    let inline = c.cmds(&[
        "FT.SEARCH",
        "f",
        "@g:[WITHIN POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))]",
        "DIALECT",
        "2",
    ]);
    // Redis: `@geom:[WITHIN POLYGON…]` is `Syntax error at offset 14 near POLYGON`.
    assert!(
        inline
            .err()
            .starts_with("Syntax error at offset 11 near POLYGON"),
        "{inline:?}"
    );
    for field in ["x", "t", "geo"] {
        let clause = format!("@{field}:[WITHIN $q]");
        assert_eq!(
            shape_query(&mut c, "n", &clause, "POINT(5 5)").err(),
            format!("Expected a GEOSHAPE field at offset 0 near {field}")
        );
    }
    let missing = c.cmds(&["FT.SEARCH", "f", "@g:[WITHIN $nope]", "DIALECT", "2"]);
    assert_eq!(
        missing.err(),
        "SEARCH_PARAM_NOT_FOUND Parameter not found `nope`"
    );
    for (shape, why) in [
        ("LINESTRING(0 0, 1 1)", "unknown geometry type"),
        ("garbage", "unknown geometry type"),
        (" POINT(5 5)", "unknown geometry type"),
        ("point(5 5)", "unknown geometry type"),
        (
            "POINT(5 5) junk",
            "Too many tokens at 'junk' in 'POINT(5 5) junk'",
        ),
        ("POINT(5 5 5)", "Expected ')' at '5' in 'POINT(5 5 5)'"),
        (
            "POLYGON EMPTY",
            "invalid geometry: Geometry has too few points",
        ),
        (
            "POLYGON((0 0, 1 0))",
            "invalid geometry: Geometry has too few points",
        ),
        (
            "POLYGON((0 0, 10 10, 10 0, 0 10, 0 0))",
            "invalid geometry: Geometry has wrong orientation",
        ),
    ] {
        assert_eq!(
            shape_query(&mut c, "f", "@g:[WITHIN $q]", shape).err(),
            format!("SEARCH_VALUE_BAD Error querying geoshape index: {why}"),
            "{shape}"
        );
    }
    // Other syntaxes on a GEOSHAPE field match nothing here; Redis answers
    // each with an error naming the field type it expected.
    let near = shape_query(&mut c, "f", "@g:[NEAR $q]", "POINT(5 5)");
    assert!(matches!(near, R::Error(_)), "{near:?}");
}

// ── FT.INFO, FT.EXPLAIN, failures ─────────────────────────────────────────────

#[test]
fn info_and_explain_are_laid_out_as_redis_lays_them_out() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "f",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "f:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
        "t",
        "TEXT",
        "n",
        "NUMERIC",
    ]);
    c.cmds(&[
        "FT.CREATE",
        "s",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "s:",
        "SCHEMA",
        "geom",
        "AS",
        "g",
        "GEOSHAPE",
        "SORTABLE",
        "INDEXMISSING",
    ]);
    let attribute = |c: &mut Conn, index: &str| -> Vec<String> {
        info(c, index, "attributes").arr()[0]
            .arr()
            .iter()
            .map(|w| w.s().to_string())
            .collect()
    };
    assert_eq!(
        attribute(&mut c, "f"),
        [
            "identifier",
            "g",
            "attribute",
            "g",
            "type",
            "GEOSHAPE",
            "coord_system",
            "FLAT"
        ]
    );
    assert_eq!(
        attribute(&mut c, "s"),
        [
            "identifier",
            "geom",
            "attribute",
            "g",
            "type",
            "GEOSHAPE",
            "coord_system",
            "SPHERICAL",
            "INDEXMISSING",
            "SORTABLE"
        ]
    );
    // What FT.CREATE refuses after GEOSHAPE, as Redis refuses it.
    for (args, why) in [
        (
            &["g", "GEOSHAPE", "COORDSYSTEM", "SPHERICAL"][..],
            "COORDSYSTEM",
        ),
        (&["g", "GEOSHAPE", "FLAT", "SPHERICAL"][..], "SPHERICAL"),
        (&["g", "GEOSHAPE", "INDEXEMPTY"][..], "INDEXEMPTY"),
    ] {
        let mut cmd = vec!["FT.CREATE", "bad", "ON", "HASH", "SCHEMA"];
        cmd.extend_from_slice(args);
        let reply = c.cmds(&cmd);
        assert!(reply.err().contains(why), "{reply:?}");
    }
    let explain = |c: &mut Conn, query: &str| {
        c.cmds(&[
            "FT.EXPLAIN",
            "f",
            query,
            "PARAMS",
            "2",
            "q",
            "POINT(5 5)",
            "DIALECT",
            "2",
        ])
        .s()
        .to_string()
    };
    assert_eq!(
        explain(&mut c, "@g:[CONTAINS $q]"),
        "GEOSHAPE{1 POINT(5 5)}\n"
    );
    assert_eq!(
        explain(&mut c, "@g:[INTERSECTS $q] @g:[DISJOINT $q]"),
        "INTERSECT {\n  GEOSHAPE{4 POINT(5 5)}\n  GEOSHAPE{3 POINT(5 5)}\n}\n"
    );
    assert_eq!(
        explain(&mut c, "-@g:[DISJOINT $q] | @n:[1 2]"),
        "UNION {\n  NOT{\n    GEOSHAPE{3 POINT(5 5)}\n  }\n  NUMERIC {1.000000 <= @n <= 2.000000}\n}\n"
    );
    let within = c.cmds(&[
        "FT.EXPLAIN",
        "f",
        "@g:[WITHIN $q]",
        "PARAMS",
        "2",
        "q",
        SQUARE,
        "DIALECT",
        "2",
    ]);
    assert_eq!(within.s(), format!("GEOSHAPE{{2 {SQUARE}}}\n"));

    // A value that cannot be read is a failure, counted; the document stays
    // in the index without a shape, as in Redis.
    c.cmds(&[
        "HSET",
        "f:1",
        "g",
        "POINT(5 5)",
        "t",
        "hello world",
        "n",
        "1",
    ]);
    c.cmds(&["HSET", "f:2", "g", SQUARE, "t", "hello", "n", "2"]);
    c.cmds(&["HSET", "f:3", "g", "LINESTRING(0 0, 1 1)"]);
    c.cmds(&["HSET", "f:4", "g", "POINT(3 3) junk"]);
    assert_eq!(
        failures(&mut c, "f"),
        (4, 2, "SEARCH_VALUE_BAD Error indexing geoshape: Too many tokens at 'junk' in 'POINT(3 3) junk'".into())
    );
    let all = c.cmds(&["FT.SEARCH", "f", "*", "NOCONTENT", "DIALECT", "2"]);
    assert_eq!(keys(&all), ["f:1", "f:2", "f:3", "f:4"]);
    assert_eq!(
        found(&mut c, "f", "INTERSECTS", "POINT(5 5)"),
        ["f:1", "f:2"]
    );
    assert_eq!(
        keys(&shape_query(
            &mut c,
            "f",
            "@g:[INTERSECTS $q] @n:[2 2]",
            "POINT(5 5)"
        )),
        ["f:2"]
    );
    // The shapes are in the index's memory.
    assert!(info(&mut c, "f", "postings_shape_bytes").int() > 0);
    // Scored 0, as Redis scores a shape clause.
    let scored = c.cmds(&[
        "FT.SEARCH",
        "f",
        "@g:[INTERSECTS $q]",
        "PARAMS",
        "2",
        "q",
        "POINT(5 5)",
        "WITHSCORES",
        "NOCONTENT",
        "DIALECT",
        "2",
    ]);
    assert_eq!(scored.arr().len(), 5, "{scored:?}");
    assert_eq!(scored.arr()[2].s().parse::<f64>().unwrap(), 0.0);
    assert_eq!(scored.arr()[4].s().parse::<f64>().unwrap(), 0.0);
    // FT.AGGREGATE counts what FT.SEARCH finds.
    let count = c.cmds(&[
        "FT.AGGREGATE",
        "f",
        "@g:[WITHIN $q]",
        "PARAMS",
        "2",
        "q",
        SQUARE,
        "DIALECT",
        "2",
        "GROUPBY",
        "0",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "c",
    ]);
    assert_eq!(count.arr()[1].arr()[1].s(), "2", "{count:?}");
}

#[test]
fn value_errors_are_worded_as_redis_words_them() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "e",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "e:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    for (value, why) in [
        (
            "MULTIPOLYGON(((0 0, 1 0, 1 1, 0 1, 0 0)))",
            "unknown geometry type",
        ),
        ("POINTX(1 1)", "Should start with 'POINT'' in (POINTX(1 1))"),
        ("POINT(1,2)", "Expected ')' at ',' in 'POINT(1,2)'"),
        (
            "POINT(1e400 1)",
            "bad lexical cast: source type value could not be interpreted as target at '1e400' in 'POINT(1e400 1)'",
        ),
        (
            "POINT(1 nan)",
            "invalid geometry: Geometry has point(s) with invalid coordinate(s)",
        ),
        (
            "POLYGON((0 0, 2 0, 1 0, 1 1, 0 0))",
            "invalid geometry: Geometry has spikes. A spike point was found with apex at (2, 0)",
        ),
        (
            "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (20 20, 30 20, 30 30, 20 30, 20 20))",
            "invalid geometry: Geometry has interior rings defined outside the outer boundary",
        ),
        (
            "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 4 2, 4 4, 2 4, 2 2), (3 3, 3.5 3, 3.5 3.5, 3 3))",
            "invalid geometry: Geometry has nested interior rings",
        ),
        // Redis keeps this point, with coordinates of no use; refused here.
        (
            "POINT EMPTY",
            "invalid geometry: Geometry has point(s) with invalid coordinate(s)",
        ),
    ] {
        c.cmds(&["HSET", "e:1", "g", value]);
        assert_eq!(
            failures(&mut c, "e").2,
            format!("SEARCH_VALUE_BAD Error indexing geoshape: {why}"),
            "{value}"
        );
    }
    // Taken, as Redis takes them.
    for value in [
        "POINT(1)",
        "POLYGON((0 0, 1 0, 1 1 0 0))",
        "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0), (0 0, 4 1, 1 4, 0 0))",
    ] {
        c.cmds(&["HSET", "e:2", "g", value]);
        assert_eq!(
            found(
                &mut c,
                "e",
                "INTERSECTS",
                "POLYGON((-1 -1, 20 -1, 20 20, -1 20, -1 -1))"
            ),
            ["e:2"],
            "{value}"
        );
    }
}

// ── The limits ────────────────────────────────────────────────────────────────

fn circle(points: usize, radius: f64) -> String {
    let ring: Vec<String> = (0..points)
        .map(|i| {
            let a = i as f64 / points as f64 * std::f64::consts::TAU;
            format!(
                "{:.9} {:.9}",
                50.0 + radius * a.cos(),
                50.0 + radius * a.sin()
            )
        })
        .collect();
    format!("POLYGON(({}))", ring.join(", "))
}

#[test]
fn a_shape_clause_is_bounded() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "l",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "l:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    // At most 32768 points a shape.
    c.cmds(&["HSET", "l:huge", "g", &circle(32_769, 40.0)]);
    assert_eq!(
        failures(&mut c, "l").2,
        "SEARCH_VALUE_BAD Error indexing geoshape: a shape may have at most 32768 points"
    );
    // 20 documents of 200 points, measured against a query of 200: some
    // 320,000 steps each, more than the 1,000,000 a query is let take here
    // (`search-geoshape-max-steps`), refused at TIMEOUT 0 as without it; a
    // short TIMEOUT stops it sooner.
    let doc = circle(200, 10.0);
    for i in 0..20 {
        c.cmds(&["HSET", &format!("l:{i}"), "g", &doc]);
    }
    let query = circle(200, 30.0);
    assert_eq!(
        c.cmds(&["CONFIG", "GET", "search-geoshape-max-steps"])
            .arr()[1]
            .s(),
        "134217728"
    );
    assert!(matches!(
        c.cmds(&["CONFIG", "SET", "search-geoshape-max-steps", "0"]),
        R::Error(_)
    ));
    assert_eq!(
        c.cmds(&["CONFIG", "SET", "search-geoshape-max-steps", "1000000"]),
        R::Str("OK".into())
    );
    let reply = shape_query(&mut c, "l", "@g:[WITHIN $q]", &query);
    assert_eq!(
        reply.err(),
        "SEARCH_GENERIC Geoshape query needs more than 1000000 steps: use a smaller shape or \
         narrow the query"
    );
    // With the default again, the documents are measured whole; a TIMEOUT
    // of 1 ms ends that first.
    c.cmds(&["CONFIG", "SET", "search-geoshape-max-steps", "134217728"]);
    assert_eq!(found(&mut c, "l", "WITHIN", &query).len(), 20);
    let timed = c.cmds(&[
        "FT.SEARCH",
        "l",
        "@g:[WITHIN $q]",
        "PARAMS",
        "2",
        "q",
        &query,
        "TIMEOUT",
        "1",
        "DIALECT",
        "2",
    ]);
    assert_eq!(timed.err(), "Timeout limit was reached");
    // A query its shapes' boxes settle costs no measuring.
    assert_eq!(found(&mut c, "l", "WITHIN", "POINT(0 0)").len(), 0);
    assert_eq!(found(&mut c, "l", "DISJOINT", "POINT(0 0)").len(), 20);
    // And a server that answered those still answers.
    assert_eq!(c.cmds(&["PING"]), R::Str("PONG".into()));
}

/// One budget for every shape clause of a query: a clause that fits alone
/// does not fit twice. And at most 16 shape clauses.
#[test]
fn a_query_s_shape_clauses_share_one_budget() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "m",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "m:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    // Five documents of 200 points against a query of 200: some 1,600,000
    // steps a clause, within the 2,500,000 a query is let take here once,
    // and not twice.
    let doc = circle(200, 10.0);
    for i in 0..5 {
        c.cmds(&["HSET", &format!("m:{i}"), "g", &doc]);
    }
    c.cmds(&["CONFIG", "SET", "search-geoshape-max-steps", "2500000"]);
    let query = circle(200, 30.0);
    assert_eq!(found(&mut c, "m", "WITHIN", &query).len(), 5);
    let twice = shape_query(&mut c, "m", "@g:[WITHIN $q] @g:[WITHIN $q]", &query);
    assert!(twice.err().contains("steps"), "{twice:?}");
    let many = vec!["@g:[INTERSECTS $q]"; 17].join(" ");
    assert_eq!(
        shape_query(&mut c, "m", &many, "POINT(0 0)").err(),
        "SEARCH_GENERIC A query may have at most 16 GEOSHAPE clauses"
    );
    let sixteen = vec!["@g:[DISJOINT $q]"; 16].join(" ");
    assert_eq!(
        keys(&shape_query(&mut c, "m", &sixteen, "POINT(0 0)")).len(),
        5
    );
    // FT.HYBRID and FT.AGGREGATE read theirs within the same limits.
    let agg = c.cmds(&[
        "FT.AGGREGATE",
        "m",
        &many,
        "PARAMS",
        "2",
        "q",
        "POINT(0 0)",
        "DIALECT",
        "2",
    ]);
    assert!(agg.err().contains("at most 16"), "{agg:?}");
}

/// A SPHERICAL polygon reaches at most 44.5 degrees from the middle of its
/// points: a larger one is refused when it is written, so a query never
/// meets one, and a query's own is refused with an error.
#[test]
fn spherical_shapes_are_limited_in_size() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "s",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "s:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
    ]);
    c.cmds(&[
        "HSET",
        "s:huge",
        "g",
        "POLYGON((-60 -60, 60 -60, 60 60, -60 60, -60 -60))",
    ]);
    let (docs, fails, last) = failures(&mut c, "s");
    assert_eq!((docs, fails), (1, 1));
    assert!(
        last.ends_with("must fit within 44.5 degrees of the middle of its points"),
        "{last}"
    );
    c.cmds(&["HSET", "s:near", "g", "POINT(10 10)"]);
    c.cmds(&[
        "HSET",
        "s:wide",
        "g",
        "POLYGON((-30 -30, 30 -30, 30 30, -30 30, -30 -30))",
    ]);
    c.cmds(&[
        "HSET",
        "s:far",
        "g",
        "POLYGON((140 -30, 200 -30, 200 30, 140 30, 140 -30))",
    ]);
    let q = "POLYGON((25 -30, 85 -30, 85 30, 25 30, 25 -30))";
    assert_eq!(found(&mut c, "s", "INTERSECTS", q), ["s:wide"]);
    assert_eq!(found(&mut c, "s", "DISJOINT", q), ["s:far", "s:near"]);
    let big = shape_query(
        &mut c,
        "s",
        "@g:[WITHIN $q]",
        "POLYGON((0 0, 90 0, 90 60, 0 60, 0 0))",
    );
    assert_eq!(
        big.err(),
        "SEARCH_VALUE_BAD Error querying geoshape index: invalid geometry: a SPHERICAL polygon \
         must fit within 44.5 degrees of the middle of its points"
    );
}

/// As Redis 8.10.3 answers: DISJOINT finds only documents that hold a
/// shape; NOT of a clause finds the others too.
#[test]
fn disjoint_needs_a_shape() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "f",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "f:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
        "t",
        "TAG",
    ]);
    c.cmds(&["HSET", "f:shape", "g", "POINT(50 50)", "t", "x"]);
    c.cmds(&["HSET", "f:in", "g", "POINT(5 5)", "t", "x"]);
    c.cmds(&["HSET", "f:none", "t", "x"]);
    c.cmds(&["HSET", "f:bad", "g", "not wkt", "t", "x"]);
    c.cmds(&["HSET", "f:empty", "g", "", "t", "x"]);
    assert_eq!(found(&mut c, "f", "DISJOINT", SQUARE), ["f:shape"]);
    assert_eq!(
        keys(&shape_query(&mut c, "f", "-@g:[INTERSECTS $q]", SQUARE)),
        ["f:bad", "f:empty", "f:none", "f:shape"]
    );
    assert_eq!(
        keys(&shape_query(&mut c, "f", "@t:{x} @g:[DISJOINT $q]", SQUARE)),
        ["f:shape"]
    );
    c.cmds(&[
        "FT.CREATE",
        "j",
        "ON",
        "JSON",
        "PREFIX",
        "1",
        "j:",
        "SCHEMA",
        "$.g",
        "AS",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    c.cmds(&["JSON.SET", "j:shape", "$", r#"{"g":"POINT(50 50)"}"#]);
    c.cmds(&["JSON.SET", "j:none", "$", r#"{"t":"x"}"#]);
    c.cmds(&["JSON.SET", "j:null", "$", r#"{"g":null}"#]);
    assert_eq!(found(&mut c, "j", "DISJOINT", SQUARE), ["j:shape"]);
    // Inside MULTI/EXEC, as outside.
    c.cmds(&["MULTI"]);
    c.cmds(&[
        "FT.SEARCH",
        "f",
        "@g:[WITHIN $q]",
        "PARAMS",
        "2",
        "q",
        SQUARE,
        "NOCONTENT",
        "DIALECT",
        "2",
    ]);
    let exec = c.cmds(&["EXEC"]);
    assert_eq!(keys(&exec.arr()[0]), ["f:in"]);
}

// ── JSON ──────────────────────────────────────────────────────────────────────

#[test]
fn json_fields_take_a_string() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "j",
        "ON",
        "JSON",
        "PREFIX",
        "1",
        "j:",
        "SCHEMA",
        "$.g",
        "AS",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    let refused = [
        (
            r#"{"g":3}"#,
            "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Numeric type can represent only NUMERIC field",
        ),
        (
            r#"{"g":true}"#,
            "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Boolean type can be represent only TAG field",
        ),
        (
            r#"{"g":{"a":1}}"#,
            "SEARCH_GENERIC Object type is not supported",
        ),
        (
            r#"{"g":[]}"#,
            "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Array type cannot represent GEOMETRY field",
        ),
        (
            r#"{"g":["POINT(5 5)"]}"#,
            "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Array type cannot represent GEOMETRY field",
        ),
        (
            r#"{"g":["POINT(5 5)","bad"]}"#,
            "SEARCH_JSON_TYPE_INVALID Invalid JSON type: Array type cannot represent GEOMETRY field",
        ),
    ];
    for (i, (doc, why)) in refused.iter().enumerate() {
        c.cmds(&["JSON.SET", &format!("j:r{i}"), "$", doc]);
        let (docs, _, last) = failures(&mut c, "j");
        assert_eq!((docs, last.as_str()), (0, *why), "{doc}");
    }
    c.cmds(&["JSON.SET", "j:1", "$", r#"{"g":"POINT(5 5)"}"#]);
    c.cmds(&["JSON.SET", "j:2", "$", r#"{"g":"bad"}"#]);
    c.cmds(&["JSON.SET", "j:3", "$", r#"{"g":null}"#]);
    c.cmds(&["JSON.SET", "j:4", "$", r#"{"other":1}"#]);
    c.cmds(&["JSON.SET", "j:5", "$", &format!(r#"{{"g":"{SQUARE}"}}"#)]);
    let (docs, fails, last) = failures(&mut c, "j");
    assert_eq!((docs, fails), (5, 7));
    assert_eq!(
        last,
        "SEARCH_VALUE_BAD Error indexing geoshape: unknown geometry type"
    );
    assert_eq!(found(&mut c, "j", "WITHIN", SQUARE), ["j:1", "j:5"]);
    assert_eq!(found(&mut c, "j", "CONTAINS", "POINT(5 5)"), ["j:5"]);
    // A document written whole again takes its new shape.
    c.cmds(&["JSON.SET", "j:1", "$.g", r#""POINT(50 50)""#]);
    assert_eq!(found(&mut c, "j", "WITHIN", SQUARE), ["j:5"]);
    c.cmds(&["JSON.SET", "j:r0", "$", r#"{"g":"POINT(1 1)"}"#]);
    assert_eq!(found(&mut c, "j", "WITHIN", SQUARE), ["j:5", "j:r0"]);
}

// ── FT.ALTER, writes over, deletes ────────────────────────────────────────────

#[test]
fn alter_overwrite_and_delete() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "a",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "a:",
        "SCHEMA",
        "t",
        "TAG",
    ]);
    c.cmds(&["HSET", "a:1", "t", "x", "g", "POINT(5 5)"]);
    c.cmds(&["HSET", "a:2", "t", "x", "g", "bad"]);
    c.cmds(&["HSET", "a:3", "t", "y", "g", SQUARE]);
    assert_eq!(
        c.cmds(&["FT.ALTER", "a", "SCHEMA", "ADD", "g", "GEOSHAPE", "FLAT"]),
        R::Str("OK".into())
    );
    let (docs, fails, last) = failures(&mut c, "a");
    assert_eq!(
        (docs, fails, last.as_str()),
        (
            3,
            1,
            "SEARCH_VALUE_BAD Error indexing geoshape: unknown geometry type"
        )
    );
    assert_eq!(found(&mut c, "a", "WITHIN", SQUARE), ["a:1", "a:3"]);
    assert_eq!(
        keys(&shape_query(&mut c, "a", "@t:{x} -@g:[WITHIN $q]", SQUARE)),
        ["a:2"]
    );
    // Written over: the new shape only.
    c.cmds(&["HSET", "a:1", "g", "POINT(50 50)"]);
    assert_eq!(found(&mut c, "a", "WITHIN", SQUARE), ["a:3"]);
    assert_eq!(found(&mut c, "a", "INTERSECTS", "POINT(50 50)"), ["a:1"]);
    // Written over with what is no shape: no shape at all.
    c.cmds(&["HSET", "a:1", "g", "garbage"]);
    assert!(found(&mut c, "a", "INTERSECTS", "POINT(50 50)").is_empty());
    // A write of another field leaves the shape as it was.
    c.cmds(&["HSET", "a:3", "t", "z"]);
    assert_eq!(found(&mut c, "a", "CONTAINS", "POINT(5 5)"), ["a:3"]);
    // The field deleted, and the document.
    c.cmds(&["HDEL", "a:3", "g"]);
    assert!(found(&mut c, "a", "CONTAINS", "POINT(5 5)").is_empty());
    c.cmds(&["HSET", "a:3", "g", SQUARE]);
    c.cmds(&["DEL", "a:3"]);
    assert!(found(&mut c, "a", "CONTAINS", "POINT(5 5)").is_empty());
    assert_eq!(info(&mut c, "a", "num_docs").int(), 2);
}

/// The clause in a filtered KNN query, and in FT.AGGREGATE.
#[test]
fn knn_filtered_by_a_shape() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    c.cmds(&[
        "FT.CREATE",
        "v",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "v:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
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
    // The vectors as text the RESP client sends as is: two FLOAT32 each.
    for (key, g, v) in [
        ("v:1", "POINT(1 1)", "AAAAAAAA"),
        ("v:2", "POINT(2 2)", "BBBBBBBB"),
        ("v:3", "POINT(50 50)", "AAAAAAAB"),
    ] {
        c.cmds(&["HSET", key, "g", g, "vec", v]);
    }
    let reply = c.cmds(&[
        "FT.SEARCH",
        "v",
        "(@g:[WITHIN $q])=>[KNN 2 @vec $b]",
        "PARAMS",
        "4",
        "q",
        SQUARE,
        "b",
        "AAAAAAAA",
        "NOCONTENT",
        "DIALECT",
        "2",
    ]);
    assert_eq!(keys(&reply), ["v:1", "v:2"]);
    let count = c.cmds(&[
        "FT.AGGREGATE",
        "v",
        "@g:[DISJOINT $q]",
        "PARAMS",
        "2",
        "q",
        SQUARE,
        "DIALECT",
        "2",
        "LOAD",
        "1",
        "@__key",
    ]);
    assert_eq!(count.arr()[0].int(), 1, "{count:?}");
}

// ── Restarts and replicas ─────────────────────────────────────────────────────

/// A FLAT index: the point is within the polygon only in the plane, and the
/// document's polygon is one SPHERICAL refuses (it reaches farther than 89
/// degrees from its middle). Coming back SPHERICAL, both answers change.
fn flat_only(c: &mut Conn) {
    c.cmds(&[
        "FT.CREATE",
        "r",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "r:",
        "SCHEMA",
        "g",
        "GEOSHAPE",
        "FLAT",
    ]);
    c.cmds(&[
        "HSET",
        "r:wide",
        "g",
        "POLYGON((0 -10, 179 -10, 179 10, 0 10, 0 -10))",
    ]);
    c.cmds(&["HSET", "r:north", "g", "POINT(45 65)"]);
    c.cmds(&["HSET", "r:in", "g", "POINT(45 30)"]);
}

fn check_flat_only(c: &mut Conn) {
    let long = "POLYGON((0 0, 90 0, 90 60, 0 60, 0 0))";
    assert_eq!(found(c, "r", "WITHIN", long), ["r:in"]);
    assert_eq!(found(c, "r", "CONTAINS", "POINT(50 0)"), ["r:wide"]);
    let attribute = info(c, "r", "attributes");
    assert_eq!(attribute.arr()[0].arr()[7].s(), "FLAT");
    assert_eq!(failures(c, "r").1, 0);
}

#[test]
fn a_flat_index_comes_back_flat_from_a_snapshot() {
    let server = Server::start(&[]);
    let mut c = server.conn();
    flat_only(&mut c);
    check_flat_only(&mut c);
    assert_eq!(c.cmds(&["SAVE"]), R::Str("OK".into()));
    let dir = server.kill();
    let server = Server::start_in(dir, &[]);
    let mut c = server.conn();
    check_flat_only(&mut c);
}

#[test]
fn a_flat_index_comes_back_flat_from_the_aof() {
    let server = Server::start(&["--aof"]);
    let mut c = server.conn();
    flat_only(&mut c);
    c.cmds(&["HSET", "r:gone", "g", "POINT(45 30)"]);
    c.cmds(&["DEL", "r:gone"]);
    check_flat_only(&mut c);
    // The AOF's fsync runs each second.
    thread::sleep(Duration::from_millis(1500));
    let dir = server.kill();
    let server = Server::start_in(dir, &["--aof"]);
    let mut c = server.conn();
    check_flat_only(&mut c);
}

#[test]
fn a_replica_has_the_index_as_its_master_has_it() {
    let master = Server::start(&[]);
    let mut m = master.conn();
    flat_only(&mut m);
    let replica = Server::start(&[]);
    let mut r = replica.conn();
    r.cmds(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]);
    // A full sync, then the stream: a write after it.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let info = r.cmds(&["INFO", "replication"]);
        if info.s().contains("master_link_status:up") {
            break;
        }
        assert!(Instant::now() < deadline, "no link: {info:?}");
        thread::sleep(Duration::from_millis(100));
    }
    m.cmds(&["HSET", "r:after", "g", "POINT(45 31)"]);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let reply = r.cmds(&["EXISTS", "r:after"]);
        if reply.int() == 1 {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(50));
    }
    let long = "POLYGON((0 0, 90 0, 90 60, 0 60, 0 0))";
    assert_eq!(found(&mut r, "r", "WITHIN", long), ["r:after", "r:in"]);
    assert_eq!(found(&mut r, "r", "CONTAINS", "POINT(50 0)"), ["r:wide"]);
}
